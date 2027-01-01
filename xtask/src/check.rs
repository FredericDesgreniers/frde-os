use crate::{
    comments, e2e, lang, marks, names,
    passed::{built, each, hash, hash_of_all_files_of_this_checkout, remember_that_all_is_fine_with, turn, turn_to_build_unless_all_is_fine, HowMuch, Passed, Results, Turn},
    rules, steps, unused,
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
    #[json(default)]
    attacks: Vec<String>,
}
type Layers = BTreeMap<String, Layer>;

pub struct Crate {
    pub name: String,
    pub folder: String,
    uses: BTreeSet<String>,
    pub file: String,
    text_that_starts_with_its_contract: String,
}

pub fn rules_from_what_it_owns_on(contract: &str) -> &str {
    contract.find("Owns:").map_or("", |at| &contract[at..])
}

pub fn contract(text: &str) -> String {
    text.lines().map_while(|l| l.strip_prefix("//!")).map(|l| l.strip_prefix(' ').unwrap_or(l)).collect::<Vec<_>>().join("\n")
}

impl Crate {
    pub fn contract(&self) -> String {
        contract(&self.text_that_starts_with_its_contract)
    }
}

pub fn nice(program: &str) -> Command {
    let mut c = Command::new("nice");
    c.args(["-n10", program]).current_dir(root()).env_remove(steps::WHERE_A_QUEUE_READS_THEM).env_remove("FRDE_REVIEWS");
    c
}

fn cargo() -> Command {
    nice(&std::env::var("CARGO").unwrap_or("cargo".into()))
}

pub fn crates() -> Vec<Crate> {
    let the_compiler_is_by_itself = "frde-lang/Cargo.toml";
    let all = ["Cargo.toml", the_compiler_is_by_itself].map(|manifest| {
        let out = cargo().args(["metadata", "--no-deps", "--format-version=1", "--manifest-path", manifest]).output().expect("run cargo");
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let all: Value = fos_json::from_slice(&out.stdout).unwrap();
        read(&all, root().to_str().unwrap(), |file| fs::read_to_string(root().join(file)).unwrap())
    });
    let with_pages_of_tags = |mut c: Crate| {
        if c.folder.starts_with("crates/") {
            c.uses.extend(layers_named_in_all(&c.folder, &["src", "tests", "examples"]));
        }
        c
    };
    all.into_iter().flatten().map(with_pages_of_tags).chain(made_of_tags()).collect()
}

// WHY: cargo doesn't know of a layer that's made of tags, as rustc can't read them. So what it uses is what it names.
fn made_of_tags() -> Vec<Crate> {
    let all = fs::read_dir(root().join("crates")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap());
    let only = all.filter(|name| !root().join(format!("crates/{name}/Cargo.toml")).exists());
    only.filter_map(|name| {
        let file = format!("crates/{name}/src/lib.frde");
        let text_that_starts_with_its_contract = fs::read_to_string(root().join(&file)).ok()?;
        let uses = layers_named_in_all(&format!("crates/{name}"), &["tests"]);
        Some(Crate { name: format!("fos-{name}"), folder: format!("crates/{name}/"), uses, text_that_starts_with_its_contract, file })
    })
    .collect()
}

fn layers_named_in_all(folder: &str, but: &[&str]) -> BTreeSet<String> {
    let inside = fs::read_dir(root().join(folder)).into_iter().flatten().map(|e| e.unwrap().path());
    inside.filter(|p| !but.iter().any(|b| p.ends_with(b))).flat_map(|p| match p.extension() {
        Some(e) if e == "frde" => layers_named_in(&fs::read_to_string(&p).unwrap()),
        None if p.is_dir() => layers_named_in_all(p.to_str().unwrap(), &[]),
        _ => BTreeSet::new(),
    }).collect()
}

fn layers_named_in(text: &str) -> BTreeSet<String> {
    let names = text.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|w| w.starts_with("fos_"));
    names.map(|w| w.replace('_', "-")).collect()
}

#[cfg(test)]
#[test]
fn what_a_layer_made_of_tags_uses_is_found() {
    let found = layers_named_in("//! Uses `web-ui`.\nuse fos_web_ui::{icons, Icon};\nfn a() { fos_json::to_string(1); }");
    assert_eq!(found.iter().collect::<Vec<_>>(), ["fos-json", "fos-web-ui"]);
    let of_the_page_about_the_database = layers_named_in_all("crates/web", &["src", "tests"]);
    assert_eq!(of_the_page_about_the_database.iter().collect::<Vec<_>>(), ["fos-web-data", "fos-web-db", "fos-web-ui"]);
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
            let what_os_copied_for_cargo = file.strip_prefix("target/rust/").map(|f| f.replace(".rs", ".frde"));
            let file = what_os_copied_for_cargo.unwrap_or(file);
            Crate {
                name: p["name"].as_str().unwrap().into(),
                folder: local(&p["manifest_path"]).replace("Cargo.toml", ""),
                uses,
                text_that_starts_with_its_contract: text(&file),
                file,
            }
        })
        .collect()
}

fn tests_it_does_not_skip(program: &str) -> BTreeSet<String> {
    let list = |more: &[&str]| -> BTreeSet<String> {
        let out = Command::new(program).args(["--list", "--format=terse"]).args(more).output().expect("ask a test program");
        assert!(out.status.success(), "{program} can't list its tests");
        String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| l.strip_suffix(": test")).map(String::from).collect()
    };
    &list(&[]) - &list(&["--ignored"])
}

type SourceOrNameIfMadeOfSeveral = String;
type SourceThatIsAModuleInIt = String;

pub struct Program {
    pub file: SourceOrNameIfMadeOfSeveral,
    pub its: Vec<SourceThatIsAModuleInIt>,
    pub folder: String,
    pub path: String,
}
impl Program {
    fn file_and_name_as_in_our_lists<'a>(&'a self, test: &'a str) -> (&'a str, &'a str) {
        let apart = test.split_once("::").and_then(|(module, test)| Some((self.its.iter().find(|f| lang::module(f) == module)?, test)));
        apart.map_or((&self.file, test), |(file, test)| (file, test))
    }
}

const WHAT_STAYS_RUST: [&str; 8] = ["-p", "xtask", "-p", "fos-vault", "-p", "fos-far", "-p", "fos-json-derive"];

fn build_test_programs(landing: bool) -> Result<Vec<Program>, String> {
    let out = cargo()
        .args(["test", "--no-run", "--quiet", "--message-format=json-render-diagnostics", "--lib", "--bins", "--tests"])
        .args(WHAT_STAYS_RUST)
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
    let other_end_of_the_simulated_internet = cargo().args(["build", "--quiet", "--profile", "test", "-p", "fos-far"]).status().expect("run cargo");
    if !other_end_of_the_simulated_internet.success() {
        return Err("fos-far didn't build".into());
    }
    let layers = lang::tests(&root(), &root().join("target/tests"), None, landing)?;
    Ok(layers.into_iter().chain(rust).collect())
}

fn can_see_more_than_what_is_built_in(code: &str) -> bool {
    ["fs::", "std::fs", "File::", "process::", "Command::new", "std::net", "TcpStream", "TcpListener", "UdpSocket", "SystemTime", "Instant::now"]
        .iter()
        .any(|word| code.contains(word))
}

fn encrypts_with_new_keys_in_every_run(program: &[u8]) -> bool {
    IN_WHAT_THE_VAULT_SAYS_WHEN_IT_PANICS.iter().any(|name| names(program, name))
}
const IN_WHAT_THE_VAULT_SAYS_WHEN_IT_PANICS: [&str; 2] = ["/rustls-0", "/rustls-rustcrypto-0"];
const SURELY_DO_NOT_ENCRYPT: [&str; 2] = ["crates/harness/src/lib.frde", lang::SAME];

pub fn names(program: &[u8], name: &str) -> bool {
    program.windows(name.len()).any(|w| w[0] == name.as_bytes()[0] && w == name.as_bytes())
}

fn whether_encryption_is_found_where_it_is_and_only_there(programs: &[Program]) -> Vec<String> {
    let seen = |file: &str| programs.iter().any(|p| p.file == file && {
        let program = fs::read(&p.path).unwrap();
        IN_WHAT_THE_VAULT_SAYS_WHEN_IT_PANICS.iter().all(|name| names(&program, name))
    });
    let hidden = [lang::NEW_KEYS].into_iter().filter(|file| !seen(file)).map(|file| format!("{file} encrypts, but not all of `IN_WHAT_THE_VAULT_SAYS_WHEN_IT_PANICS` in check.rs is in it. Correct the names there."));
    let plain = |file: &str| programs.iter().find(|p| p.file == file).map(|p| encrypts_with_new_keys_in_every_run(&fs::read(&p.path).unwrap()));
    let loud = SURELY_DO_NOT_ENCRYPT.into_iter().filter(|file| plain(file) != Some(false)).map(|file| {
        format!("{file} can't encrypt, but it isn't there or has the vault in it. Then its tests always run again. If one of its files encrypts now, move it in `TOGETHER_WITH_THE_SLOWEST_FIRST` in lang.rs.")
    });
    hidden.chain(loud).collect()
}

fn code(folder: &Path) -> String {
    let Ok(all) = fs::read_dir(folder) else { return String::new() };
    all.map(|e| e.unwrap().path())
        .map(|p| if p.is_dir() { code(&p) } else if p.extension().is_some_and(|e| e == "rs" || e == "frde") { fs::read_to_string(p).unwrap() } else { String::new() })
        .collect()
}

pub fn repeats(file: &str, program: &Path) -> bool {
    sees_nothing_else(file) && fs::read(program).is_ok_and(|p| !encrypts_with_new_keys_in_every_run(&p))
}

fn sees_nothing_else(file: &str) -> bool {
    let of = |folder: &str| code(&root().join(folder));
    let its = file.split("/src/").next().and_then(|f| f.split("/tests/").next()).unwrap();
    let shared_by_all_tests = "crates/sim/src";
    // WHY: `far` also looks outside, but whatever talks to it encrypts, and what encrypts is never remembered. The other layers are `pure`.
    let web = "crates/web/src";
    let all = [shared_by_all_tests, web, &format!("{its}/src"), &format!("{its}/tests")].map(of);
    !all.iter().any(|c| can_see_more_than_what_is_built_in(c))
}

pub fn usual() -> bool {
    let ask_for_other_runs = ["CHAOS_RUNS", "SEARCH", "SEED"];
    ask_for_other_runs.iter().all(|v| std::env::var_os(v).is_none())
}

// WHY: more would need too much memory. The 32 tests of `lang::SAME` that run at once take 5 GB, and others up to 2 GB.
const PROGRAMS_AT_ONCE: usize = 3;

// WHY: it runs alone, because others on the same cores make everything slower, and then it fails for nothing.
fn measures_time(file: &str) -> bool {
    has(file, &["Instant::now", "elapsed()", "clock_gettime", "schedstat"])
}
// WHY: it gets no marks, because they are steps too.
pub fn measures_time_or_counts_steps(file: &str) -> bool {
    measures_time(file) || has(file, &["mod cost"])
}
fn has(file: &str, words: &[&str]) -> bool {
    let one_program_for_all_in_src = file.rsplit_once("/src/").map(|(its, _)| code(&root().join(its).join("src")));
    let own = one_program_for_all_in_src.unwrap_or_else(|| {
        // WHY: a program made of several files has no file of its own, and `lang::programs_to_make_of` asked about each of them.
        fs::read_to_string(root().join(file)).unwrap_or_default()
    });
    words.iter().any(|word| own.contains(word))
}

// WHY: the same work takes a slow core up to twice the time, and which one it gets is luck.
fn fast_cores_if_some_are_slow() -> Option<String> {
    Some(fs::read_to_string("/sys/devices/cpu_core/cpus").ok()?.trim().into())
}

const SLOWEST_SO_IT_STARTS_FIRST: &str = lang::SAME;

fn tenth_of_its_long_random_tests(program: &[u8], code: &str) -> Option<u8> {
    names(program, TENTH).then(|| u8::from_str_radix(&code[..2], 16).expect("a hash") % 10)
}

pub fn run_what_has_not_passed_as_it_is(programs: &[Program], passed: &Passed, how_much: HowMuch, turn: &dyn Fn() -> Option<Turn>) -> bool {
    let mut built: Vec<_> = programs.iter().zip(each(programs, 8, None, |p| built(p.path.as_ref()))).collect();
    built.sort_by_key(|(p, _)| p.file != SLOWEST_SO_IT_STARTS_FIRST);
    let turn = turn();
    let start = Instant::now();
    let every = how_much == HowMuch::Everything || !usual();
    let whole = every || how_much == HowMuch::WhatCouldDoSomethingElse;
    let short = AtomicUsize::new(0);
    let (alone, others): (Vec<_>, Vec<_>) = built.into_iter().partition(|(p, _)| measures_time(&p.file));
    let ran = AtomicUsize::new(0);
    let one = |(p, (before, code)): &(&Program, (String, String))| {
        let name = p.file.replace('/', "-");
        let remember = usual() && repeats(&p.file, p.path.as_ref());
        let with_some_tests_or_rounds_left_out = format!("{name}-in-part");
        // WHY: only now, because it can fail for someone else while we wait for our turn.
        if remember && !every && (passed.has(&name, code) || !whole && passed.has(&with_some_tests_or_rounds_left_out, code)) {
            return None;
        }
        // WHY: before it runs, so that nothing is believed if someone stops us.
        [&name, &with_some_tests_or_rounds_left_out].iter().for_each(|n| passed.forget_as_it_runs_again(n, code));
        let (tests, content) = (tests_it_does_not_skip(&p.path), fs::read(&p.path).unwrap_or_default());
        let files: BTreeSet<String> = tests.iter().map(|t| p.file_and_name_as_in_our_lists(t).0.to_string()).collect();
        let all = tests.len();
        let tenth = tenth_of_its_long_random_tests(&content, code).filter(|_| !whole);
        short.fetch_add(tenth.is_some() as usize, Relaxed);
        let marked = remember.then(|| marks::Run::of_those_that_could_do_something_else(passed, &p.file, &content, tests, tenth, every)).flatten();
        let some = marked.as_ref().map_or(all, marks::Run::count);
        ran.fetch_add(some, Relaxed);
        let mut run = match fast_cores_if_some_are_slow().filter(|_| measures_time(&p.file)) {
            Some(cores) => {
                let mut run = nice("taskset");
                run.args(["-c", &cores, &p.path]);
                run
            }
            None => nice(&p.path),
        };
        run.env("FAR", lang::far()).env_remove(TENTH).envs(tenth.map(|n| (TENTH, n.to_string()))).args(marked.iter().flat_map(marks::Run::words));
        // WHY: by itself it runs 16 tests at a time, which leaves cores without work once the other programs are done.
        if !p.its.is_empty() {
            run.arg("--at-once=32");
        }
        let would_run_all_as_it_is_given_no_names = marked.is_some() && some == 0;
        if would_run_all_as_it_is_given_no_names {
            run = Command::new("true");
        }
        let step = format!("tests/{}", p.file);
        steps::begins(&step);
        let out = run.arg("--quiet").current_dir(root().join(&p.folder)).output().expect("run a test program");
        let not_built_again_meanwhile = hash(&[p.path.as_ref()]) == *before;
        marked.filter(|_| not_built_again_meanwhile).into_iter().flat_map(marks::Run::remember_what_passed_and_say_which_marks_are_wrong).for_each(|wrong| println!("{wrong}"));
        if !out.status.success() {
            let said = String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).to_string();
            println!("FAILED {}\n{said}", p.file);
            steps::ends(&step, false, &said);
            let has_a_test_that_failed = |f: &&String| p.its.is_empty() || said.lines().any(|l| l.starts_with(&format!("{}::", lang::module(f))));
            for file in files.iter().filter(has_a_test_that_failed) {
                let Some(n) = tenth else { break };
                let words = file.trim_start_matches("crates/").replace("frde-db/access/", "frde_db/").replace("frde-db/", "db_").trim_end_matches(".frde").replace("/tests/", " ");
                println!("The long random tests did a tenth of their rounds, which is another one after each change. To repeat these: {TENTH}={n} frde-lang/tests.sh {words}");
            }
            return Some(false);
        }
        if !not_built_again_meanwhile {
            println!("FAILED {}: it was built again during the checks. Try again.", p.file);
            steps::ends(&step, false, "it was built again during the checks");
            return Some(false);
        }
        if remember {
            passed.add(if some == all && tenth.is_none() { &name } else { &with_some_tests_or_rounds_left_out }, code);
        }
        steps::ends(&step, true, &format!("{some} of {all} ran"));
        Some(true)
    };
    let all = [each(&others, PROGRAMS_AT_ONCE, turn.as_ref(), one), each(&alone, 1, turn.as_ref(), one)].concat();
    let ok = all.iter().flatten().all(|ok| *ok);
    if ok {
        let (ran, tests) = (ran.into_inner(), programs.iter().map(|p| tests_it_does_not_skip(&p.path).len()).sum::<usize>());
        println!("ok     tests ({ran} ran, {} were skipped because they would do the same as when they passed, {} s)", tests - ran, start.elapsed().as_secs());
        if short.into_inner() > 0 {
            println!("       The long random tests did a tenth of their rounds. `./os land` does all of them, and so does `./os check --all`.");
        }
    }
    ok
}

fn tests_that_really_run(programs: &[Program]) -> BTreeSet<String> {
    let cases = e2e::CASES.iter().map(|c| format!("e2e {}", c.0));
    let tests = programs.iter().flat_map(|p| tests_it_does_not_skip(&p.path).into_iter().map(move |test| { let (file, test) = p.file_and_name_as_in_our_lists(&test); format!("{file} {test}") }));
    cases.chain(tests).chain(lang::TESTS_OF_THE_COMPILER.map(String::from)).chain(lang::IN_CHROME.map(String::from)).collect()
}

fn attacks_that_do_not_happen(layers: &Layers, running: &BTreeSet<String>) -> Vec<String> {
    let all = layers.iter().flat_map(|(name, l)| l.attacks.iter().map(move |a| (name, a)));
    all.filter(|(_, a)| !running.contains(*a))
        .map(|(name, a)| format!("layers.toml says that \"{a}\" attacks {name}, but no such test runs. If it moved, change it there. Don't remove it."))
        .collect()
}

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
                rules_from_what_it_owns_on(&contract)
            ));
        }
        for unused in layer.uses.difference(&c.uses) {
            out.push(format!("layers.toml lets {name} use {unused}, but it doesn't. Remove that there."));
        }
        if layer.attacks.is_empty() && !contract.contains("Distrusts: nothing") {
            out.push(format!("Nothing attacks {name}. Write a test that feeds it the worst of what it distrusts, and name it under `attacks` in layers.toml."));
        }
        let has = |line: &str| c.text_that_starts_with_its_contract.lines().any(|l| l.trim() == line);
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

pub fn from_toml<T: FromJson>(text: &str) -> Result<T, String> {
    fn value(v: toml::de::DeValue) -> Value {
        use toml::de::DeValue::*;
        match v {
            String(s) => json!(s),
            Boolean(b) => json!(b),
            Array(a) => a.into_iter().map(|v| value(v.into_inner())).collect(),
            Table(t) => Value::Object(t.into_iter().map(|(k, v)| (k.into_inner().into(), value(v.into_inner()))).collect()),
            Integer(_) | Float(_) | Datetime(_) => {
                // WHY: a field that we have would be of the wrong kind then, and the error says so.
                Value::Null
            }
        }
    }
    let table = toml::de::DeTable::parse(text).map_err(|e| e.to_string())?;
    fos_json::from_value(value(toml::de::DeValue::Table(table.into_inner()))).map_err(|e| e.to_string())
}

fn layers_of_the_system_and_the_compiler() -> Layers {
    let read = |file: &str| -> Layers { from_toml(&fs::read_to_string(root().join(file)).unwrap()).unwrap_or_else(|e| panic!("{file}: {e}")) };
    let (mut all, compiler) = (read("layers.toml"), read("frde-lang/layers.toml"));
    if let Some(why) = mixed(&all, &compiler) {
        panic!("{why}");
    }
    all.extend(compiler);
    all
}
const COMPILES_APPS: &str = "fos-run";
const PARTS_THAT_MAKE_INSTRUCTIONS: [&str; 4] = ["frde-base", "frde-code", "frde-fast", "frde-ir"];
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
        let may = |u: &String| name == COMPILES_APPS && PARTS_THAT_MAKE_INSTRUCTIONS.contains(&&u[..]);
        let used = layer.uses.iter().find(|u| compiler.contains_key(&of(u)) && !may(u))?;
        Some(format!("{name} uses {used}, which is a part of the compiler. The system only runs the finished compiler, and only what makes instructions of apps has a part of it."))
    })
}

pub fn run(landing: bool) {
    let files = hash_of_all_files_of_this_checkout();
    stop_if("layers", &problems(&layers_of_the_system_and_the_compiler(), &crates()));
    stop_if("comments", &comments::problems());
    let turn_to_build = turn_to_build_unless_all_is_fine(landing);
    let strict = ["--", "-D", "warnings"];
    let clippy = ["clippy", "--quiet", "--no-deps", "--all-targets"];
    let steps = [
        ("clippy", [&clippy[..], &WHAT_STAYS_RUST, &strict].concat()),
        ("examples in the documentation", vec!["test", "--quiet", "--doc", "--workspace", "--exclude", "fos-kernel"]),
        ("dependencies", vec!["deny", "--log-level=error", "check", "advisories", "sources"]),
    ];
    let (ok, programs) = thread::scope(|s| {
        let part = || turn_to_build.clone();
        let running = steps.each_ref().map(|(name, args)| {
            let builds_something = *name != "dependencies";
            let its = part().filter(|_| builds_something);
            s.spawn(move || {
                let _turn = its;
                step(name, args)
            })
        });
        let page = s.spawn(|| {
            steps::begins("names in the web page");
            let wrong = names::missing_in_what_browsers_run();
            steps::ends("names in the web page", wrong.is_empty(), &wrong.join("\n"));
            match wrong.is_empty() {
                true => println!("ok     names in the web page"),
                false => println!("FAILED names in the web page: these don't exist\n{}", wrong.join("\n")),
            }
            wrong.is_empty()
        });
        let language = s.spawn(|| {
            steps::begins("the compiler's own tests");
            let wrong = lang::problems(&Passed::shared_by_checkouts_that_decide_the_same_about(Results::Tests), &|| turn("build", landing));
            steps::ends("the compiler's own tests", wrong.is_empty(), &wrong.join("\n"));
            match wrong.is_empty() {
                true => println!("ok     the compiler's own tests"),
                false => println!("FAILED the compiler's own tests\n{}", wrong.join("\n")),
            }
            wrong.is_empty()
        });
        let its = part();
        let built = s.spawn(move || {
            let _turn = its;
            steps::begins("the kernel and the web page");
            let built = lang::system(landing);
            steps::ends("the kernel and the web page", built.is_ok(), built.as_ref().err().map_or("", |why| why));
            match built {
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
        steps::begins("building the tests");
        let programs = build_test_programs(landing);
        steps::ends("building the tests", programs.is_ok(), programs.as_ref().err().map_or("", |why| why));
        drop(turn_to_build);
        let tests = match &programs {
            Ok(all) => run_what_has_not_passed_as_it_is(all, &Passed::shared_by_checkouts_that_decide_the_same_about(Results::Tests), HowMuch::of(landing), &|| Some(turn("tests", landing))),
            Err(why) => {
                println!("FAILED to build the tests\n{why}");
                false
            }
        };
        (running.map(|r| r.join().unwrap()).iter().all(|ok| *ok) && page.join().unwrap() & language.join().unwrap() & built.join().unwrap() && tests, programs)
    });
    let Some(programs) = programs.ok().filter(|_| ok) else { std::process::exit(1) };
    stop_if("functions that nothing uses", &unused::problems(&root(), &lang::all_programs_of_a_check(&programs), &lang::files_that_nothing_made(&root()).expect("a git repo")));
    stop_if("tests that encrypt", &whether_encryption_is_found_where_it_is_and_only_there(&programs));
    stop_if("attacks", &attacks_that_do_not_happen(&layers_of_the_system_and_the_compiler(), &tests_that_really_run(&programs)));
    rules_only(landing);
    remember_that_all_is_fine_with(&files);
}

pub fn rules_only(landing: bool) {
    steps::begins("rules");
    stop_if("rules", &rules::problems(&root(), landing));
}

fn stop_if(what: &str, wrong: &[String]) {
    steps::ends(what, wrong.is_empty(), &wrong.join("\n\n"));
    if !wrong.is_empty() {
        eprintln!("{}\n\n{} problems with the {what}", wrong.join("\n\n"), wrong.len());
        std::process::exit(1);
    }
    println!("ok     {what}");
}

fn step(name: &str, args: &[&str]) -> bool {
    steps::begins(name);
    let out = cargo().args(args).output().expect("run cargo");
    let text = [out.stdout, out.stderr].concat();
    steps::ends(name, out.status.success(), &String::from_utf8_lossy(if out.status.success() { &[] } else { &text }));
    if out.status.success() {
        println!("ok     {name}");
    } else {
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
        let wrong = problems(&layers_of_the_system_and_the_compiler(), &crates());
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

    #[test]
    fn a_feature_shows_however_it_is_turned_on() {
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

    #[test]
    fn only_tests_that_see_nothing_else_are_remembered() {
        assert!(!sees_nothing_else("xtask/src/main.rs"));
        assert!(sees_nothing_else("crates/sim/tests/history.frde"), "If `sim` or its tests now use files, the clock or the network, test that in xtask instead.");
        assert!(!encrypts_with_new_keys_in_every_run(b"/fontdue-0.9.3/src/font.rs"));
        assert!(encrypts_with_new_keys_in_every_run(b"/rustls-0.23.49/src/conn.rs"));
        assert!(encrypts_with_new_keys_in_every_run(&fs::read(std::env::current_exe().unwrap()).unwrap()), "ours has all of the vault");
        let (path, plain) = (std::env::temp_dir().join(format!("fos-encrypts-{}", std::process::id())), std::env::temp_dir().join(format!("fos-plain-{}", std::process::id())));
        let of = |file: &str, path: &Path| Program { file: file.into(), its: vec![], folder: String::new(), path: path.to_str().unwrap().into() };
        let all = [of(lang::NEW_KEYS, &path), of(SURELY_DO_NOT_ENCRYPT[0], &plain), of(SURELY_DO_NOT_ENCRYPT[1], &plain)];
        let wrong = |names: &[&str], in_plain: &str| {
            fs::write(&path, names.join(" ")).unwrap();
            fs::write(&plain, in_plain).unwrap();
            whether_encryption_is_found_where_it_is_and_only_there(&all).len()
        };
        assert_eq!((wrong(&IN_WHAT_THE_VAULT_SAYS_WHEN_IT_PANICS, ""), wrong(&IN_WHAT_THE_VAULT_SAYS_WHEN_IT_PANICS[1..], ""), wrong(&IN_WHAT_THE_VAULT_SAYS_WHEN_IT_PANICS[..1], ""), wrong(&IN_WHAT_THE_VAULT_SAYS_WHEN_IT_PANICS, IN_WHAT_THE_VAULT_SAYS_WHEN_IT_PANICS[0])), (0, 1, 1, 2));
        wrong(&IN_WHAT_THE_VAULT_SAYS_WHEN_IT_PANICS, "");
        assert_eq!([&all[..2], &all[1..], &[]].map(|some| whether_encryption_is_found_where_it_is_and_only_there(some).len()), [1, 1, 3], "each has to be there");
        fs::remove_file(&plain).unwrap();
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn nothing_passes_that_did_not_run_whatever_others_do_while_we_wait() {
        let dir = std::env::temp_dir().join(format!("fos-check-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (path, ran) = (dir.join("program"), dir.join("ran"));
        // WHY: another process writes it, because a file that we have open can't be started.
        let build = |end: &str, names: &str| {
            let text = format!("printf '#!/bin/sh\\n[ \"$1\" = --list ] && {{ [ \"$3\" ] || echo one: test; exit; }}\\necho >> {}\\n{end}\\n# {names}\\n' > {1} && chmod +x {1}", ran.display(), path.display());
            assert!(Command::new("sh").args(["-c", &text]).status().unwrap().success());
        };
        let runs = || fs::read_to_string(&ran).unwrap_or_default().lines().count();
        let (can_be_remembered, never_is) = (("crates/sim/tests/history.frde", "nothing"), ("crates/sim/tests/net.frde", "/rustls-0.23.49"));
        for (file, names) in [can_be_remembered, never_is] {
            let build = |end: &str| build(end, names);
            let passed = Passed::at(dir.join("passed"));
            let all = [Program { file: file.into(), its: vec![], folder: String::new(), path: path.to_str().unwrap().into() }];
            let look = |meanwhile: &dyn Fn()| {
                let before = runs();
                let ok = run_what_has_not_passed_as_it_is(&all, &passed, HowMuch::ATenthOfTheRounds, &|| {
                    meanwhile();
                    None
                });
                (ok, runs() - before)
            };
            let remembered = usual() && names == "nothing";
            build("exit 0");
            assert_eq!(look(&|| {}), (true, 1));
            assert_eq!(look(&|| {}), (true, !remembered as usize));
            let it_fails_for_someone_else = || passed.forget_as_it_runs_again(&file.replace('/', "-"), &built(&path).1);
            assert_eq!(look(&it_fails_for_someone_else), (true, 1));
            build("exit 1");
            let it_is_fixed_meanwhile = || build("exit 0");
            assert_eq!(look(&it_is_fixed_meanwhile), (false, 1), "{file}");
            build("exit 1");
            assert_eq!(look(&|| {}), (false, 1), "{file}");
            assert_eq!(look(&|| {}), (false, 1), "{file}");
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn ten_tenths_are_all_rounds() {
        let all: Vec<u64> = (0..10).flat_map(|n| part(560..620, n)).collect();
        assert_eq!(all, (560..620).collect::<Vec<_>>(), "in order, and each once");
        for many in 1..25 {
            let parts: Vec<_> = (0..10).map(|n| part(7..7 + many, n)).collect();
            assert!(parts.iter().all(|p| !p.is_empty()) && parts.iter().cloned().flatten().collect::<BTreeSet<_>>() == (7..7 + many).collect(), "{many}: {parts:?}");
        }
    }

    #[test]
    fn a_check_does_a_tenth_and_a_landing_only_believes_all_rounds() {
        let dir = std::env::temp_dir().join(format!("fos-tenth-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (path, said) = (dir.join("program"), dir.join("said"));
        let build = |text: &str| {
            let text = format!("printf '#!/bin/sh\\n[ \"$1\" = --list ] && exit\\necho \"$(env | grep ENTH=)\" >> {}\\n# {text}\\n' > {1} && chmod +x {1}", said.display(), path.display());
            assert!(Command::new("sh").args(["-c", &text]).status().unwrap().success());
        };
        let passed = Passed::at(dir.join("passed"));
        let programs = [Program { file: "crates/sim/tests/history.frde".into(), its: vec![], folder: String::new(), path: path.to_str().unwrap().into() }];
        let rounds_it_did_if_it_ran = |landing: bool| {
            let _ = fs::remove_file(&said);
            assert!(run_what_has_not_passed_as_it_is(&programs, &passed, HowMuch::of(landing), &|| None));
            fs::read_to_string(&said).ok().map(|s| s.trim().to_string())
        };
        // WHY: the program asks for `ENTH`, because it would have long random tests if `TENTH` was in it.
        let all = || Some(String::new());
        if usual() {
            build("TENTH");
            let first = rounds_it_did_if_it_ran(false);
            assert!(first.as_ref().and_then(|n| n.strip_prefix("TENTH=")).is_some_and(|n| n.parse::<u8>().is_ok_and(|n| n < 10)), "{first:?}");
            assert_eq!([rounds_it_did_if_it_ran(false), rounds_it_did_if_it_ran(true), rounds_it_did_if_it_ran(true), rounds_it_did_if_it_ran(false)], [None, all(), None, None], "what did a tenth isn't whole, and what did all is enough for both");
            fs::remove_dir_all(dir.join("passed")).unwrap();
            assert_eq!(rounds_it_did_if_it_ran(false), first);
            let of_the_same_program: BTreeSet<_> = (0..50).map(|_| tenth_of_its_long_random_tests(&fs::read(&path).unwrap(), &built(&path).1).map(|n| format!("TENTH={n}"))).collect();
            assert_eq!(of_the_same_program, [first].into());
            let of_many_programs: BTreeSet<_> = (0..200).map(|n| { build(&format!("TENTH {n}")); tenth_of_its_long_random_tests(&fs::read(&path).unwrap(), &built(&path).1) }).collect();
            assert_eq!(of_many_programs, (0..10).map(Some).collect());
            build("nothing");
            assert_eq!([rounds_it_did_if_it_ran(false), rounds_it_did_if_it_ran(true)], [all(), None], "without such tests a check does all of it, which counts for a landing too");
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
        let counts = ["sim/tests/tools", "run/tests/language", "json/tests/hostile", "sim/tests/history", "sim/tests/screen"].map(|f| measures_time_or_counts_steps(&format!("crates/{f}.frde")));
        assert_eq!(counts, [true, true, true, false, false]);
    }

    #[test]
    fn a_test_keeps_its_name_in_one_program_with_others() {
        let of = |its: &[&str]| Program { file: "a/tests/all".into(), its: its.iter().map(|f| f.to_string()).collect(), folder: String::new(), path: String::new() };
        let all = of(&["a/tests/one.frde", "a/tests/two.frde"]);
        assert_eq!([all.file_and_name_as_in_our_lists("two::deep::x"), all.file_and_name_as_in_our_lists("three::x"), all.file_and_name_as_in_our_lists("x")], [("a/tests/two.frde", "deep::x"), ("a/tests/all", "three::x"), ("a/tests/all", "x")]);
        assert_eq!(of(&[]).file_and_name_as_in_our_lists("one::x"), ("a/tests/all", "one::x"));
    }

    #[test]
    fn a_skipped_attack_does_not_count() {
        let all = tests_it_does_not_skip(std::env::current_exe().unwrap().to_str().unwrap());
        assert!(all.contains("check::tests::a_skipped_attack_does_not_count"), "{all:?}");
        assert!(!all.contains("check::tests::skipped"), "{all:?}");
    }

    #[test]
    fn every_mistake_is_found() {
        let good = "//! A layer.\n//!\n//! Owns: a\n//! Never: b\n//! Instead: c\n//! Distrusts: d\n#![no_std]\n#![forbid(unsafe_code)]\n";
        let layers: Layers = from_toml("[a]\npure = true\nuses = [\"b\"]\nattacks = [\"t.rs x\"]").unwrap();
        let look = |layers: &Layers, name: &str, uses: &[&str], text: &str| {
            let uses = uses.iter().map(|u| u.to_string()).collect();
            let c = Crate { name: name.into(), folder: "a/".into(), uses, file: "a.rs".into(), text_that_starts_with_its_contract: text.into() };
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
        assert!(attacks_that_do_not_happen(&layers, &["t.rs x".to_string()].into()).is_empty());
        assert!(attacks_that_do_not_happen(&layers, &["t.rs xy".to_string()].into())[0].contains("no such test runs"));
        let safe: Layers = from_toml("[a]\npure = true\nuses = [\"b\"]").unwrap();
        assert!(look(&safe, "a", &["b"], good)[0].contains("Nothing attacks a"));
        assert_eq!(look(&safe, "a", &["b"], &good.replace("Distrusts: d", "Distrusts: nothing")), [""; 0]);
    }
}
