//! Checks that every layer is where it belongs, and then that everything works.
use crate::{
    comments, e2e, lang, marks, names,
    passed::{built, each, hash, here, is_fine, to_build, turn, Passed, Turn, ALL},
    rules,
    vm::root,
};
use fos_json::{json, FromJson, Value};
use fos_sim::rounds::TENTH;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
    thread,
    time::Instant,
};

#[derive(FromJson)]
#[json(deny_unknown_fields)]
struct Layer {
    #[json(default)]
    pure: bool,
    uses: BTreeSet<String>,
    /// Tests that attack it: a file and a test, or "e2e" and a case.
    #[json(default)]
    attacks: Vec<String>,
}
type Layers = BTreeMap<String, Layer>;

/// One of our crates, as it really is.
pub struct Crate {
    pub name: String,
    /// Its folder, from the root of the repo.
    pub folder: String,
    uses: BTreeSet<String>,
    /// The file that starts with its contract, and what is in it.
    pub file: String,
    text: String,
}

/// The part of a contract that is a rule: everything from what the layer owns.
pub fn rules(contract: &str) -> &str {
    contract.find("Owns:").map_or("", |at| &contract[at..])
}

/// What a file says about itself at the top.
pub fn contract(text: &str) -> String {
    text.lines().map_while(|l| l.strip_prefix("//!")).map(|l| l.strip_prefix(' ').unwrap_or(l)).collect::<Vec<_>>().join("\n")
}

impl Crate {
    pub fn contract(&self) -> String {
        contract(&self.text)
    }
}

/// Whatever a person does on this computer goes first.
pub fn nice(program: &str) -> Command {
    let mut c = Command::new("nice");
    c.args(["-n10", program]).current_dir(root());
    c
}

fn cargo() -> Command {
    nice(&std::env::var("CARGO").unwrap_or("cargo".into()))
}

pub fn crates() -> Vec<Crate> {
    // The compiler is by itself, because nothing here is built with it or into it by cargo.
    let all = ["Cargo.toml", "frde-lang/Cargo.toml"].map(|manifest| {
        let out = cargo().args(["metadata", "--no-deps", "--format-version=1", "--manifest-path", manifest]).output().expect("run cargo");
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let all: Value = fos_json::from_slice(&out.stdout).unwrap();
        read(&all, root().to_str().unwrap(), |file| fs::read_to_string(root().join(file)).unwrap())
    });
    all.into_iter().flatten().collect()
}

fn read(all: &Value, root: &str, text: impl Fn(&str) -> String) -> Vec<Crate> {
    let local = |path: &Value| path.as_str().unwrap().strip_prefix(root).unwrap()[1..].to_string();
    let list = |v: &Value| v.as_array().unwrap().clone();
    list(&all["packages"])
        .iter()
        .map(|p| {
            let mut uses = BTreeSet::new();
            for d in list(&p["dependencies"]) {
                let name = d["name"].as_str().unwrap();
                uses.insert(name.to_string());
                if d["path"].is_string() {
                    uses.extend(list(&d["features"]).iter().map(|f| format!("{name}/{}", f.as_str().unwrap())));
                }
            }
            // A feature can also be turned on from a list of features, or by default.
            for (feature, on) in p["features"].as_object().unwrap() {
                for f in list(on).iter().map(|f| f.as_str().unwrap()) {
                    if feature == "default" {
                        uses.insert(format!("{}/{f}", p["name"].as_str().unwrap()));
                    } else if f.contains('/') {
                        uses.insert(f.replace('?', ""));
                    }
                }
            }
            let main = |t: &&Value| ["lib", "bin", "proc-macro"].iter().any(|k| t["kind"][0] == *k);
            let file = local(&list(&p["targets"]).iter().find(main).expect("a library or a program")["src_path"]);
            // Cargo only knows the copies of the layers that `os` made for it.
            let file = file.strip_prefix("target/rust/").map_or(file.clone(), |f| f.replace(".rs", ".frde"));
            Crate {
                name: p["name"].as_str().unwrap().into(),
                folder: local(&p["manifest_path"]).replace("Cargo.toml", ""),
                uses,
                text: text(&file),
                file,
            }
        })
        .collect()
}

/// The tests that a test program runs, without those it skips.
fn not_ignored(program: &str) -> BTreeSet<String> {
    let list = |more: &[&str]| -> BTreeSet<String> {
        let out = Command::new(program).args(["--list", "--format=terse"]).args(more).output().expect("ask a test program");
        assert!(out.status.success(), "{program} can't list its tests");
        String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| l.strip_suffix(": test")).map(String::from).collect()
    };
    &list(&[]) - &list(&["--ignored"])
}

pub struct Program {
    /// Its source, from the root of the repo, or its name if it's made of several.
    pub file: String,
    /// Those, each of which is a module in it.
    pub its: Vec<String>,
    /// The folder of its crate, where cargo would run it too.
    pub folder: String,
    pub path: String,
}
impl Program {
    /// The file of this test and its name in there, as in `layers.toml` and `rules.toml`.
    fn place<'a>(&'a self, test: &'a str) -> (&'a str, &'a str) {
        let apart = test.split_once("::").and_then(|(module, test)| Some((self.its.iter().find(|f| lang::module(f) == module)?, test)));
        apart.map_or((&self.file, test), |(file, test)| (file, test))
    }
}

/// What stays Rust: the tools, the cryptography, and the other end of the simulated internet.
const RUST: [&str; 8] = ["-p", "xtask", "-p", "fos-vault", "-p", "fos-far", "-p", "fos-json-derive"];

/// Build every test program: those of the layers with frde-lang, and those of what stays Rust with cargo.
fn programs(landing: bool) -> Result<Vec<Program>, String> {
    let out = cargo()
        .args(["test", "--no-run", "--quiet", "--message-format=json-render-diagnostics", "--lib", "--bins", "--tests"])
        .args(RUST)
        .output()
        .expect("run cargo");
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into());
    }
    let local = |path: &str| path.strip_prefix(root().to_str().unwrap()).unwrap_or(path).trim_start_matches('/').to_string();
    let text = String::from_utf8_lossy(&out.stdout);
    let all = text.lines().filter_map(|line| {
        let v: Value = fos_json::from_str(line).unwrap_or_default();
        let path = v["executable"].as_str().filter(|_| v["profile"]["test"] == true)?;
        Some(Program {
            file: local(v["target"]["src_path"].as_str()?),
            its: vec![],
            folder: local(v["manifest_path"].as_str()?).replace("Cargo.toml", ""),
            path: path.into(),
        })
    });
    let rust: Vec<Program> = all.collect();
    // The program with the other end is built along with its tests.
    let far = cargo().args(["build", "--quiet", "--profile", "test", "-p", "fos-far"]).status().expect("run cargo");
    if !far.success() {
        return Err("fos-far didn't build".into());
    }
    let layers = lang::tests(&root(), &root().join("target/tests"), None, landing)?;
    Ok(layers.into_iter().chain(rust).collect())
}

/// Whether this code can see more than what is built into it. Then the same
/// program can pass now and fail later.
fn looks_outside(code: &str) -> bool {
    ["fs::", "std::fs", "File::", "process::", "Command::new", "std::net", "TcpStream", "TcpListener", "UdpSocket", "SystemTime", "Instant::now"]
        .iter()
        .any(|word| code.contains(word))
}

/// Whether this program encrypts, for which both sides choose new keys in every run. Then
/// it has the vault in it, which says where in these libraries something went wrong.
fn encrypts(program: &[u8]) -> bool {
    ENCRYPTION.iter().any(|name| names(program, name))
}
const ENCRYPTION: [&str; 2] = ["/rustls-0", "/rustls-rustcrypto-0"];
const PLAIN: [&str; 2] = ["crates/log/src/lib.frde", lang::SAME];

pub fn names(program: &[u8], name: &str) -> bool {
    program.windows(name.len()).any(|w| w[0] == name.as_bytes()[0] && w == name.as_bytes())
}

/// Tests that surely encrypt, and some that surely don't. If one of the names isn't in the first, it wouldn't be
/// found in others either. If one is in the others, too much always runs, and nothing of that is ever remembered as passed.
fn unseen(programs: &[Program]) -> Vec<String> {
    let seen = |file: &str| programs.iter().any(|p| p.file == file && {
        let program = fs::read(&p.path).unwrap();
        ENCRYPTION.iter().all(|name| names(&program, name))
    });
    let hidden = [lang::NEW_KEYS].into_iter().filter(|file| !seen(file)).map(|file| format!("{file} encrypts, but not all of `ENCRYPTION` in check.rs is in it. Correct the names there."));
    let plain = |file: &str| programs.iter().find(|p| p.file == file).map(|p| encrypts(&fs::read(&p.path).unwrap()));
    let loud = PLAIN.into_iter().filter(|file| plain(file) != Some(false)).map(|file| {
        format!("{file} can't encrypt, but it isn't there or has the vault in it. Then its tests always run again. If one of its files encrypts now, move it in `TOGETHER` in lang.rs.")
    });
    hidden.chain(loud).collect()
}

fn code(folder: &Path) -> String {
    let Ok(all) = fs::read_dir(folder) else { return String::new() };
    all.map(|e| e.unwrap().path())
        .map(|p| if p.is_dir() { code(&p) } else if p.extension().is_some_and(|e| e == "rs" || e == "frde") { fs::read_to_string(p).unwrap() } else { String::new() })
        .collect()
}

/// Whether running the test program with this source again can't tell anything new:
/// its seeds are always the same, and it sees nothing else that changes.
pub fn repeats(file: &str, program: &Path) -> bool {
    sees_nothing_else(file) && fs::read(program).is_ok_and(|p| !encrypts(&p))
}

fn sees_nothing_else(file: &str) -> bool {
    let of = |folder: &str| code(&root().join(folder));
    let its = file.split("/src/").next().and_then(|f| f.split("/tests/").next()).unwrap();
    // What the tests share is in `sim`. The other layers are `pure`, but for `web`. What talks to `far` encrypts.
    let all = ["crates/sim/src", "crates/web/src", &format!("{its}/src"), &format!("{its}/tests")].map(of);
    !all.iter().any(|c| looks_outside(c))
}

/// Without these, which ask for other runs than usual.
pub fn usual() -> bool {
    ["CHAOS_RUNS", "SEED"].iter().all(|v| std::env::var_os(v).is_none())
}

/// Test programs running at once. Most use all cores for a while, and then wait for one
/// slow test. More would need too much memory: the 32 tests of `lang::SAME` that run at once take 5 GB, and others up to 2 GB.
const PROGRAMS: usize = 3;
/// Whether a test program measures how long something takes. It runs alone, because
/// others on the same cores make everything slower, and then it fails for nothing.
/// Those that count what was done, as in `crates/run/tests/cost`, don't care about others.
fn measures_time(file: &str) -> bool {
    has(file, &["Instant::now", "elapsed()", "clock_gettime", "schedstat"])
}
/// Whether it measures time or counts steps. Then it gets no marks, which are steps too.
pub fn measures(file: &str) -> bool {
    measures_time(file) || has(file, &["mod cost"])
}
fn has(file: &str, words: &[&str]) -> bool {
    // The tests in `src` are one program. One that is made of several files has none that it could find here: `grouped` in
    // lang.rs has asked for each of them.
    let own = match file.rsplit_once("/src/") {
        Some((its, _)) => code(&root().join(its).join("src")),
        None => fs::read_to_string(root().join(file)).unwrap_or_default(),
    };
    words.iter().any(|word| own.contains(word))
}

/// The cores for those, where a processor has fast and slow ones: the same work takes a slow
/// one up to twice the time, and which one it gets is luck.
fn fast_cores() -> Option<String> {
    Some(fs::read_to_string("/sys/devices/cpu_core/cpus").ok()?.trim().into())
}

/// It starts first, so that it isn't left to run alone at the end.
const SLOWEST: &str = lang::SAME;

/// Which tenth of its rounds this program does, if it has long random tests. The same program always does the same one,
/// and each change to it leads to any of them, so that together they try more than one tenth.
fn tenth(program: &[u8], code: &str) -> Option<u8> {
    names(program, TENTH).then(|| u8::from_str_radix(&code[..2], 16).expect("a hash") % 10)
}

/// Run the test programs whose code hasn't passed exactly as it is now, in any checkout, and
/// those that can end differently. A landing does all rounds of the long random tests, and others only a tenth, and
/// only the tests that enter something that changed. `turn` waits until we may use the whole computer.
pub fn test(programs: &[Program], passed: &Passed, landing: bool, turn: &dyn Fn() -> Option<Turn>) -> bool {
    let mut built: Vec<_> = programs.iter().zip(each(programs, 8, None, |p| built(p.path.as_ref()))).collect();
    built.sort_by_key(|(p, _)| p.file != SLOWEST);
    let turn = turn();
    let start = Instant::now();
    let whole = landing || ALL.load(Relaxed) || !usual();
    // Whether a landing may skip tests too is for the owner to decide. Until then, each one shows whether that would have been right.
    let every = whole;
    let short = AtomicUsize::new(0);
    let (alone, others): (Vec<_>, Vec<_>) = built.into_iter().partition(|(p, _)| measures_time(&p.file));
    let ran = AtomicUsize::new(0);
    let one = |(p, (before, code)): &(&Program, (String, String))| {
        let name = p.file.replace('/', "-");
        let remember = usual() && repeats(&p.file, p.path.as_ref());
        // Where some tests were skipped, or not all rounds were done. That isn't enough if every one has to be.
        let part = format!("{name}-in-part");
        // Only now, because it can fail for someone else while we wait for our turn.
        if remember && (passed.has(&name, code) || !whole && passed.has(&part, code)) {
            return None;
        }
        // Also when someone stops us, an earlier pass says nothing any more.
        [&name, &part].iter().for_each(|n| passed.remove(n, code));
        let (tests, content) = (not_ignored(&p.path), fs::read(&p.path).unwrap_or_default());
        let files: BTreeSet<String> = tests.iter().map(|t| p.place(t).0.to_string()).collect();
        let all = tests.len();
        let tenth = tenth(&content, code).filter(|_| !whole);
        short.fetch_add(tenth.is_some() as usize, Relaxed);
        // What is there now can be another one than `before`, and then nothing is remembered below.
        let marked = remember.then(|| marks::Run::new(passed, &p.file, &content, tests, tenth, every)).flatten();
        let some = marked.as_ref().map_or(all, marks::Run::count);
        ran.fetch_add(some, Relaxed);
        let mut run = match fast_cores().filter(|_| measures_time(&p.file)) {
            Some(cores) => {
                let mut run = nice("taskset");
                run.args(["-c", &cores, &p.path]);
                run
            }
            None => nice(&p.path),
        };
        run.env("FAR", lang::far()).env_remove(TENTH).envs(tenth.map(|n| (TENTH, n.to_string()))).args(marked.iter().flat_map(marks::Run::words));
        // By itself it runs 16 tests at a time, which leaves cores without work once the other programs are done.
        if !p.its.is_empty() {
            run.arg("--at-once=32");
        }
        // Without any names, all would run.
        if marked.is_some() && some == 0 {
            run = Command::new("true");
        }
        let out = run.arg("--quiet").current_dir(root().join(&p.folder)).output().expect("run a test program");
        let same = hash(&[p.path.as_ref()]) == *before;
        marked.filter(|_| same).into_iter().flat_map(marks::Run::over).for_each(|wrong| println!("{wrong}"));
        if !out.status.success() {
            let said = String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).to_string();
            println!("FAILED {}\n{said}", p.file);
            // Of several files, only those with a test that failed.
            for file in files.iter().filter(|f| p.its.is_empty() || said.lines().any(|l| l.starts_with(&format!("{}::", lang::module(f))))) {
                let Some(n) = tenth else { break };
                let words = file.trim_start_matches("crates/").trim_end_matches(".frde").replace("/tests/", " ");
                println!("The long random tests did a tenth of their rounds, which is another one after each change. To repeat these: {TENTH}={n} frde-lang/tests.sh {words}");
            }
            return Some(false);
        }
        if !same {
            // Someone built another one while we waited or ran, so it's not known which one passed.
            println!("FAILED {}: it was built again during the checks. Try again.", p.file);
            return Some(false);
        }
        if remember {
            passed.add(if some == all && tenth.is_none() { &name } else { &part }, code);
        }
        Some(true)
    };
    let all = [each(&others, PROGRAMS, turn.as_ref(), one), each(&alone, 1, turn.as_ref(), one)].concat();
    let ok = all.iter().flatten().all(|ok| *ok);
    if ok {
        let (ran, tests) = (ran.into_inner(), programs.iter().map(|p| not_ignored(&p.path).len()).sum::<usize>());
        println!("ok     tests ({ran} ran, {} were skipped because they would do the same as when they passed, {} s)", tests - ran, start.elapsed().as_secs());
        if short.into_inner() > 0 {
            println!("       The long random tests did a tenth of their rounds. `./os land` does all of them, and so does `./os check --all`.");
        }
    }
    ok
}

/// Every test that really runs, as the file of its program and its name,
/// every e2e case, and the compiler's own tests. The programs say so themselves, so nothing can hide it.
fn running(programs: &[Program]) -> BTreeSet<String> {
    let cases = e2e::CASES.iter().map(|c| format!("e2e {}", c.0));
    let tests = programs.iter().flat_map(|p| not_ignored(&p.path).into_iter().map(move |test| { let (file, test) = p.place(&test); format!("{file} {test}") }));
    cases.chain(tests).chain(lang::SCRIPTS.map(String::from)).chain(lang::IN_CHROME.map(String::from)).collect()
}

/// Attacks that the layers count on, but that don't happen.
fn missing(layers: &Layers, running: &BTreeSet<String>) -> Vec<String> {
    let all = layers.iter().flat_map(|(name, l)| l.attacks.iter().map(move |a| (name, a)));
    all.filter(|(_, a)| !running.contains(*a))
        .map(|(name, a)| format!("layers.toml says that \"{a}\" attacks {name}, but no such test runs. If it moved, change it there. Don't remove it."))
        .collect()
}

/// Everything that isn't as the layers say, each with what to do about it.
fn problems(layers: &Layers, crates: &[Crate]) -> Vec<String> {
    let mut out = vec![];
    for name in layers.keys().filter(|n| !crates.iter().any(|c| c.name == **n)) {
        out.push(format!("layers.toml has {name}, which doesn't exist. Remove it there."));
    }
    for c in crates {
        let (name, file) = (&c.name, &c.file);
        let contract = c.contract();
        for part in ["Owns: ", "Never: ", "Instead: ", "Distrusts: "] {
            if !contract.lines().any(|l| l.starts_with(part) && l.len() > part.len()) {
                out.push(format!("{file} doesn't say what the layer is for. Add a line \"//! {part}...\" at the top, as in the other crates."));
            }
        }
        let Some(layer) = layers.get(name) else {
            out.push(format!("{name} isn't in layers.toml. A new layer is a decision for the owner: ask, then add it. One of the compiler goes in frde-lang/layers.toml."));
            continue;
        };
        for used in c.uses.difference(&layer.uses) {
            out.push(format!(
                "{name} uses {used}, which layers.toml doesn't allow. The code probably belongs in another layer:\n{}\n\
                 If it really belongs here, ask the owner to allow it.",
                rules(&contract)
            ));
        }
        for unused in layer.uses.difference(&c.uses) {
            out.push(format!("layers.toml lets {name} use {unused}, but it doesn't. Remove that there."));
        }
        if layer.attacks.is_empty() && !contract.contains("Distrusts: nothing") {
            out.push(format!("Nothing attacks {name}. Write a test that feeds it the worst of what it distrusts, and name it under `attacks` in layers.toml."));
        }
        let has = |line: &str| c.text.lines().any(|l| l.trim() == line);
        if layer.pure {
            for line in ["#![no_std]", "#![forbid(unsafe_code)]"] {
                if !has(line) {
                    out.push(format!("{file} needs {line}, because the simulator has to run the same code as the machine."));
                }
            }
            if has("extern crate std;") {
                out.push(format!("{file} brings std back. The machine has no operating system: pass in what you need instead."));
            }
        }
    }
    out
}

/// What a TOML file says, read as if it was JSON.
pub fn from_toml<T: FromJson>(text: &str) -> Result<T, String> {
    fn value(v: toml::de::DeValue) -> Value {
        use toml::de::DeValue::*;
        match v {
            String(s) => json!(s),
            Boolean(b) => json!(b),
            Array(a) => a.into_iter().map(|v| value(v.into_inner())).collect(),
            Table(t) => Value::Object(t.into_iter().map(|(k, v)| (k.into_inner().into(), value(v.into_inner()))).collect()),
            // We have no use for the others, and so an error says that it's the wrong kind.
            Integer(_) | Float(_) | Datetime(_) => Value::Null,
        }
    }
    let table = toml::de::DeTable::parse(text).map_err(|e| e.to_string())?;
    fos_json::from_value(value(toml::de::DeValue::Table(table.into_inner()))).map_err(|e| e.to_string())
}

/// Those of the system, and those of the compiler, which has a list of its own.
fn layers() -> Layers {
    let read = |file: &str| -> Layers { from_toml(&fs::read_to_string(root().join(file)).unwrap()).unwrap_or_else(|e| panic!("{file}: {e}")) };
    let (mut all, compiler) = (read("layers.toml"), read("frde-lang/layers.toml"));
    if let Some(why) = mixed(&all, &compiler) {
        panic!("{why}");
    }
    all.extend(compiler);
    all
}
/// What compiles apps, away from the system, and the parts of the compiler that it has: the half that makes instructions.
const COMPILES: (&str, [&str; 4]) = ("fos-run", ["frde-base", "frde-code", "frde-fast", "frde-ir"]);
/// Neither may know the other, except for that. The system's list is the owner's, and this one can't be a way around it.
fn mixed(system: &Layers, compiler: &Layers) -> Option<String> {
    let of = |used: &str| used.split('/').next().unwrap().to_string();
    for (name, layer) in compiler {
        if system.contains_key(name) {
            return Some(format!("{name} is in layers.toml and in frde-lang/layers.toml. It belongs in one of them."));
        }
        if let Some(used) = layer.uses.iter().find(|u| !compiler.contains_key(&of(u))) {
            return Some(format!("{name} uses {used}, but the compiler's layers only use each other."));
        }
    }
    system.iter().find_map(|(name, layer)| {
        let may = |u: &String| name == COMPILES.0 && COMPILES.1.contains(&&u[..]);
        let used = layer.uses.iter().find(|u| compiler.contains_key(&of(u)) && !may(u))?;
        Some(format!("{name} uses {used}, which is a part of the compiler. The system only runs the finished compiler, and only what makes instructions of apps has a part of it."))
    })
}

/// `landing` goes before the checks of others.
pub fn run(landing: bool) {
    let files = here();
    stop_if("layers", &problems(&layers(), &crates()));
    stop_if("comments", &comments::problems());
    let turn_to_build = to_build(landing);
    // Side by side, because each spends much of its time waiting.
    let strict = ["--", "-D", "warnings"];
    let clippy = ["clippy", "--quiet", "--no-deps", "--all-targets"];
    let steps = [
        ("clippy", [&clippy[..], &RUST, &strict].concat()),
        ("examples in the documentation", vec!["test", "--quiet", "--doc", "--workspace", "--exclude", "fos-kernel"]),
        ("dependencies", vec!["deny", "--log-level=error", "check", "advisories", "sources"]),
    ];
    let (ok, programs) = thread::scope(|s| {
        let part = || turn_to_build.clone();
        let running = steps.each_ref().map(|(name, args)| {
            // This one builds nothing, and waits for the internet.
            let its = part().filter(|_| *name != "dependencies");
            s.spawn(move || {
                let _turn = its;
                step(name, args)
            })
        });
        let page = s.spawn(|| {
            let wrong = names::check();
            match wrong.is_empty() {
                true => println!("ok     names in the web page"),
                false => println!("FAILED names in the web page: these don't exist\n{}", wrong.join("\n")),
            }
            wrong.is_empty()
        });
        let language = s.spawn(|| {
            let wrong = lang::problems(&Passed::shared(), &|| turn("build", landing));
            match wrong.is_empty() {
                true => println!("ok     the compiler's own tests"),
                false => println!("FAILED the compiler's own tests\n{}", wrong.join("\n")),
            }
            wrong.is_empty()
        });
        let its = part();
        let built = s.spawn(move || {
            let _turn = its;
            match lang::system(landing) {
                Ok(()) => {
                    println!("ok     the kernel builds, and the web page runs and draws in Chrome");
                    true
                }
                Err(why) => {
                    println!("FAILED to build the system\n{why}");
                    false
                }
            }
        });
        let programs = programs(landing);
        drop(turn_to_build);
        let tests = match &programs {
            Ok(all) => test(all, &Passed::shared(), landing, &|| Some(turn("tests", landing))),
            Err(why) => {
                println!("FAILED to build the tests\n{why}");
                false
            }
        };
        (running.map(|r| r.join().unwrap()).iter().all(|ok| *ok) && page.join().unwrap() & language.join().unwrap() & built.join().unwrap() && tests, programs)
    });
    let Some(programs) = programs.ok().filter(|_| ok) else { std::process::exit(1) };
    stop_if("tests that encrypt", &unseen(&programs));
    stop_if("attacks", &missing(&layers(), &running(&programs)));
    rules_only(landing);
    is_fine(&files);
}

/// Only the last part, for whoever works on a rule or its test.
pub fn rules_only(landing: bool) {
    stop_if("rules", &rules::problems(&root(), landing));
}

fn stop_if(what: &str, wrong: &[String]) {
    if !wrong.is_empty() {
        eprintln!("{}\n\n{} problems with the {what}", wrong.join("\n\n"), wrong.len());
        std::process::exit(1);
    }
    println!("ok     {what}");
}

fn step(name: &str, args: &[&str]) -> bool {
    let out = cargo().args(args).output().expect("run cargo");
    if out.status.success() {
        println!("ok     {name}");
    } else {
        let text = [out.stdout, out.stderr].concat();
        println!("FAILED {name}: cargo {}\n{}", args.join(" "), String::from_utf8_lossy(&text));
    }
    out.status.success()
}

#[cfg(test)]
mod tests {
    use super::*;
    use fos_sim::rounds::part;

    #[test]
    fn the_layers_are_in_order() {
        let wrong = problems(&layers(), &crates());
        assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
    }

    #[test]
    fn the_compiler_stands_by_itself() {
        let of = |all: &[(&str, &str)]| -> Layers {
            all.iter().map(|(name, used)| (name.to_string(), Layer { pure: false, uses: used.split_whitespace().map(String::from).collect(), attacks: vec![] })).collect()
        };
        let compiler = of(&[("base", ""), ("fast", "base base/loud")]);
        assert_eq!(mixed(&of(&[("log", "lz4")]), &compiler), None);
        assert!(mixed(&of(&[("log", "base")]), &compiler).is_some());
        assert!(mixed(&of(&[("base", "")]), &compiler).is_some());
        assert!(mixed(&of(&[("log", "")]), &of(&[("base", "log")])).is_some());
        assert!(mixed(&of(&[]), &of(&[("base", "lz4")])).is_some());
    }

    /// However a feature is turned on, it shows.
    #[test]
    fn features_are_found() {
        let uses = |dependency: Value, features: Value| {
            let target = fos_json::json!({"kind": ["lib"], "src_path": "/r/a/lib.rs"});
            let p = fos_json::json!({"name": "a", "manifest_path": "/r/a/Cargo.toml", "targets": [target],
                "dependencies": [dependency], "features": features});
            let all = read(&fos_json::json!({"packages": [p]}), "/r", |_| String::new());
            all[0].uses.iter().cloned().collect::<Vec<_>>().join(" ")
        };
        let b = |features: Value| fos_json::json!({"name": "b", "path": "/r/b", "features": features});
        let none = fos_json::json!([]);
        assert_eq!(uses(b(none.clone()), fos_json::json!({"x": []})), "b");
        assert_eq!(uses(b(fos_json::json!(["x"])), fos_json::json!({})), "b b/x");
        assert_eq!(uses(b(none.clone()), fos_json::json!({"y": ["b?/x"]})), "b b/x");
        assert_eq!(uses(b(none), fos_json::json!({"default": ["y"], "y": []})), "a/y b");
    }

    #[test]
    #[ignore = "it is here to be skipped, for the test below"]
    fn skipped() {}

    /// These may be remembered as passed, and our own tests never.
    #[test]
    fn only_tests_that_see_nothing_else_are_remembered() {
        assert!(!sees_nothing_else("xtask/src/main.rs"));
        assert!(sees_nothing_else("crates/sim/tests/history.frde"), "If `sim` or its tests now use files, the clock or the network, test that in xtask instead.");
        assert!(!encrypts(b"/fontdue-0.9.3/src/font.rs"));
        assert!(encrypts(b"/rustls-0.23.49/src/conn.rs"));
        assert!(encrypts(&fs::read(std::env::current_exe().unwrap()).unwrap()), "ours has all of the vault");
        // Each of the names has to be in both of the first, and none in the last.
        let (path, plain) = (std::env::temp_dir().join(format!("fos-encrypts-{}", std::process::id())), std::env::temp_dir().join(format!("fos-plain-{}", std::process::id())));
        let of = |file: &str, path: &Path| Program { file: file.into(), its: vec![], folder: String::new(), path: path.to_str().unwrap().into() };
        let all = [of(lang::NEW_KEYS, &path), of(PLAIN[0], &plain), of(PLAIN[1], &plain)];
        let wrong = |names: &[&str], in_plain: &str| {
            fs::write(&path, names.join(" ")).unwrap();
            fs::write(&plain, in_plain).unwrap();
            unseen(&all).len()
        };
        assert_eq!((wrong(&ENCRYPTION, ""), wrong(&ENCRYPTION[1..], ""), wrong(&ENCRYPTION[..1], ""), wrong(&ENCRYPTION, ENCRYPTION[0])), (0, 1, 1, 2));
        wrong(&ENCRYPTION, "");
        assert_eq!([&all[..2], &all[1..], &[]].map(|some| unseen(some).len()), [1, 1, 3], "each has to be there");
        fs::remove_file(&plain).unwrap();
        fs::remove_file(&path).unwrap();
    }

    /// While we wait for our turn, others can change what we were about to rely on.
    #[test]
    fn nothing_passes_that_did_not_run() {
        let dir = std::env::temp_dir().join(format!("fos-check-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (path, ran) = (dir.join("program"), dir.join("ran"));
        // Another process writes it, because a file that we have open can't be started.
        let build = |end: &str, names: &str| {
            let text = format!("printf '#!/bin/sh\\n[ \"$1\" = --list ] && {{ [ \"$3\" ] || echo one: test; exit; }}\\necho >> {}\\n{end}\\n# {names}\\n' > {1} && chmod +x {1}", ran.display(), path.display());
            assert!(Command::new("sh").args(["-c", &text]).status().unwrap().success());
        };
        let runs = || fs::read_to_string(&ran).unwrap_or_default().lines().count();
        // One that is remembered, and one that never is.
        for (file, names) in [("crates/sim/tests/history.frde", "nothing"), ("crates/sim/tests/net.frde", "/rustls-0.23.49")] {
            let build = |end: &str| build(end, names);
            let passed = Passed::at(dir.join("passed"));
            let all = [Program { file: file.into(), its: vec![], folder: String::new(), path: path.to_str().unwrap().into() }];
            let look = |meanwhile: &dyn Fn()| {
                let before = runs();
                let ok = test(&all, &passed, false, &|| {
                    meanwhile();
                    None
                });
                (ok, runs() - before)
            };
            let remembered = usual() && names == "nothing";
            build("exit 0");
            assert_eq!(look(&|| {}), (true, 1));
            assert_eq!(look(&|| {}), (true, !remembered as usize));
            // It fails for someone else.
            assert_eq!(look(&|| passed.remove(&file.replace('/', "-"), &built(&path).1)), (true, 1));
            // A fix comes while the broken one waits, and is taken back.
            build("exit 1");
            assert_eq!(look(&|| build("exit 0")), (false, 1), "{file}");
            build("exit 1");
            assert_eq!(look(&|| {}), (false, 1), "{file}");
            assert_eq!(look(&|| {}), (false, 1), "{file}");
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    /// The long random tests do a tenth of their rounds in a check. A landing only believes what did all of them.
    #[test]
    fn a_landing_does_all_rounds() {
        let all: Vec<u64> = (0..10).flat_map(|n| part(560..620, n)).collect();
        assert_eq!(all, (560..620).collect::<Vec<_>>(), "in order, and each once");
        for many in 1..25 {
            let parts: Vec<_> = (0..10).map(|n| part(7..7 + many, n)).collect();
            assert!(parts.iter().all(|p| !p.is_empty()) && parts.iter().cloned().flatten().collect::<BTreeSet<_>>() == (7..7 + many).collect(), "{many}: {parts:?}");
        }

        let dir = std::env::temp_dir().join(format!("fos-tenth-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (path, said) = (dir.join("program"), dir.join("said"));
        let build = |text: &str| {
            let text = format!("printf '#!/bin/sh\\n[ \"$1\" = --list ] && exit\\necho \"$(env | grep ENTH=)\" >> {}\\n# {text}\\n' > {1} && chmod +x {1}", said.display(), path.display());
            assert!(Command::new("sh").args(["-c", &text]).status().unwrap().success());
        };
        let passed = Passed::at(dir.join("passed"));
        let programs = [Program { file: "crates/sim/tests/history.frde".into(), its: vec![], folder: String::new(), path: path.to_str().unwrap().into() }];
        // Which rounds it did, if it ran.
        let look = |landing: bool| {
            let _ = fs::remove_file(&said);
            assert!(test(&programs, &passed, landing, &|| None));
            fs::read_to_string(&said).ok().map(|s| s.trim().to_string())
        };
        // A program that says so with the whole name would have it in it.
        let all = || Some(String::new());
        if usual() {
            build("TENTH");
            let first = look(false);
            assert!(first.as_ref().and_then(|n| n.strip_prefix("TENTH=")).is_some_and(|n| n.parse::<u8>().is_ok_and(|n| n < 10)), "{first:?}");
            assert_eq!([look(false), look(true), look(true), look(false)], [None, all(), None, None], "what did a tenth isn't whole, and what did all is enough for both");
            // The same program does the same again, and others together do all of them.
            fs::remove_dir_all(dir.join("passed")).unwrap();
            assert_eq!(look(false), first);
            let again: BTreeSet<_> = (0..50).map(|_| tenth(&fs::read(&path).unwrap(), &built(&path).1).map(|n| format!("TENTH={n}"))).collect();
            assert_eq!(again, [first].into());
            let some: BTreeSet<_> = (0..200).map(|n| { build(&format!("TENTH {n}")); tenth(&fs::read(&path).unwrap(), &built(&path).1) }).collect();
            assert_eq!(some, (0..10).map(Some).collect());
            // One without such tests always does everything, so that counts for a landing too.
            build("nothing");
            assert_eq!([look(false), look(true)], [all(), None]);
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_measures_time_runs_alone() {
        for (file, alone) in [("xtask/src/main", true), ("crates/sim/examples/scale", true), ("crates/sim/tests/tools", false), ("crates/run/tests/language", false), ("crates/json/tests/hostile", false),
            ("crates/sim/tests/history", false), ("crates/sim/tests/screen", false), ("crates/ui/src/lib", false)] {
            let ending = if file.starts_with("xtask") { "rs" } else { "frde" };
            assert_eq!(measures_time(&format!("{file}.{ending}")), alone, "{file}");
        }
        let counts = ["sim/tests/tools", "run/tests/language", "json/tests/hostile", "sim/tests/history", "sim/tests/screen"].map(|f| measures(&format!("crates/{f}.frde")));
        assert_eq!(counts, [true, true, true, false, false]);
    }

    /// Also in one program with others, a test is called as it is in `layers.toml` and `rules.toml`.
    #[test]
    fn a_test_keeps_its_name() {
        let of = |its: &[&str]| Program { file: "a/tests/all".into(), its: its.iter().map(|f| f.to_string()).collect(), folder: String::new(), path: String::new() };
        let all = of(&["a/tests/one.frde", "a/tests/two.frde"]);
        assert_eq!([all.place("two::deep::x"), all.place("three::x"), all.place("x")], [("a/tests/two.frde", "deep::x"), ("a/tests/all", "three::x"), ("a/tests/all", "x")]);
        assert_eq!(of(&[]).place("one::x"), ("a/tests/all", "one::x"));
    }

    #[test]
    fn a_skipped_attack_does_not_count() {
        let all = not_ignored(std::env::current_exe().unwrap().to_str().unwrap());
        assert!(all.contains("check::tests::a_skipped_attack_does_not_count"), "{all:?}");
        assert!(!all.contains("check::tests::skipped"), "{all:?}");
    }

    #[test]
    fn every_mistake_is_found() {
        let good = "//! A layer.\n//!\n//! Owns: a\n//! Never: b\n//! Instead: c\n//! Distrusts: d\n#![no_std]\n#![forbid(unsafe_code)]\n";
        let layers: Layers = from_toml("[a]\npure = true\nuses = [\"b\"]\nattacks = [\"t.rs x\"]").unwrap();
        let look = |layers: &Layers, name: &str, uses: &[&str], text: &str| {
            let uses = uses.iter().map(|u| u.to_string()).collect();
            let c = Crate { name: name.into(), folder: "a/".into(), uses, file: "a.rs".into(), text: text.into() };
            problems(layers, &[c])
        };
        let found = |name: &str, uses: &[&str], text: &str| look(&layers, name, uses, text);
        assert_eq!(found("a", &["b"], good), [""; 0]);
        for (uses, text, what) in [
            (&["b", "c"][..], good.to_string(), "a uses c"),
            (&["b", "b/x"], good.to_string(), "a uses b/x"),
            (&[], good.to_string(), "lets a use b"),
            (&["b"], good.replace("Never: b", "Never: "), "Never: "),
            (&["b"], good.replace("Instead", "Or"), "Instead: "),
            (&["b"], good.replace("Distrusts", "Likes"), "Distrusts: "),
            (&["b"], good.replace("#![no_std]", "#![cfg_attr(x, no_std)]"), "needs #![no_std]"),
            (&["b"], good.replace("forbid", "deny"), "needs #![forbid"),
            (&["b"], format!("{good}extern crate std;"), "brings std back"),
        ] {
            let all = found("a", uses, &text);
            assert!(all.len() == 1 && all[0].contains(what), "{what}: {all:?}");
        }
        assert_eq!(found("z", &[], good).len(), 2, "one is new and one is gone");
        assert!(missing(&layers, &["t.rs x".to_string()].into()).is_empty());
        assert!(missing(&layers, &["t.rs xy".to_string()].into())[0].contains("no such test runs"));
        let safe: Layers = from_toml("[a]\npure = true\nuses = [\"b\"]").unwrap();
        assert!(look(&safe, "a", &["b"], good)[0].contains("Nothing attacks a"));
        assert_eq!(look(&safe, "a", &["b"], &good.replace("Distrusts: d", "Distrusts: nothing")), [""; 0]);
    }
}
