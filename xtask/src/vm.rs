//! One virtual computer, and the simulated outside world it is connected to.
use crate::{connect::Google, lang, model::Model, passed::hash_with, t3::T3, updates::Updates, web};
use fos_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::{fs::FileExt, net::{UnixListener, UnixStream}},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
        mpsc::{channel, Receiver, RecvTimeoutError},
        Arc, Mutex, OnceLock,
    },
    thread,
    time::{Duration, Instant},
};

/// After this, something is stuck. Until then, the computer can have much else to do.
pub const STUCK: Duration = Duration::from_secs(300);
const FIRMWARE: &str = "/usr/share/OVMF/OVMF_CODE_4M.fd";
const FIRMWARE_VARS: &str = "/usr/share/OVMF/OVMF_VARS_4M.fd";

/// The checkout that we're in, or else the one that has this program. Found when it runs and not built in, so that this program is the same in every checkout,
/// and what passed in one counts in the others.
pub fn root() -> PathBuf {
    let from = [std::env::current_dir(), std::env::current_exe()];
    checkout(from.iter().flatten().map(PathBuf::as_path)).expect("run this in a checkout of frde_os")
}

/// The first of these that is in one. The compiler has a `layers.toml` too, but only a checkout has rules.
fn checkout<'a>(mut from: impl Iterator<Item = &'a Path>) -> Option<PathBuf> {
    from.find_map(|f| f.ancestors().find(|d| d.join("rules.toml").is_file())).map(PathBuf::from)
}

#[cfg(test)]
#[test]
fn we_look_where_we_are_first() {
    let dir = std::env::temp_dir().join(format!("fos-root-{}", std::process::id()));
    let [here, other] = ["here", "other"].map(|name| dir.join(name));
    for d in [&here, &other] {
        fs::create_dir_all(d.join("target/debug")).unwrap();
        fs::write(d.join("rules.toml"), "").unwrap();
    }
    let find = |from: [&Path; 2]| checkout(from.into_iter());
    assert_eq!(find([&here.join("target"), &other.join("target/debug")]), Some(here));
    assert_eq!(find([&dir, &other.join("target/debug")]), Some(other));
    assert_eq!(find([&dir, &dir]), None);
    fs::remove_dir_all(&dir).unwrap();
}

/// The machine that our tests run on, and what starts it. An update can change how they end.
pub fn machine() -> String {
    let version = Command::new("qemu-system-x86_64").arg("--version").output().expect("start qemu (apt install qemu-system-x86)");
    hash_with(&[FIRMWARE.as_ref(), FIRMWARE_VARS.as_ref()], &String::from_utf8_lossy(&version.stdout))
}

/// The kernel, with the extensions in this list, or else those that everyone gets. `quick` is for trying something.
pub fn build(edition: Option<&str>, quick: bool) -> PathBuf {
    let file = edition.map_or(root().join("extensions/computer.frde"), PathBuf::from);
    let file = file.canonicalize().unwrap_or_else(|e| {
        eprintln!("{}: {e}", file.display());
        std::process::exit(2);
    });
    lang::kernel(&file, false, quick).unwrap_or_else(|e| panic!("{e}"))
}

/// The world outside the machine. It outlives power cuts, as the real one would.
#[derive(Clone, Default)]
pub struct Outside {
    /// Messages that were really delivered.
    pub outbox: Arc<Mutex<Vec<String>>>,
    /// Deliver messages, but never confirm them.
    pub silent: Arc<AtomicBool>,
    pub model_calls: Arc<AtomicU32>,
    /// A real model. Without one, a script answers.
    pub model: Arc<OnceLock<Model>>,
    /// The person's Google account, if they signed in to it.
    pub google: Arc<OnceLock<Google>>,
    /// Their T3 Code, if it's paired.
    pub t3: Arc<T3>,
    /// Whoever updates the machine, if someone does.
    pub updates: Arc<Updates>,
}

/// QEMU's control connection.
#[derive(Clone)]
pub struct Qmp(Arc<Mutex<BufReader<UnixStream>>>);
impl Qmp {
    /// One that nobody answers on.
    #[cfg(test)]
    pub fn nobody() -> Qmp {
        Qmp(Arc::new(Mutex::new(BufReader::new(UnixStream::pair().unwrap().0))))
    }
    pub fn call(&self, command: &str, args: Value) -> Result<Value, String> {
        let mut q = self.0.lock().unwrap();
        writeln!(q.get_mut(), "{}", json!({"execute": command, "arguments": args})).map_err(|e| e.to_string())?;
        loop {
            let mut line = String::new();
            if q.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
                return Err("qemu went away".into());
            }
            let v: Value = fos_json::from_str(&line).map_err(|e| e.to_string())?;
            if v.get("error").is_some() {
                return Err(format!("qemu: {v}"));
            }
            if v.get("return").is_some() {
                return Ok(v);
            }
        }
    }
}

/// Where the machine keeps its picture in its own memory, as it reports at boot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub pixels: u64,
    pub count: u64,
    pub texts: u64,
}
impl Picture {
    /// Where the machine has texts to type in, as x, y, width and height.
    pub fn read_texts(&self, memory: &fs::File) -> Vec<[u16; 4]> {
        let word = |i: u64| {
            let mut b = [0; 8];
            memory.read_exact_at(&mut b, self.texts + 8 * i).map_or(0, |()| u64::from_le_bytes(b))
        };
        (1..=word(0).min(32)).map(word).map(|t| [t >> 48, t >> 32, t >> 16, t].map(|n| n as u16)).collect()
    }
    fn parse(line: &str) -> Option<Picture> {
        let mut words = line.strip_prefix("SCREEN ")?.split(' ');
        let (width, height) = words.next()?.split_once('x')?;
        let mut number = |name: &str| words.next()?.strip_prefix(name)?.parse().ok();
        Some(Picture {
            width: width.parse().ok()?,
            height: height.parse().ok()?,
            pixels: number("pixels=")?,
            count: number("count=")?,
            texts: number("texts=")?,
        })
    }
}

pub struct Machine {
    pub dir: PathBuf,
    pub outside: Outside,
    pub window: bool,
    pub echo: bool,
    pub attach_disk: bool,
    /// Let it reach the real internet, and not only our services.
    pub internet: bool,
    /// Share its cable with us, so that we can listen in and send frames of our own.
    pub tapped: bool,
    /// Fail the first flush after each power-on, once.
    pub failing_flush: bool,
    /// Keep the machine's memory where we can read it too.
    pub share_memory: bool,
    /// Give it a screen with twice as many pixels each way.
    pub sharp: bool,
    pub memory: Option<Arc<fs::File>>,
    pub picture: Arc<Mutex<Option<Picture>>>,
    child: Option<Child>,
    lines: Option<Receiver<String>>,
    /// Console output since the last start.
    pub seen: Vec<String>,
    pub qmp: Option<Qmp>,
    /// Leads to screens elsewhere, as `link` describes.
    pub wire: Option<UnixStream>,
}

fn install(dir: &Path, efi: &Path) {
    fs::create_dir_all(dir.join("esp/EFI/BOOT")).unwrap();
    fs::copy(efi, dir.join("esp/EFI/BOOT/BOOTX64.EFI")).unwrap();
}

impl Machine {
    /// Another kernel, for the next time that it starts.
    pub fn install(&self, efi: &Path) {
        install(&self.dir, efi);
    }
    /// `disk_bytes` is the size of a new disk.
    pub fn create(dir: PathBuf, efi: &Path, disk_bytes: u64) -> Self {
        install(&dir, efi);
        fs::copy(FIRMWARE_VARS, dir.join("vars.fd")).expect("OVMF firmware (apt install ovmf)");
        let disk = dir.join("disk.img");
        if !disk.exists() {
            fs::File::create(&disk).unwrap().set_len(disk_bytes).unwrap();
        }
        let outside = Outside::default();
        let services = dir.join("services");
        let _ = fs::remove_file(&services);
        let listener = UnixListener::bind(&services).expect("listen for the machine");
        let (o, d) = (outside.clone(), dir.clone());
        thread::spawn(move || {
            for s in listener.incoming().flatten() {
                let (o, d) = (o.clone(), d.clone());
                thread::spawn(move || serve(s, o, d));
            }
        });
        Machine {
            dir,
            outside,
            window: false,
            echo: false,
            attach_disk: true,
            internet: false,
            tapped: false,
            failing_flush: false,
            share_memory: false,
            sharp: false,
            memory: None,
            picture: Arc::default(),
            child: None,
            lines: None,
            seen: vec![],
            qmp: None,
            wire: None,
        }
    }

    pub fn start(&mut self) {
        let dir = self.dir.clone();
        let d = |f: &str| dir.join(f).display().to_string();
        let _ = fs::remove_file(d("qmp"));
        let mut c = Command::new("qemu-system-x86_64");
        c.args(["-m", "512", "-vga", "none", "-device", if self.sharp { "VGA,xres=2560,yres=1600" } else { "VGA" }]);
        let mut machine = String::from("q35");
        // One process can have several machines, each with a folder of its own.
        let name = dir.file_name().unwrap().display();
        let shared = PathBuf::from(format!("/dev/shm/frde-os-{}-{name}", std::process::id()));
        if self.share_memory {
            let file = fs::OpenOptions::new().read(true).write(true).create_new(true).open(&shared);
            self.memory = Some(Arc::new(file.expect("create shared memory")));
            c.args(["-object", &format!("memory-backend-file,id=ram,size=512M,share=on,mem-path={}", shared.display())]);
            machine += ",memory-backend=ram";
        }
        if fs::OpenOptions::new().write(true).open("/dev/kvm").is_ok() {
            // With KVM's own interrupt controller, about a third of first boots hung
            // in the firmware, before our code ran. With this, none did.
            c.args(["-machine", &(machine + ",kernel-irqchip=split"), "-enable-kvm", "-cpu", "host"]);
        } else {
            c.args(["-machine", &machine, "-cpu", "max"]);
        }
        c.args(["-drive", &format!("if=pflash,format=raw,readonly=on,file={FIRMWARE}")]);
        c.args(["-drive", &format!("if=pflash,format=raw,file={}", d("vars.fd"))]);
        c.args(["-drive", &format!("if=none,id=esp,format=raw,file=fat:rw:{}", d("esp"))]);
        c.args(["-device", "ide-hd,drive=esp,bootindex=0"]);
        if self.attach_disk {
            let mut file = d("disk.img");
            if self.failing_flush {
                let rule = "[inject-error]\nevent = \"flush_to_disk\"\nerrno = \"5\"\nonce = \"on\"\n";
                fs::write(d("faults.conf"), rule).unwrap();
                file = format!("blkdebug:{}:{file}", d("faults.conf"));
            }
            c.args(["-drive", &format!("if=none,id=data,format=raw,cache=writeback,file={file}")]);
            c.args(["-device", "virtio-blk-pci,drive=data"]);
        }
        c.args(["-display", if self.window { "gtk" } else { "none" }]);
        c.args(["-serial", "stdio"]);
        // A small network with DHCP, DNS and NAT. The address .100 leads to our services.
        let bridge = format!("{} bridge {}", std::env::current_exe().unwrap().display(), d("services"));
        let restrict = if self.internet { "off" } else { "on" };
        c.args(["-netdev", &format!("user,id=net,restrict={restrict},guestfwd=tcp:10.0.2.100:80-cmd:{bridge}")]);
        if self.tapped {
            let ends = format!("local.type=unix,local.path={},remote.type=unix,remote.path={}", d("wire"), d("tap"));
            let _ = fs::remove_file(d("wire"));
            c.args(["-netdev", &format!("dgram,id=tap,{ends}"), "-netdev", "hubport,id=port,hubid=0"]);
            c.args(["-netdev", "hubport,id=port-net,hubid=0,netdev=net", "-netdev", "hubport,id=port-tap,hubid=0,netdev=tap"]);
        }
        let cable = if self.tapped { "port" } else { "net" };
        c.args(["-device", &format!("virtio-net-pci,netdev={cable},id=nic")]);
        // A wire of its own, apart from the network, for screens elsewhere. Not a `virtconsole`: that one
        // throws away what we haven't read fast enough, such as part of the machine's state.
        let _ = fs::remove_file(d("link"));
        c.args(["-chardev", &format!("socket,id=link,path={},server=on,wait=off", d("link"))]);
        c.args(["-device", "virtio-serial-pci,disable-legacy=on,max_ports=2", "-device", "virtserialport,nr=1,chardev=link"]);
        c.args(["-qmp", &format!("unix:{},server=on,wait=off", d("qmp"))]);
        let log = fs::File::create(d("qemu.log")).unwrap();
        let mut child = c
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(log)
            .spawn()
            .expect("start qemu (apt install qemu-system-x86)");

        let (tx, rx) = channel();
        let out = BufReader::new(child.stdout.take().unwrap());
        let echo = self.echo;
        let picture = self.picture.clone();
        thread::spawn(move || {
            for line in out.split(b'\n').map_while(Result::ok) {
                let line = plain(&String::from_utf8_lossy(&line));
                if let Some(p) = Picture::parse(&line) {
                    *picture.lock().unwrap() = Some(p);
                }
                if echo && !line.is_empty() {
                    println!("{line}");
                }
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        self.lines = Some(rx);
        self.seen.clear();
        self.child = Some(child);
        let Some(mut qmp) = self.connect().map(BufReader::new) else {
            let _ = fs::remove_file(&shared);
            panic!("QEMU didn't start:\n{}", fs::read_to_string(d("qemu.log")).unwrap_or_default());
        };
        qmp.read_line(&mut String::new()).expect("talk to qemu");
        self.qmp = Some(Qmp(Arc::new(Mutex::new(qmp))));
        self.qmp("qmp_capabilities", json!({}));
        self.wire = Some(UnixStream::connect(d("link")).expect("reach the machine's wire"));
        // It answers once it has everything open. Without a name, the shared
        // memory can't be left behind, however either of us ends.
        let _ = fs::remove_file(&shared);
    }

    fn connect(&mut self) -> Option<UnixStream> {
        let end = Instant::now() + STUCK;
        while Instant::now() < end {
            if self.child.as_mut()?.try_wait().ok()?.is_some() {
                return None;
            }
            if let Ok(s) = UnixStream::connect(self.dir.join("qmp")) {
                return Some(s);
            }
            thread::sleep(Duration::from_millis(10));
        }
        None
    }

    /// Pull the network cable out, or put it back.
    pub fn plug(&mut self, up: bool) {
        self.qmp("set_link", json!({"name": "nic", "up": up}));
    }

    pub fn qmp(&mut self, command: &str, args: Value) -> Value {
        self.qmp.as_ref().expect("machine is on").call(command, args).unwrap()
    }

    /// Wait for a console line containing `what`, looking from the start of this boot.
    pub fn expect(&mut self, what: &str) -> String {
        self.expect_after(0, what)
    }

    /// Same, but ignore the first `from` lines.
    pub fn expect_after(&mut self, from: usize, what: &str) -> String {
        let end = Instant::now() + STUCK;
        let mut i = from;
        loop {
            while i < self.seen.len() {
                if self.seen[i].contains(what) {
                    return self.seen[i].clone();
                }
                i += 1;
            }
            let left = end.saturating_duration_since(Instant::now());
            match self.lines.as_ref().unwrap().recv_timeout(left) {
                Ok(l) => self.seen.push(l),
                Err(e) => {
                    let tail = self.seen[self.seen.len().saturating_sub(15)..].join("\n    ");
                    let why = if e == RecvTimeoutError::Timeout { "timed out" } else { "the machine stopped" };
                    panic!("{why} waiting for \"{what}\". Console:\n    {tail}");
                }
            }
        }
    }

    /// Do this while the machine's processor stands still, as it does when the computer is busy with other things. The rest of
    /// QEMU goes on. The processor does too after half a second, since what we do may wait for it.
    pub fn while_held(&mut self, what: impl FnOnce(&mut Self)) {
        extern "C" {
            fn ptrace(request: u32, ...) -> i64;
            fn waitpid(id: i32, status: *mut i32, options: i32) -> i32;
        }
        const SEIZE: u32 = 0x4206;
        const INTERRUPT: u32 = 0x4207;
        const ANY_THREAD: i32 = 0x4000_0000;
        let cpus = self.qmp("query-cpus-fast", json!({}));
        let id = cpus["return"][0]["thread-id"].as_i64().expect("the machine has a processor") as i32;
        let (held, wait) = channel();
        thread::scope(|s| {
            s.spawn(move || {
                // It goes on when the thread that stopped it ends, so also after a panic.
                // SAFETY: neither touches our memory, and it's a thread of QEMU, not one of ours.
                let stopped = unsafe {
                    ptrace(SEIZE, id, 0usize, 0usize) == 0
                        && ptrace(INTERRUPT, id, 0usize, 0usize) == 0
                        && waitpid(id, std::ptr::null_mut(), ANY_THREAD) == id
                };
                assert!(stopped, "can't stop the processor: {}", std::io::Error::last_os_error());
                held.send(()).unwrap();
                thread::sleep(Duration::from_millis(500));
            });
            wait.recv().expect("the processor stands still");
            what(self);
        });
    }

    /// Hand this to the keyboard or the mouse, and wait until the machine took all of it. They only hold 16 bytes each, and
    /// what comes on top of that is lost. So this has to fit, which one press of some keys or one movement does.
    fn input(&mut self, events: Vec<Value>) {
        self.qmp("input-send-event", json!({"events": events}));
        let end = Instant::now() + STUCK;
        loop {
            // The state of their controller, which nothing changes by looking. The lowest bit says that a byte waits to be read.
            let asked = self.qmp.as_ref().expect("machine is on").call("human-monitor-command", json!({"command-line": "i /b 0x64"}));
            // It's gone if that was the last key of `/off`. Whoever expects more of it hears that it stopped.
            let Ok(said) = asked else { return };
            let state = said["return"].as_str().and_then(|s| s.trim().rsplit_once("0x")).and_then(|(_, n)| u8::from_str_radix(n, 16).ok());
            if state.unwrap_or_else(|| panic!("QEMU doesn't tell the controller's state: {said}")) & 1 == 0 {
                return;
            }
            assert!(Instant::now() < end, "the machine doesn't take what is typed");
            thread::sleep(Duration::from_micros(200));
        }
    }

    pub fn keys(&mut self, names: &[&str]) {
        let key = |name: &&str, down: bool| json!({"type": "key", "data": {"key": {"type": "qcode", "data": name}, "down": down}});
        let down = names.iter().map(|k| key(k, true));
        self.input(down.chain(names.iter().rev().map(|k| key(k, false))).collect());
    }

    pub fn type_line(&mut self, text: &str) {
        self.type_text(text);
        self.keys(&["ret"]);
    }

    pub fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            let s = c.to_string();
            match c {
                'a'..='z' | '0'..='9' => self.keys(&[&s]),
                'A'..='Z' => self.keys(&["shift", &s.to_lowercase()]),
                ' ' => self.keys(&["spc"]),
                '/' => self.keys(&["slash"]),
                '.' => self.keys(&["dot"]),
                '-' => self.keys(&["minus"]),
                ':' => self.keys(&["shift", "semicolon"]),
                _ => panic!("can't type {c:?}"),
            }
        }
    }

    pub fn move_mouse(&mut self, dx: i32, dy: i32) {
        // One PS/2 packet can only carry so much movement.
        for i in 0..10 {
            let part = |d: i32| d * (i + 1) / 10 - d * i / 10;
            let axis = |a: &str, v: i32| json!({"type": "rel", "data": {"axis": a, "value": v}});
            self.input(vec![axis("x", part(dx)), axis("y", part(dy))]);
            thread::sleep(Duration::from_millis(15));
        }
    }

    pub fn click(&mut self) {
        self.button(true);
        self.button(false);
    }

    /// Move, and press the button before the mouse had time to say so.
    pub fn move_and_press(&mut self, dx: i32, dy: i32) {
        let axis = |a: &str, v: i32| json!({"type": "rel", "data": {"axis": a, "value": v}});
        let down = json!({"type": "btn", "data": {"button": "left", "down": true}});
        self.input(vec![axis("x", dx), axis("y", dy), down]);
        thread::sleep(Duration::from_millis(40));
    }

    pub fn button(&mut self, down: bool) {
        let event = json!({"type": "btn", "data": {"button": "left", "down": down}});
        self.input(vec![event]);
        thread::sleep(Duration::from_millis(40));
    }

    pub fn screenshot(&mut self, name: &str) -> PathBuf {
        let path = root().join("run/shots").join(format!("{name}.png"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        self.qmp("screendump", json!({"filename": path.to_str(), "format": "png"}));
        path
    }

    /// The pixels in the middle of the screen, where nothing moves by itself.
    pub fn middle(&mut self) -> Vec<u8> {
        let path = root().join("run/shots").join(format!("middle-{}.ppm", std::process::id()));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        self.qmp("screendump", json!({"filename": path.to_str()}));
        let mut all = fs::read(&path).unwrap();
        let _ = fs::remove_file(&path);
        // From a quarter of its height to a half. A header of a few bytes makes no difference.
        all.truncate(all.len() / 2);
        all.split_off(all.len() / 2)
    }

    /// Pull the plug.
    pub fn kill(&mut self) {
        let mut c = self.child.take().expect("machine is on");
        c.kill().unwrap();
        c.wait().unwrap();
        self.qmp = None;
        self.wire = None;
        // Everything it printed before dying.
        while let Ok(l) = self.lines.as_ref().unwrap().recv_timeout(STUCK) {
            self.seen.push(l);
        }
    }

    pub fn wait_exit(&mut self) {
        self.child.as_mut().unwrap().wait().unwrap();
    }

    /// Highest event number the machine has reported as saved in this boot.
    pub fn last_event(&self) -> u64 {
        let number = |l: &String| {
            l.strip_prefix("EV ").or(l.strip_prefix("OPEN events="))?.split(' ').next()?.parse().ok()
        };
        self.seen.iter().filter_map(number).max().unwrap_or(0)
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// Drop terminal codes: the firmware's would clear the user's terminal.
fn plain(line: &str) -> String {
    let mut parts = line.split("\x1b[");
    let mut out = parts.next().unwrap_or("").to_string();
    for p in parts {
        out += p.trim_start_matches(|c: char| !c.is_ascii_alphabetic()).get(1..).unwrap_or("");
    }
    out.trim().to_string()
}

/// Answer one request from the machine: the model, and an outbox.
fn serve(s: UnixStream, outside: Outside, dir: PathBuf) {
    let Some(r) = web::read(&s) else { return };
    let v: Value = fos_json::from_slice(&r.body).unwrap_or_default();
    match r.path.as_str() {
        "/model" => {
            outside.model_calls.fetch_add(1, SeqCst);
            let Some(model) = outside.model.get() else {
                thread::sleep(Duration::from_millis(250));
                return web::answer(&s, "200 OK", "application/json", fos_sim::model::scripted(&v).as_bytes());
            };
            match model.ask(&v) {
                Ok(a) => {
                    println!("MODEL {:.1} s, {} tokens in, {} out, ${:.5}", a.secs, a.tokens_in, a.tokens_out, a.cost.unwrap_or(0.0));
                    web::answer(&s, "200 OK", "application/json", a.told().as_bytes());
                }
                Err(why) => {
                    println!("MODEL {why}");
                    web::answer(&s, "502 Bad Gateway", "text/plain", why.as_bytes());
                }
            }
        }
        // The one answer that holds a secret. It's for the machine's network code, which keeps it from everyone else.
        "/sign-in" => {
            let account = v["account"].as_str().unwrap_or("");
            let pass = match (account, outside.google.get()) {
                ("google", Some(google)) => google.pass(),
                ("google", None) => Err("nobody has signed in to Google. Run `./os connect google` on the computer that runs this one, and start this one again".into()),
                _ => Err(format!("there's no account called {account}, only google")),
            };
            match pass {
                Ok(pass) => web::answer(&s, "200 OK", "application/json", pass.to_string().as_bytes()),
                Err(why) => web::answer(&s, "403 Forbidden", "text/plain", why.as_bytes()),
            }
        }
        "/picture" => {
            let (status, file) = crate::pictures::answer(&outside.t3, &r.body);
            web::answer(&s, status, "application/octet-stream", &file);
        }
        "/t3" => {
            let (status, text) = outside.t3.answer(&v);
            web::answer(&s, &format!("{status} -"), "text/plain", text.as_bytes());
        }
        "/versions" => {
            let (status, text) = outside.updates.versions(v["seen"].as_str().unwrap_or(""));
            web::answer(&s, status, "application/json", text.as_bytes());
        }
        "/update" => {
            let (status, text) = outside.updates.want(v["from"].as_str().unwrap_or(""));
            web::answer(&s, status, "text/plain", text.as_bytes());
        }
        "/send" => {
            let text = format!("{}: {}", v["to"].as_str().unwrap_or("?"), v["body"].as_str().unwrap_or("?"));
            let mut file = fs::OpenOptions::new().create(true).append(true).open(dir.join("outbox.txt")).unwrap();
            writeln!(file, "{text}").unwrap();
            outside.outbox.lock().unwrap().push(text);
            while outside.silent.load(SeqCst) {
                thread::sleep(Duration::from_millis(50));
            }
            web::answer(&s, "200 OK", "text/plain", b"Delivered.");
        }
        "/page" => {
            let page = "<html><head><title>Local page</title><style>x</style></head><body><h1>It works</h1><p>Fish &amp; chips</p></body></html>";
            web::answer(&s, "200 OK", "text/html", page.as_bytes());
        }
        // Enough to need many packets.
        "/large" => web::answer(&s, "200 OK", "text/plain", fos_sim::net::pattern(60_000).as_bytes()),
        _ => web::answer(&s, "404 Not Found", "text/plain", b"nothing here"),
    }
}

/// Runs as a child of QEMU, once per connection to our services, and joins the two.
pub fn bridge(path: &str) {
    let mut s = UnixStream::connect(path).expect("reach the services");
    let mut to = s.try_clone().unwrap();
    thread::spawn(move || {
        let _ = std::io::copy(&mut std::io::stdin(), &mut to);
        let _ = to.shutdown(std::net::Shutdown::Write);
    });
    let mut out = std::io::stdout();
    let mut buffer = [0; 16384];
    while let Ok(n @ 1..) = std::io::Read::read(&mut s, &mut buffer) {
        if out.write_all(&buffer[..n]).and_then(|_| out.flush()).is_err() {
            break;
        }
    }
}
