//! End-to-end tests: real boots, typed input, and real power cuts. Each case
//! has its own machine, so they run side by side.
use crate::{connect::Google, lang, migrate::Image, passed::{each, hash_with, hash_of_what_this_program_does, turn, turn_to_build_unless_all_is_fine, Passed}, site::{self, Packed, Page}, viewer, vm::{self, Machine}};
use fos_harness::Moment;
use fos_sim::{net::make_checksums_right_again, Rng};
use std::{
    collections::VecDeque,
    fs,
    io::Write,
    os::unix::{fs::FileExt, net::UnixDatagram},
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{atomic::Ordering::SeqCst, OnceLock},
    thread,
    time::{Duration, Instant},
};

pub type Case = (&'static str, fn(&mut Machine));
/// The only one that also depends on the web page.
const APPROVALS: &str = "approvals";
static PAGE: OnceLock<Page> = OnceLock::new();
pub const CASES: &[Case] = &[
    ("agent", agent_builds_a_view),
    ("app", app_runs_without_the_model),
    ("thinks", an_app_thinks_while_the_rest_goes_on),
    ("freedom", agent_acts_without_asking),
    ("web", fetches_pages),
    ("internet", real_https),
    ("account", signs_in),
    ("powercut-a", |m| power_cuts(m, 1)),
    ("powercut-b", |m| power_cuts(m, 2)),
    ("uncertain", interrupted_message_is_never_resent),
    ("offline", works_without_a_model),
    ("bad-disk", damaged_and_foreign_disks),
    ("bad-net", hostile_network),
    ("restart", restart_and_shutdown),
    ("update", asks_for_an_update),
    ("mouse", mouse_presses_a_button),
    ("sharp", a_sharp_screen_is_drawn_sharp),
    ("texts", knows_where_its_texts_are),
    ("elsewhere", a_browser_shows_the_machine),
    (APPROVALS, someone_approves_in_a_browser),
    ("history", goes_back_in_time),
    ("editing", keys_and_a_drag_edit_text),
    ("busy", input_waits_for_the_processor),
    ("panic", kernel_panic_recovers),
    ("disk-error", failed_flush_recovers),
    ("registers", interrupts_leave_the_registers),
    ("spaces", nothing_leaves_its_space),
];
/// Machines running at once. Each needs a core and about 700 MB.
const PARALLEL: usize = 4;
const DISK_BYTES: u64 = 64 << 20;

/// `landing` goes before the cases of others.
pub fn run(only: &[String], landing: bool) {
    // A copy of our own, because the next build in this checkout replaces it.
    let efi = vm::root().join(format!("run/e2e/kernel-{}.efi", std::process::id()));
    fs::create_dir_all(efi.parent().unwrap()).unwrap();
    // Not while we have the turn for e2e, or two checkouts could wait for each other.
    let build = turn_to_build_unless_all_is_fine(landing);
    fs::copy(vm::build(None, false), &efi).unwrap();
    no_large_registers(&efi);
    fs::copy(lang::kernel(&vm::root().join("extensions/computer.frde"), true, false).unwrap_or_else(|e| panic!("{e}")), tested()).unwrap();
    let page = PAGE.get_or_init(|| site::linked().unwrap_or_else(|e| panic!("{e}")));
    drop(build);
    // First, because a case can fail for someone else while we wait.
    let turn = turn("e2e", landing);
    // Without names, only what hasn't passed yet with exactly this kernel and these cases.
    let passed = Passed::shared_by_checkouts_with_the_same_checks();
    let system = hash_with(&[&efi, &tested()], &(hash_of_what_this_program_does() + &vm::hash_of_qemu_and_its_firmware()));
    let with_page = system.clone() + &page.version;
    let hash = |name: &str| if name == APPROVALS { &with_page } else { &system };
    let wanted = |name: &str| match only {
        [] => !passed.has(&format!("e2e-{name}"), hash(name)),
        some => some.iter().any(|o| name.starts_with(o.as_str())),
    };
    let cases: Vec<Case> = CASES.iter().filter(|c| wanted(c.0)).copied().collect();
    if only.is_empty() && cases.len() < CASES.len() {
        println!("{} cases passed before with this same system. To repeat one, name it.", CASES.len() - cases.len());
    }
    let all = each(&cases, PARALLEL, Some(&turn), |(name, case)| {
        let dir = vm::root().join("run/e2e").join(name);
        let _ = fs::remove_dir_all(&dir);
        passed.forget_as_it_runs_again(&format!("e2e-{name}"), hash(name));
        let mut m = Machine::create(dir, &efi, DISK_BYTES);
        let t = Instant::now();
        let ok = catch_unwind(AssertUnwindSafe(|| case(&mut m))).is_ok();
        println!("{} {name} ({:.1}s)", if ok { "ok    " } else { "FAILED" }, t.elapsed().as_secs_f32());
        // `internet` also depends on the sites of others.
        if ok && *name != "internet" {
            passed.add(&format!("e2e-{name}"), hash(name));
        }
        ok
    });
    let _ = fs::remove_file(&efi);
    let _ = fs::remove_file(tested());
    let failed = all.iter().filter(|ok| !**ok).count();
    println!("{} passed, {failed} failed", cases.len() - failed);
    if failed > 0 {
        std::process::exit(1);
    }
}

/// Interrupts save the vector registers, but only their first 128 bits: `interrupt` in `frde-lang/src/emit.rs`, and the case
/// `registers`. Whatever uses more could spoil its own results, or keys, whenever an interrupt comes. Our own compiler has no words for
/// them, so this only looks at what is there of the piece that rustc makes, which is last. Before that, a table between two functions can look like anything.
fn no_large_registers(efi: &Path) {
    let out = Command::new("objdump").arg("-d").arg(efi).output().expect("run objdump, from binutils");
    let code = String::from_utf8_lossy(&out.stdout);
    let code = code.rsplit_once("Disassembly of section .text:").map_or("", |(_, last)| last);
    assert!(out.status.success() && code.contains("rdrand"), "objdump can't read the kernel");
    if let Some(l) = code.lines().find(|l| ["%ymm", "%zmm"].iter().any(|r| l.contains(r))) {
        eprintln!("The kernel uses larger registers than interrupts save. A crate probably renamed its switch in frde-lang/vault.sh:\n{l}");
        std::process::exit(1);
    }
}

fn boot(m: &mut Machine) {
    m.start();
    m.expect("READY");
}

fn skip_the_tour(m: &mut Machine) {
    let (x, y) = if m.has_a_sharp_screen { (2 * 511, 2 * -376) } else { (511, -376) };
    m.move_mouse(x, y);
    m.click();
    m.expect("the tour ended");
    m.move_mouse(-x, -y);
}

/// Wait until the machine has an address too.
fn boot_online(m: &mut Machine) {
    boot(m);
    m.expect("network up, address 10.0.2.15");
}

fn agent_builds_a_view(m: &mut Machine) {
    boot_online(m);
    m.screenshot("1-home");
    m.type_line("plan my day");
    m.expect("view Today opened");
    m.expect("turn 1 ended");
    thread::sleep(Duration::from_millis(400));
    m.screenshot("2-generated-view");

    // Use the generated view: Tab to its input, type, Tab twice to "Save as note".
    m.keys(&["tab"]);
    m.keys(&["tab"]);
    for k in ["s", "h", "i", "p", "tab", "tab"] {
        m.keys(&[k]);
    }
    m.keys(&["ret"]);
    m.expect("press:Today wrote update.md (4 B)");

    // It must all come back after the plug is pulled.
    m.kill();
    let calls = m.outside.model_calls.load(SeqCst);
    boot_online(m);
    m.screenshot("3-after-power-cut");
    assert_eq!(m.outside.model_calls.load(SeqCst), calls, "showing a saved view must not call the model");
}

/// An app moves, takes keys and gives commands with no model involved, and
/// its data outlives a power cut.
fn app_runs_without_the_model(m: &mut Machine) {
    boot_online(m);
    m.type_line("make a game");
    m.expect("view Ring opened");
    m.expect("turn 1 ended");
    let calls = m.outside.model_calls.load(SeqCst);
    // Until what the agent said has faded in, that moves too.
    thread::sleep(Duration::from_millis(1500));
    let shots = ["9-app", "9-app-later"].map(|name| {
        let path = m.screenshot(name);
        thread::sleep(Duration::from_millis(200));
        fs::read(path).unwrap()
    });
    assert!(shots[0] != shots[1], "nothing moved");
    for n in 1..=3 {
        m.keys(&["spc"]);
        m.expect(&format!("view:Ring wrote presses ({n} B)"));
    }
    // The pill has made room for the game by now.
    thread::sleep(Duration::from_millis(2500));
    m.screenshot("9-app-playing");
    // What was reported is saved, so the plug can go at once.
    m.kill();
    // It is on screen again by itself, and gets the keys.
    boot_online(m);
    m.keys(&["spc"]);
    m.expect("view:Ring wrote presses (4 B)");
    assert_eq!(m.outside.model_calls.load(SeqCst), calls, "playing must not call the model");
}

/// What takes an app long goes on in the background, and begins again after a power cut.
fn an_app_thinks_while_the_rest_goes_on(m: &mut Machine) {
    boot_online(m);
    m.type_line("think hard");
    m.expect("view Counter opened");
    m.expect("turn 1 ended");
    thread::sleep(Duration::from_millis(2500));
    m.keys(&["spc"]);
    m.expect("requested: go on in Counter");
    // Longer than it takes to show that it's still working.
    thread::sleep(Duration::from_millis(1200));
    m.screenshot("9-app-thinks");
    // Away from it first, because it takes the keys while it's on the screen.
    m.keys(&["f1"]);
    m.type_line("/write other things");
    m.expect("wrote other (6 B)");
    assert!(!m.said_since_the_last_start.iter().any(|l| l.contains("wrote counted")), "it was too quick to show anything");
    m.kill();
    boot(m);
    m.expect("view:Counter wrote counted");
}

/// The one case that needs this computer to be online.
/// Bad certificates are for `https_works_and_rejects_impostors`, which has its own.
fn real_https(m: &mut Machine) {
    use std::net::ToSocketAddrs;
    if ("example.com", 443).to_socket_addrs().is_err() {
        return println!("skipped internet: this computer is offline");
    }
    m.reaches_the_real_internet = true;
    boot_online(m);
    m.type_line("look at example.com");
    m.expect("wrote web page");
    m.expect("view Web opened");
    thread::sleep(Duration::from_millis(300));
    m.screenshot("9-internet");
    // The streets on a map come from there too, and make it another picture than the one that is built in.
    m.type_line("/install Maps");
    m.expect("view Maps saved");
    // Without a cable first, because they can be here before we have looked.
    m.plug_the_network_cable(false);
    m.type_line("/open Maps");
    m.expect("view Maps opened");
    thread::sleep(Duration::from_millis(300));
    let before = m.pixels_that_only_change_with_the_view();
    m.plug_the_network_cable(true);
    let end = Instant::now() + vm::STUCK;
    while Instant::now() < end {
        thread::sleep(Duration::from_millis(500));
        if m.pixels_that_only_change_with_the_view() != before {
            m.screenshot("9-map");
            return;
        }
    }
    panic!("no streets came for the map");
}

/// The machine gets a token for each request, and it never reaches the disk.
fn signs_in(m: &mut Machine) {
    const TOKEN: &str = "ya29.only-in-this-test";
    boot_online(m);
    m.type_line("/install Calendar");
    m.expect("Calendar: heard web, changed state");
    m.type_line("/open Calendar");
    m.expect("view Calendar opened");
    thread::sleep(Duration::from_millis(300));
    m.screenshot("16-no-account");
    let from = m.said_since_the_last_start.len();
    assert!(m.outside.google.set(Google::pretend_for_tests(TOKEN)).is_ok());
    m.type_line("/install Calendar");
    m.expect_after(from, "Calendar: heard web, changed state");
    m.kill();
    let path = m.dir.join("disk.img");
    let disk = fs::read(&path).unwrap();
    assert!(!disk.windows(TOKEN.len()).any(|w| w == TOKEN.as_bytes()), "the token is on the disk");
    let rt = fos_sim::open(Image(fs::OpenOptions::new().read(true).write(true).open(&path).unwrap()), 0, fos_sim::EXTENSIONS).ok().unwrap().0;
    // Signed in this time, and then there was no internet to go to.
    let error = rt.state().views["Calendar"].vars["state"]["error"].as_str().unwrap().to_string();
    assert!(error.contains("www.googleapis.com"), "{error}");
}

fn agent_acts_without_asking(m: &mut Machine) {
    boot_online(m);
    m.type_line("/write secret plans");
    m.expect("wrote secret");
    m.type_line("send a message to sam");
    m.expect("finished: ok");
    m.expect("turn 1 ended");
    let from = m.said_since_the_last_start.len();
    m.type_line("delete a file");
    m.expect_after(from, "deleted secret");
    // Sending happens alongside the end of the turn.
    let end = Instant::now() + vm::STUCK;
    while m.outside.delivered.lock().unwrap().is_empty() && Instant::now() < end {
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(m.outside.delivered.lock().unwrap().len(), 1);
}

fn fetches_pages(m: &mut Machine) {
    boot_online(m);
    m.type_line("/get http://10.0.2.100/page local");
    m.expect("wrote local (34 B)");
    m.type_line("/get http://10.0.2.100/large");
    m.expect("wrote 10.0.2.100/large (60000 B)");
    m.type_line("/get http://10.0.2.100/none");
    m.expect("answered 404");
    m.type_line("/get http://no-such-site.invalid/");
    m.expect("failed");
    // The agent fetches a page and builds a view around it.
    m.type_line("look at http://10.0.2.100/page please");
    m.expect("wrote web page (34 B)");
    m.expect("view Web opened");
    thread::sleep(Duration::from_millis(300));
    m.screenshot("4-web-page");
}

/// Cut power at random moments while files are being written. Every event the
/// machine reported as saved must be there after the next boot.
fn power_cuts(m: &mut Machine, seed: u64) {
    let mut rng = Rng::new(seed);
    let mut saved = 0;
    for round in 0..8 {
        m.start();
        let open = m.expect("OPEN events=");
        let events: u64 = open["OPEN events=".len()..].split(' ').next().unwrap().parse().unwrap();
        // The boot itself is one new event.
        assert!(events > saved, "round {round}: had {saved} events, recovered {events}");
        // A cut between the two mirrors leaves one to repair, but never for what
        // was already reported as saved.
        let unreported = events - 1 > saved;
        assert!(open.contains("repaired=0") || unreported, "round {round}: had {saved} events, {open}");
        if rng.below(4) > 0 {
            m.expect("READY");
            for i in 0..1 + rng.below(4) {
                m.type_line(&format!("/write f{i} round {round}"));
            }
        }
        thread::sleep(Duration::from_millis(rng.below(120)));
        m.kill();
        saved = m.last_event_it_saved().max(events);
    }
    assert!(saved > 20, "only {saved} events were written");
}

fn interrupted_message_is_never_resent(m: &mut Machine) {
    m.outside.delivers_without_confirming.store(true, SeqCst);
    boot_online(m);
    m.type_line("/send sam hello");
    m.expect("effect 1 started");
    thread::sleep(Duration::from_millis(500));
    // It was delivered, but the machine dies before hearing so.
    m.kill();
    assert_eq!(m.outside.delivered.lock().unwrap().len(), 1);
    m.outside.delivers_without_confirming.store(false, SeqCst);
    boot_online(m);
    thread::sleep(Duration::from_millis(1500));
    assert_eq!(m.outside.delivered.lock().unwrap().len(), 1, "resent without asking");
    m.screenshot("5-uncertain");
    // The user decides: the second button on Home drops it.
    m.keys(&["tab"]);
    m.keys(&["tab"]);
    m.keys(&["ret"]);
    m.expect("effect 1 dropped");
    assert_eq!(m.outside.delivered.lock().unwrap().len(), 1);
}

fn works_without_a_model(m: &mut Machine) {
    boot_online(m);
    m.plug_the_network_cable(false);
    m.expect("network down");
    m.type_line("/write todo buy milk");
    m.expect("user      wrote todo (8 B)");
    m.type_line("/timer 1 tea");
    m.expect("fired");
    m.type_line("plan my day");
    m.expect("turn 2 started");
    thread::sleep(Duration::from_millis(500));
    m.screenshot("8-no-network");
    assert_eq!(m.outside.model_calls.load(SeqCst), 0);
    // The cable goes back in, and the request finishes by itself.
    m.plug_the_network_cable(true);
    m.expect("view Today opened");
}

fn damaged_and_foreign_disks(m: &mut Machine) {
    boot(m);
    m.type_line("/write keep this");
    m.expect("wrote keep");
    m.kill();
    let path = m.dir.join("disk.img");
    let disk = fs::OpenOptions::new().read(true).write(true).open(&path).unwrap();
    // Wreck the start of the first mirror. The second one must fill in.
    disk.write_all_at(&[0xa5; 65536], 0).unwrap();
    m.start();
    let open = m.expect("OPEN events=");
    assert!(!open.contains("repaired=0"), "{open}");
    m.expect("READY");
    m.kill();

    // Wreck both: refuse, and don't touch the disk.
    disk.write_all_at(&[0xa5; 65536], 0).unwrap();
    disk.write_all_at(&[0xa5; 65536], DISK_BYTES / 2).unwrap();
    let before = fs::read(&path).unwrap();
    m.start();
    m.expect("REFUSED");
    m.expect("READY");
    m.type_line("/write x y");
    m.expect("wrote x");
    thread::sleep(Duration::from_millis(1100));
    m.screenshot("6-damaged-disk");
    m.kill();
    assert!(fs::read(&path).unwrap() == before, "wrote to a disk it refused");

    // No disk at all.
    m.attach_disk = false;
    boot(m);
    m.expect("disk: none found");
}

/// Someone on the same network repeats its packets with changes, and sends junk
/// of every size as fast as it can. The real driver has to survive that.
fn hostile_network(m: &mut Machine) {
    let tap = m.dir.join("tap");
    let wire = UnixDatagram::bind(&tap).expect("listen on the cable");
    wire.set_nonblocking(true).unwrap();
    m.shares_its_cable_with_us = true;
    boot_online(m);
    let mut rng = Rng::new(1);
    let (mut seen, mut changed, mut junk) = (VecDeque::new(), 0, 0);
    let mut card = None;
    for round in 0..6 {
        // Real traffic to change, and proof that it still works meanwhile.
        let from = m.said_since_the_last_start.len();
        m.type_line("/get http://10.0.2.100/page local");
        let end = Instant::now() + Duration::from_millis(1000);
        while Instant::now() < end {
            let mut b = [0; 65536];
            while let Ok(n) = wire.recv(&mut b) {
                // The machine asks for an address by broadcast, so it is the first to speak.
                if n >= 14 {
                    card = card.or(Some(<[u8; 6]>::try_from(&b[6..12]).unwrap()));
                    seen.push_back(b[..n].to_vec());
                }
                if seen.len() > 64 {
                    seen.pop_front();
                }
            }
            let known = rng.below(3) > 0 && !seen.is_empty();
            let mut f: Vec<u8> = if known {
                seen[rng.below(seen.len() as u64) as usize].clone()
            } else {
                (0..*rng.pick(&[1, 13, 14, 60, 1514, 1515, 2036, 2037, 4096, 60_000])).map(|_| rng.next() as u8).collect()
            };
            if known {
                for _ in 0..1 + rng.below(4) {
                    let at = 12 + rng.below(f.len().min(80) as u64 - 12) as usize;
                    f[at] = *rng.pick(&[0, 1, 0x7f, 0x80, 0xff]);
                }
                make_checksums_right_again(&mut f);
            }
            if let (Some(to), true) = (card, f.len() >= 6) {
                f[..6].copy_from_slice(&to);
            }
            if wire.send_to(&f, m.dir.join("wire")).is_ok() {
                *if known { &mut changed } else { &mut junk } += 1;
            }
        }
        m.type_line(&format!("/write still {round}"));
        m.expect_after(from, "wrote still");
    }
    assert!(changed > 1000 && junk > 1000, "only {changed} changed packets and {junk} of junk arrived");
    // Once the attacker is gone, everything works again.
    let from = m.said_since_the_last_start.len();
    m.plug_the_network_cable(false);
    m.expect_after(from, "network down");
    m.plug_the_network_cable(true);
    m.expect_after(from, "network up, address 10.0.2.15");
    m.type_line("/get http://10.0.2.100/page after");
    m.expect_after(from, "wrote after (34 B)");
    assert_eq!(m.said_since_the_last_start.iter().filter(|l| l.contains("READY")).count(), 1, "it had to restart");
}

fn restart_and_shutdown(m: &mut Machine) {
    boot(m);
    m.type_line("/write a b");
    m.expect("wrote a");
    let from = m.said_since_the_last_start.len();
    m.type_line("/reboot");
    let open = m.expect_after(from, "OPEN events=");
    assert!(open.contains("boots=2"), "{open}");
    m.expect_after(from, "READY");
    m.type_line("/off");
    m.wait_exit();
}

/// Hears of a newer version, asks for it, and knows after a restart that it's there.
fn asks_for_an_update(m: &mut Machine) {
    let folder = m.dir.join("updates");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    m.outside.updates.are_in(folder.clone());
    let says = |text: &str| fs::write(folder.join("versions.json"), text).unwrap();
    says(r#"{"now": {"name": "one"}}"#);
    boot_online(m);
    m.expect("runs version one");
    skip_the_tour(m);
    says(r#"{"now": {"name": "one"}, "ready": {"name": "two", "news": ["Threads load faster", "Maps remember where you were", "A new sound for timers"], "more": 4}}"#);
    m.expect("version two is ready");
    thread::sleep(Duration::from_secs(1));
    m.screenshot("17-update");
    assert!(!folder.join("wanted").exists());
    // The button on Home.
    m.keys(&["tab"]);
    m.keys(&["ret"]);
    m.expect("requested: update");
    m.expect("finished: ok");
    assert!(folder.join("wanted").exists());
    m.kill();
    says(r#"{"now": {"name": "two", "news": ["Threads load faster"]}}"#);
    boot_online(m);
    m.expect("runs version two");
    thread::sleep(Duration::from_secs(1));
    m.screenshot("17-updated");
}

/// Undo, go back, and erase for good, with the plug pulled after each.
fn goes_back_in_time(m: &mut Machine) {
    boot_online(m);
    m.type_line("/write todo first");
    m.expect("wrote todo (5 B)");
    m.type_line("plan my day");
    m.expect("turn 1 ended");
    m.type_line("/undo");
    m.expect("went back to event");
    m.kill();
    boot(m);
    m.type_line("/write secret hunter2");
    let line = m.expect("wrote secret");
    let secret = line.split_whitespace().skip_while(|w| *w != "EV").nth(1).expect("each event has its number");
    m.type_line("/write todo second try");
    m.expect("wrote todo (10 B)");
    m.type_line(&format!("go back to event {secret}"));
    m.expect("everything went back to event");
    m.kill();
    boot(m);
    m.type_line("/erase secret");
    m.expect("erased secret from history");
    m.kill();

    // Look at what is really on the disk.
    let disk = Image(fs::File::options().read(true).write(true).open(m.dir.join("disk.img")).unwrap());
    let mut rt = fos_sim::open(disk, 0, fos_sim::EXTENSIONS).ok().expect("the disk opens").0;
    assert_eq!(&*rt.state().files["todo"].content, "first");
    assert!(!rt.state().files.contains_key("secret"));
    assert!(rt.state().views.is_empty(), "undo left the view");
    let mut second = false;
    for n in 1..=rt.state().events {
        let was = rt.past(Moment::Event(n)).expect("all of it is still there");
        assert!(!format!("{was:?}").contains("hunter2"), "event {n} still has the secret");
        second |= was.files.get("todo").is_some_and(|f| &*f.content == "second try");
    }
    assert!(second, "what was undone must stay in history");
}

fn mouse_presses_a_button(m: &mut Machine) {
    boot_online(m);
    skip_the_tour(m);
    m.type_line("plan my day");
    m.expect("view Today opened");
    thread::sleep(Duration::from_millis(400));
    // The pointer starts in the middle of the screen. The pill is below it,
    // and the button at its end opens the conversation.
    m.move_mouse(193, 350);
    m.click();
    thread::sleep(Duration::from_millis(900));
    m.screenshot("7-conversation");
    m.move_mouse(-463, -206);
    m.click();
    thread::sleep(Duration::from_millis(900));
    m.screenshot("7-mouse");
    // On Home, press the button that opens the saved view.
    m.move_mouse(-226, -190);
    let from = m.said_since_the_last_start.len();
    // The last bit of the way and the press come in one report.
    m.move_and_press_in_one_packet(0, -200);
    m.button(false);
    m.expect_after(from, "user      view Today opened");
    // A quick turn of the wheel comes in one report, and goes as far as it says, that way.
    m.type_line("/help");
    thread::sleep(Duration::from_millis(900));
    let shot = |m: &mut Machine| {
        let path = m.dir.join("wheel.ppm");
        m.qmp("screendump", fos_json::json!({"filename": path.to_str()}));
        fs::read(path).unwrap()
    };
    let before = shot(m);
    let notch = |down: bool| fos_json::json!({"type": "btn", "data": {"button": "wheel-down", "down": down}});
    let turn: Vec<_> = (0..15).flat_map(|_| [notch(true), notch(false)]).collect();
    m.qmp("input-send-event", fos_json::json!({"events": turn}));
    thread::sleep(Duration::from_millis(900));
    let after = shot(m);
    let moved = before.iter().zip(&after).filter(|(a, b)| a.abs_diff(**b) > 40).count();
    assert!(moved > 50_000, "only {moved} colours changed");
}

/// A screen with twice as many pixels shows the same at the same size, only sharper, and a press
/// lands where the pointer is.
fn a_sharp_screen_is_drawn_sharp(m: &mut Machine) {
    m.has_a_sharp_screen = true;
    m.shares_its_memory_with_us = true;
    boot_online(m);
    skip_the_tour(m);
    m.type_line("plan my day");
    m.expect("view Today opened");
    thread::sleep(Duration::from_millis(900));
    let picture = m.picture.lock().unwrap().unwrap();
    assert_eq!((picture.width, picture.height), (2560, 1600));
    m.screenshot("7-sharp");
    // This format has the colours as they are, after a short header.
    let path = m.dir.join("sharp.ppm");
    m.qmp("screendump", fos_json::json!({"filename": path.to_str()}));
    let shot = fs::read(path).unwrap();
    let colours = &shot[shot.len() - 3 * 2560 * 1600..];
    let at = |x: usize, y: usize| &colours[3 * (2560 * y + x)..][..3];
    // Drawn for one pixel and then doubled, every block of two by two would be of one colour.
    let mixed = (0..800).flat_map(|y| (0..1280).map(move |x| (2 * x, 2 * y)));
    let mixed = mixed.filter(|&(x, y)| at(x, y) != at(x + 1, y)).count();
    assert!(mixed > 5000, "only {mixed} blocks are sharp");
    // The same way as in `mouse_presses_a_button`, with every step twice as long.
    m.move_mouse(386, 700);
    m.click();
    thread::sleep(Duration::from_millis(900));
    m.move_mouse(-926, -412);
    m.click();
    thread::sleep(Duration::from_millis(900));
    m.move_mouse(-452, -780);
    let from = m.said_since_the_last_start.len();
    m.click();
    m.expect_after(from, "user      view Today opened");
}

/// The viewer's page brings up a phone's keyboard for a tap in these places, and nowhere else.
fn knows_where_its_texts_are(m: &mut Machine) {
    m.shares_its_memory_with_us = true;
    boot_online(m);
    let texts = |m: &Machine| m.picture.lock().unwrap().unwrap().places_to_type_in(m.memory.as_ref().unwrap());
    let inside = |all: &[vm::XYWidthHeight], x, y| all.iter().any(|t| (t[0]..t[0] + t[2]).contains(&x) && (t[1]..t[1] + t[3]).contains(&y));
    m.type_line("plan my day");
    m.expect("view Today opened");
    thread::sleep(Duration::from_millis(900));
    let closed = texts(m);
    assert!(inside(&closed, 640, 750), "the prompt: {closed:?}");
    assert!(!inside(&closed, 833, 750), "the button at its end: {closed:?}");
    assert!(!inside(&closed, 640, 20), "the status line: {closed:?}");
    // They follow what is on the screen: a long prompt takes more room.
    m.type_text(&"many words ".repeat(12));
    thread::sleep(Duration::from_millis(900));
    let long = texts(m);
    assert!(long != closed && inside(&long, 640, 750), "a long prompt: {long:?}");
}

/// The program that a browser runs, on a real WebSocket to the viewer.
struct Elsewhere {
    tab: fos_web::Tab<Image>,
    socket: tungstenite::WebSocket<std::net::TcpStream>,
    parts: Vec<u8>,
    from: Instant,
}

impl Elsewhere {
    fn new(port: u16, path: &str) -> Self {
        let s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        let (socket, _) = tungstenite::client(format!("ws://127.0.0.1:{port}{path}"), s).unwrap();
        socket.get_ref().set_read_timeout(Some(Duration::from_millis(5))).unwrap();
        let mut e = Elsewhere { tab: fos_web::Tab::of_a_machine_on_another_computer("elsewhere".into(), None, fos_sim::spaces()), socket, parts: vec![], from: Instant::now() };
        e.tab.event(0, fos_web::Event::PageSize(800, 600), b"").unwrap();
        e
    }
    /// Go around until this holds. False if the connection ended before.
    fn until(&mut self, what: &str, done: impl Fn(&fos_harness::State) -> bool) -> bool {
        while !self.tab.state_as_far_as_it_knows().is_some_and(&done) {
            let up = self.from.elapsed().as_millis() as u64;
            assert!(self.from.elapsed() < vm::STUCK, "never got to: {what}");
            self.tab.step(1_800_000_000_000 + up, up).unwrap();
            for note in self.tab.notes_for_other_tabs() {
                if self.socket.send(fos_json::to_string(&note).into()).is_err() {
                    return false;
                }
            }
            match self.socket.read() {
                Ok(m) => {
                    self.parts.extend_from_slice(&m.into_data());
                    if self.parts.ends_with(b"\n") {
                        self.tab.event(0, fos_web::Event::NoteOfAnotherTab, &std::mem::take(&mut self.parts)).unwrap();
                    }
                }
                Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                Err(_) => return false,
            }
        }
        true
    }
    fn type_line(&mut self, text: &str) {
        for k in text.chars().map(String::from).chain(["Enter".into()]) {
            self.tab.event(0, fos_web::Event::KeyOrEdit(k), b"").unwrap();
        }
    }
}

/// A browser elsewhere has the same machine, on a screen of its own, also after it restarts.
fn a_browser_shows_the_machine(m: &mut Machine) {
    m.shares_its_memory_with_us = true;
    boot_online(m);
    // More than fits in one piece on the way.
    m.type_line("/get http://10.0.2.100/large");
    m.expect("wrote 10.0.2.100/large (60000 B)");
    // All of it together is more than the way to the relay holds at once, which is about 200 KB on Linux.
    for n in 1..9 {
        m.type_line(&format!("/get http://10.0.2.100/large more{n}"));
        m.expect(&format!("wrote more{n} (60000 B)"));
    }
    let page = Page { html: Packed::new("the page".into()).unwrap(), version: "1".into(), ..Page::default() };
    let address = viewer::start(m, page, Some(0)).unwrap();
    let (port, key) = address.strip_prefix("http://localhost:").unwrap().split_once('/').unwrap();
    let (port, path) = (port.parse().unwrap(), format!("/{key}link?v=1"));
    let get = |path: &str| ureq::get(format!("http://127.0.0.1:{port}{path}")).call().map(|mut r| r.body_mut().read_to_string().unwrap());
    assert_eq!(get(&format!("/{key}")).unwrap(), "the page");
    assert!(get("/").is_err() && get("/link?v=1").is_err(), "it's open to everyone");

    let mut e = Elsewhere::new(port, &path);
    assert!(e.until("everything", |s| s.files.contains_key("10.0.2.100/large")));
    // Not only when the relay happens to be quick.
    for _ in 0..10 {
        assert!(Elsewhere::new(port, &path).until("everything, each time", |s| s.files.contains_key("more8")));
    }
    let mut e = Elsewhere::new(port, &path);
    assert!(e.until("everything", |s| s.files.contains_key("more8")));
    e.type_line("/write there x");
    assert!(e.until("what it wrote", |s| s.files.contains_key("there")));
    m.expect("user      wrote there");
    m.type_line("/write here y");
    assert!(e.until("what was written at the machine", |s| s.files.contains_key("here")));
    e.type_line("plan my day");
    assert!(e.until("a view on its own screen", |s| s.open_on(1) == Some("Today") && s.open_on(0).is_none()));

    // The kernel hands over the cryptography that looks at keys. The broken one comes first, and would count if it didn't.
    let hex = "3059301306072a8648ce3d020106082a8648ce3d03010703420004d642b9ef465e613679c5d930cbc04a4457c480a6eab52a9b32fe1dd0d73151b8976d9ac9b38a17e71516f948c513b654dc838dec30561756b5c7aa05868534a9";
    let key: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..][..2], 16).unwrap()).collect();
    let mut broken = key.clone();
    broken[40] ^= 1;
    for (n, name, key) in [(900, "broken", broken), (901, "whole", key)] {
        let passkey = fos_json::json!({"id": name, "key": fos_app::base64(&key), "site": "localhost", "name": name});
        let note = fos_json::json!({"do": {"tab": "elsewhere", "n": n, "wanted": {"user": {"do": "passkey.add", "passkey": passkey}}}});
        e.socket.send(fos_json::to_string(&note).into()).unwrap();
    }
    assert!(e.until("a passkey", |s| !s.permits.passkeys.is_empty()));
    let names: Vec<_> = e.tab.state_as_far_as_it_knows().unwrap().permits.passkeys.iter().map(|p| &p.name).collect();
    assert_eq!(names, ["whole"]);

    // A page from another version is told so, and gets nothing else.
    let mut old = Elsewhere::new(port, &path.replace("v=1", "v=0"));
    old.socket.get_ref().set_read_timeout(Some(vm::STUCK)).unwrap();
    assert_eq!(old.socket.read().unwrap().into_data(), b"old"[..]);
    assert!(old.socket.read().is_err());

    // The connection ends with the machine, and a new one leads to what was saved.
    let from = m.said_since_the_last_start.len();
    m.type_line("/reboot");
    assert!(!e.until("the end", |_| false));
    m.expect_after(from, "READY");
    let mut e = Elsewhere::new(port, &path);
    assert!(e.until("everything again", |s| ["here", "there"].iter().all(|f| s.files.contains_key(*f))));
}

/// The page, the sheet, the keys and the signatures are all real. Only the finger isn't.
fn someone_approves_in_a_browser(m: &mut Machine) {
    m.shares_its_memory_with_us = true;
    boot_online(m);
    let address = viewer::start(m, PAGE.get().unwrap().clone(), Some(0)).unwrap();
    let out = Command::new("node").args(["--input-type=module", "-", &address]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
    let mut out = out.expect("node");
    out.stdin.take().unwrap().write_all(include_bytes!("approvals.mjs")).unwrap();
    let out = out.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    m.expect("passkey Phone added");
    m.expect("the person approved a request");
    m.expect("passkey Tablet added");
    assert!(!m.said_since_the_last_start.iter().any(|l| l.contains("passkey Laptop added")), "a touch counted for a question that was gone");
}

/// The keys for editing and a drag, as a real keyboard and mouse send them.
fn keys_and_a_drag_edit_text(m: &mut Machine) {
    boot_online(m);
    skip_the_tour(m);
    // Each leaves a name for the file, which the log then shows.
    let wrote = |m: &mut Machine, name: &str| {
        let from = m.said_since_the_last_start.len();
        m.keys(&["home"]);
        m.type_text("/write ");
        m.keys(&["end"]);
        m.type_line(" x");
        m.expect_after(from, &format!("wrote {name} "));
    };
    m.type_text("one two");
    m.keys(&["ctrl", "left"]);
    m.keys(&["ctrl", "backspace"]);
    m.keys(&["end"]);
    m.type_text("six");
    wrote(m, "twosix");

    m.type_text("ab");
    m.keys(&["shift", "left"]);
    m.keys(&["ctrl", "x"]);
    m.keys(&["home"]);
    m.keys(&["ctrl", "v"]);
    m.keys(&["ctrl", "a"]);
    m.keys(&["ctrl", "c"]);
    m.keys(&["right"]);
    m.keys(&["ctrl", "v"]);
    m.keys(&["left"]);
    m.keys(&["delete"]);
    wrote(m, "bab");

    m.type_text("c d");
    m.keys(&["home"]);
    m.keys(&["ctrl", "delete"]);
    m.keys(&["delete"]);
    m.keys(&["shift", "end"]);
    m.type_text("ef");
    m.keys(&["shift", "home"]);
    m.keys(&["ctrl", "right"]);
    wrote(m, "ef");

    // Shift+Enter is a new line, and sends nothing.
    let from = m.said_since_the_last_start.len();
    m.type_text("/write lines a");
    m.keys(&["shift", "ret"]);
    m.type_text("b");
    m.keys(&["ret"]);
    m.expect_after(from, "wrote lines (3 B)");

    // Tab takes the keys away from the prompt, and Ctrl+K brings them back without losing what was typed.
    let from = m.said_since_the_last_start.len();
    m.type_text("/write back x");
    m.keys(&["tab"]);
    m.keys(&["ctrl", "k"]);
    m.keys(&["ret"]);
    m.expect_after(from, "wrote back ");

    // From the end of the text to before its start.
    m.type_text("gone");
    m.move_mouse(100, 350);
    m.button(true);
    m.move_mouse(-400, 0);
    m.button(false);
    // Without the button, moving selects nothing.
    m.move_mouse(300, 0);
    m.type_text("kept");
    wrote(m, "kept");
}

/// On a busy computer the machine's processor can stand still for a while. Nothing typed or pressed meanwhile may get lost,
/// or other cases fail by bad luck.
fn input_waits_for_the_processor(m: &mut Machine) {
    boot(m);
    skip_the_tour(m);
    m.while_its_processor_stands_still(|m| m.type_line("/write typed while nobody was there to take it"));
    m.expect("wrote typed ");
    // As in `keys_and_a_drag_edit_text`. What the drag didn't select stays in the file's name.
    m.type_text("gone");
    m.while_its_processor_stands_still(|m| {
        m.move_mouse(100, 350);
        m.button(true);
        m.move_mouse(-400, 0);
        m.button(false);
    });
    m.type_text("/write dragged");
    m.type_line(" x");
    m.expect("wrote dragged ");
}

fn kernel_panic_recovers(m: &mut Machine) {
    boot_online(m);
    m.type_line("/write keep this");
    m.expect("wrote keep");
    let saved = m.last_event_it_saved();
    let from = m.said_since_the_last_start.len();
    // A hardware fault the kernel can't handle.
    m.qmp("inject-nmi", fos_json::json!({}));
    m.expect_after(from, "PANIC: processor exception 2");
    let open = m.expect_after(from, "OPEN events=");
    assert!(open.contains(&format!("events={} ", saved + 1)), "{open}");
    m.expect_after(from, "READY");
}

/// Our copy of a kernel in which every interrupt spoils all registers.
fn tested() -> PathBuf {
    vm::root().join(format!("run/e2e/kernel-registers-{}.efi", std::process::id()))
}

fn interrupts_leave_the_registers(m: &mut Machine) {
    m.install_for_the_next_start(&tested());
    m.start();
    m.expect("REGISTERS kept through");
    m.expect("READY");
}

/// The kernel starts programs that do what they can't, before it's ready: `space/hostile.frde`.
fn nothing_leaves_its_space(m: &mut Machine) {
    m.install_for_the_next_start(&tested());
    m.start();
    m.expect("SPACES held");
    m.expect("SPACES work");
    m.expect("SPACES share the memory");
    m.expect("READY");
}

fn failed_flush_recovers(m: &mut Machine) {
    // While setting up a new disk.
    m.fails_the_first_flush_after_power_on = true;
    m.start();
    m.expect("PANIC: the disk failed during setup");
    m.expect("READY");
    // WHY: the power goes off while nothing is being written, or repairing that takes the one error that the next start is to meet.
    m.expect("network up");
    m.type_line("/write keep this");
    m.expect("wrote keep");
    m.kill();
    // While recovering an existing one.
    m.start();
    m.expect("trying again");
    let open = m.expect("OPEN events=");
    // WHY: the failed flush was for the boot record, which had in fact reached the disk, and the retry must keep it.
    let a_boot_the_tour_the_memory_the_disk_the_network_the_file_and_two_more_boots = "events=8 ";
    assert!(open.contains("boots=3") && open.contains(a_boot_the_tour_the_memory_the_disk_the_network_the_file_and_two_more_boots), "{open}");
}
