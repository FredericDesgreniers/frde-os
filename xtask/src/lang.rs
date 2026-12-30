//! Builds what runs on a computer and in a web page, and the tests of the layers, with our own
//! language, which is in `frde-lang/`. Its scripts know which files a program is made of.
use crate::{
    check::{measures, nice, Program},
    land::Res,
    passed::{each, hash, hash_with, Passed, Turn},
    site,
    vm::root,
};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// The files of ours that can be in nothing that frde-lang compiles, unless something in there names them: the tools, the documentation,
/// and what is directly in `crates/<layer>/tests`, each a program or a module of one. All others always count.
fn apart(file: &str) -> bool {
    match file.split('/').collect::<Vec<_>>()[..] {
        ["xtask" | "docs", ..] => true,
        ["crates", _, "tests", name] => name.ends_with(".frde"),
        [name] => name.ends_with(".md"),
        _ => false,
    }
}

/// The files in this folder, which is ours or a copy, without what is made from them.
fn list(folder: &Path) -> Res<Vec<String>> {
    if folder != root() {
        let all = within(folder).into_iter().map(|f| f.strip_prefix(folder).unwrap().to_string_lossy().to_string());
        return Ok(all.filter(|f| !f.starts_with("target/")).collect());
    }
    let list = said(Command::new("git").current_dir(folder).args(["ls-files", "-z", "--cached", "--others", "--exclude-standard"]))?;
    Ok(list.split_terminator('\0').filter(|f| folder.join(f).is_file()).map(String::from).collect())
}

/// Those of these files that can be in a program with the tests `its`, and the code in them. In doubt a file is.
fn inside(folder: &Path, files: &[String], its: &[String]) -> (Vec<PathBuf>, String) {
    let parts = |f: &str| f.rsplit_once('/').map_or((String::new(), f.to_string()), |(at, name)| (at.to_string(), name.to_string()));
    let there: BTreeSet<&str> = files.iter().map(|f| &f[..]).collect();
    let (mut rest, mut new): (Vec<&String>, Vec<&String>) = files.iter().partition(|f| apart(f) && !its.contains(f));
    let left: BTreeSet<String> = rest.iter().map(|f| parts(f).1).collect();
    let (mut all, mut text) = (vec![], String::new());
    // Who names which files, as a module, or as in `include_str!` and `#[path]`. And the last folder and the name in all that could be a path.
    let (mut named, mut paths) = (vec![], BTreeSet::new());
    while !new.is_empty() {
        for by in new.iter().filter(|f| [".frde", ".rs"].iter().any(|e| f.ends_with(e))) {
            // What a comment names goes into nothing.
            let code = fs::read_to_string(folder.join(by)).unwrap_or_default();
            let code: String = code.lines().filter(|l| !l.trim_start().starts_with("//")).flat_map(|l| [l, "\n"]).collect();
            let word = |c: char| c.is_alphanumeric() || "_-./".contains(c);
            for w in code.split(|c| !word(c)).filter(|w| left.contains(&parts(w).1)) {
                named.push((parts(w).1, (!w.contains('/')).then(|| w.to_string()).into_iter().collect(), by.to_string()));
            }
            for m in code.split("mod ").skip(1).filter_map(|m| m.split(|c| !word(c)).find(|w| !w.is_empty())) {
                let both = [format!("{m}.frde"), format!("{m}.rs")];
                named.extend(both.iter().filter(|name| left.contains(*name)).map(|name| (name.clone(), both.to_vec(), by.to_string())));
            }
            paths.extend(code.split('"').filter(|t| t.ends_with(".frde") || t.ends_with(".rs")).map(|t| (parts(&parts(t).0).1, parts(t).1)));
            text += &code;
        }
        all.append(&mut new);
        // A name can mean this file from anywhere, but for one case: it has no folder, and another file that it fits is next to whoever says it.
        // Layers have modules that are called like a test. If a path leads to who says it, its modules are looked for where that is written.
        let counts = |f: &String| named.iter().filter(|(name, ..)| *name == parts(f).1).any(|(_, beside, by): &(String, Vec<String>, String)| {
            let (at, own) = parts(by);
            let led = [parts(&at).1, "..".into()].into_iter().any(|to| paths.contains(&(to, own.clone())));
            let next: Vec<_> = beside.iter().map(|b| format!("{at}/{b}")).collect();
            led || next.contains(f) || !next.iter().any(|n| there.contains(&n[..]))
        });
        (new, rest) = rest.into_iter().partition(|f| counts(f));
    }
    all.sort();
    (all.into_iter().map(|f| folder.join(f)).collect(), text)
}

/// All that decides what frde-lang makes of these `words`, as one name: what is in `folder`, which can be a copy of ours, but for
/// other tests than `its`; the libraries, the compiler, the vault, and what the environment says.
fn made_from(folder: &Path, its: &[String], words: &str) -> Res<String> {
    let (mut all, text) = inside(folder, &list(folder)?, its);
    for library in words.split_whitespace().filter_map(|w| Some(w.split_once("=/")?.1.split_once("/src/lib.rs")?.0)) {
        all.extend(within(&Path::new("/").join(library)));
    }
    // These two are ours also for a copy. The scripts take another compiler if someone asks for it.
    all.extend(["frde", "vault.elf"].map(|f| root().join("frde-lang/target").join(f)));
    all.extend(std::env::var_os("FRDE").map(|f| root().join("frde-lang").join(f)).filter(|f| f.is_file()));
    let mut said: Vec<_> = std::env::vars_os().map(|(k, v)| (k.to_string_lossy().to_string(), v)).filter(|(k, _)| k.starts_with("FRDE") || text.contains(&format!("env!(\"{k}\""))).collect();
    said.sort();
    let names: Vec<_> = all.iter().map(|f| f.as_path()).collect();
    Ok(hash_with(&names, &format!("{names:?} {folder:?} {words} {said:?}")))
}

/// Every file in there.
fn within(folder: &Path) -> Vec<PathBuf> {
    let mut all: Vec<_> = fs::read_dir(folder).into_iter().flatten().flat_map(|e| e.map(|e| e.path())).collect();
    all.sort();
    all.into_iter().flat_map(|f| if f.is_dir() { within(&f) } else { vec![f] }).collect()
}

/// Makes this file, unless it's still the one that was made `from` exactly the same. With `every` it's made
/// anyway, and that has to give the same again.
fn once(passed: &Passed, to: &Path, every: bool, from: &dyn Fn() -> Res<String>, make: &dyn Fn() -> Res<()>) -> Res<()> {
    let before = from()?;
    let there = || to.is_file().then(|| hash_with(&[to], &before));
    let was = there().filter(|t| passed.has("made", t));
    if was.is_some() && !every {
        return Ok(());
    }
    make()?;
    let now = there().ok_or(format!("{} wasn't made", to.display()))?;
    // Someone can have changed something meanwhile, and then nobody knows what it was made from.
    if from()? != before {
        return Ok(());
    }
    if let Some(was) = was.filter(|was| *was != now) {
        passed.remove("made", &was);
        return Err(format!("{} is another one now, although `./os check` would have said that nothing in it changed. Something goes into it that `made_from` in lang.rs doesn't know, or the compiler doesn't always do the same. Solve that before anything else.", to.display()));
    }
    passed.add("made", &now);
    Ok(())
}

/// The kernel and what runs in a web page, if they aren't there yet as they would be now.
pub fn system(every: bool) -> Res<()> {
    let (passed, edition) = (Passed::shared(), root().join("extensions/computer.frde"));
    compiler()?;
    done(script(&root(), "vault.sh").arg("--if-older"))?;
    // What runs the apps is a program of its own, which is in both.
    let from = |layer: &str| {
        let [own, runs] = [layer, "run"].map(|l| said(script(&root(), "l.sh").arg(l).env("V", "1")));
        made_from(&root(), &[], &(own? + &runs?))
    };
    once(&passed, &root().join("target/kernel.efi"), every, &|| from("kernel"), &|| kernel(&edition, false, false).map(drop))?;
    once(&passed, &root().join("target/page.wasm"), every, &|| from("web"), &|| page().map(drop))?;
    try_page(&root().join("target/page.wasm"))?;
    try_in_chrome(&root().join("target/page.wasm"))?;
    try_lock(&root().join("target/page.wasm"))
}

/// The kernel with the extensions in this list. With `tested`, one that looks after its own registers and says how that went.
/// With `quick`, functions that didn't change come from the last time. That's for whoever tries something: what is checked
/// and what others get is made in full.
pub fn kernel(edition: &Path, tested: bool, quick: bool) -> Res<PathBuf> {
    let to = root().join("target").join(match (tested, quick) {
        (true, _) => "kernel-registers.efi",
        // By another name, so that nobody can take it for the one that was made in full.
        (_, true) => "kernel-quick.efi",
        _ => "kernel.efi",
    });
    let features = if tested { "registers" } else { "" };
    compiler()?;
    done(script(&root(), "k.sh").arg(&to).env("FRDE_OS_EDITION", edition).env("FEATURES", features).env("FRDE_KEEP", if quick { kept() } else { PathBuf::new() }))?;
    Ok(to)
}

/// Where the compiler keeps functions for the next time. `l.sh` says the same.
fn kept() -> PathBuf {
    PathBuf::from(std::env::var("HOME").expect("a home")).join(".cache/frde-lang/kept")
}

/// What runs in a web page.
pub fn page() -> Res<PathBuf> {
    let to = root().join("target/page.wasm");
    compiler()?;
    done(script(&root(), "web.sh").arg(&to))?;
    Ok(to)
}

/// What that page needs of the vault, to lock its disk. rustc makes it.
pub fn vault() -> Res<PathBuf> {
    let to = root().join("target/vault.wasm");
    done(nice("sh").arg(root().join("crates/vault/page.sh")).arg(&to))?;
    Ok(to)
}

/// The same, once the whole system has run in it, in Node. Nothing else goes online. Only who tests or publishes needs Node.
pub fn tried_page() -> Res<PathBuf> {
    let to = page()?;
    try_page(&to)?;
    Ok(to)
}

fn try_page(page: &Path) -> Res<()> {
    let passed = Passed::shared();
    let program = hash(&[page, &root().join("frde-lang/page.mjs")]);
    if !passed.has("page", &program) {
        done(Command::new("node").current_dir(root().join("frde-lang")).arg("page.mjs").arg(page))?;
        passed.add("page", &program);
    }
    Ok(())
}

/// What only a browser can run: its programs for the graphics processor, and the spaces of apps.
pub const IN_CHROME: [&str; 3] = ["crates/web/tests/draws.mjs", "crates/web/tests/apps.mjs", "crates/web/tests/walls.mjs"];

/// Only who tests needs Chrome.
fn try_in_chrome(page: &Path) -> Res<()> {
    let (passed, [chrome, worker]) = (Passed::shared(), ["tests/chrome.mjs", "page/worker.js"].map(|f| root().join("crates/web").join(f)));
    for file in IN_CHROME {
        let test = root().join(file);
        let name = &file.replace('/', "-");
        let all = hash(&[page, &test, &chrome, &worker]);
        if !passed.has(name, &all) {
            done(nice("node").arg(&test).arg(page))?;
            passed.add(name, &all);
        }
    }
    Ok(())
}

/// Its disk behind a passkey, which only a browser has.
fn try_lock(page: &Path) -> Res<()> {
    let (passed, site, test) = (Passed::shared(), root().join("target/site"), root().join("crates/web/tests/lock.mjs"));
    let all = hash_with(&[&test], &site::files(&site, page, "")?);
    if !passed.has("lock", &all) {
        done(nice("node").arg(&test).arg(&site))?;
        passed.add("lock", &all);
    }
    Ok(())
}

/// The compiler, which makes itself if its source changed.
pub fn compiler() -> Res<Command> {
    done(&mut script(&root(), "make.sh"))?;
    let mut c = nice(root().join("frde-lang/target/frde").to_str().unwrap());
    c.env("FRDE_KEEP", "");
    Ok(c)
}

/// The std that is compiled with what is in this folder. The compiler would take the one of the checkout that it was made in, also for
/// a copy, and then `made_from` would look at another one than went into the program.
fn library(folder: &Path) -> PathBuf {
    folder.join("frde-lang/std/lib.frde")
}

fn script(root: &Path, name: &str) -> Command {
    let mut c = nice("sh");
    // The turn for it is ours to take, so it may not wait for one itself. And nothing comes from the last time, whoever runs us.
    c.current_dir(root.join("frde-lang")).arg(name).env("TURN", "taken").env("FRDE_KEEP", "").env("FRDE_STD", library(root));
    c
}

/// What it said, if it worked. Otherwise that is the error.
fn said(by: &mut Command) -> Res<String> {
    let out = by.output().map_err(|e| format!("{by:?}: {e}"))?;
    let text = |b: &[u8]| String::from_utf8_lossy(b).to_string();
    // Only its first words, because the compiler is told about every library.
    let what: Vec<_> = [by.get_program()].into_iter().chain(by.get_args()).take(4).map(|w| w.to_string_lossy()).collect();
    if out.status.success() { Ok(text(&out.stdout)) } else { Err(format!("{} failed:\n{}{}", what.join(" "), text(&out.stdout), text(&out.stderr))) }
}
fn done(by: &mut Command) -> Res<()> {
    said(by).map(drop)
}

/// The files with tests of the layers in this folder, from there. Those in `src` are one program, named after its root.
fn files(root: &Path) -> Vec<String> {
    let list = |folder: PathBuf| -> Vec<PathBuf> { fs::read_dir(folder).map(|all| all.map(|e| e.unwrap().path()).collect()).unwrap_or_default() };
    let ours = |f: &PathBuf| f.extension().is_some_and(|e| e == "frde");
    let mut all = vec![];
    for layer in list(root.join("crates")) {
        let inside = list(layer.join("src")).iter().any(|f| ours(f) && fs::read_to_string(f).unwrap().contains("#[test]"));
        all.extend(inside.then(|| layer.join("src/lib.frde")));
        all.extend(list(layer.join("tests")).into_iter().filter(ours));
    }
    all.sort();
    all.iter().map(|f| f.strip_prefix(root).unwrap().to_str().expect("a name that is text").to_string()).collect()
}

/// What the tests of this file are in, where it's in one program with others.
pub fn module(file: &str) -> &str {
    file.rsplit('/').next().unwrap().trim_end_matches(".frde")
}

/// The program with the other end of the simulated network, which the tests start. Its profile is the one of these tools.
pub fn far() -> PathBuf {
    root().join("target/debug/fos-far")
}

/// The tests of the simulator share almost everything, so compiling each file by itself takes many times longer. These are one
/// program, in which each file is a module: those that do the same every time, the slowest first, and those that encrypt. The
/// others need a program of their own, because of their heap or because they count steps, and so does one that nobody put here.
const TOGETHER: [(&str, &[&str]); 2] = [
    (SAME, &["history", "world_chaos", "screen", "drawing", "t3", "browser", "log_chaos", "tabs", "link", "extensions", "panes"]),
    (NEW_KEYS, &["effects", "net"]),
];
pub const SAME: &str = "crates/sim/tests/together";
pub const NEW_KEYS: &str = "crates/sim/tests/encrypting";

/// The programs to make of these files: the name of each, and the files that are in it as modules, if it isn't just that file.
fn grouped(mut files: Vec<String>) -> Vec<(String, Vec<String>)> {
    let mut all = vec![];
    for (name, its) in TOGETHER {
        let its = its.iter().map(|f| format!("crates/sim/tests/{f}.frde")).filter(|f| files.contains(f) && !measures(f)).collect::<Vec<_>>();
        files.retain(|f| !its.contains(f));
        all.extend((!its.is_empty()).then(|| (name.to_string(), its)));
    }
    all.into_iter().chain(files.into_iter().map(|f| (f, vec![]))).collect()
}

/// Build the test programs of the layers in `root`, which can be a copy: all, or those of these files.
/// Those that are there as they would be now aren't made again, unless `every` one is.
pub fn tests(copy: &Path, to: &Path, only: Option<&BTreeSet<&str>>, every: bool) -> Res<Vec<Program>> {
    compiler()?;
    done(script(&root(), "vault.sh").arg("--if-older"))?;
    fs::create_dir_all(to).map_err(|e| e.to_string())?;
    let files: Vec<String> = files(copy).into_iter().filter(|f| only.is_none_or(|o| o.contains(&f[..]))).collect();
    let sources = copy.join("target/together");
    fs::create_dir_all(&sources).map_err(|e| e.to_string())?;
    // The compiler uses several cores itself.
    let all = each(&grouped(files), 4, None, |(file, its)| {
        let (folder, name) = file.split_once("/src/").or(file.split_once("/tests/")).unwrap();
        let test = if file.contains("/src/") { "1" } else { name.trim_end_matches(".frde") };
        let layer = folder.trim_start_matches("crates/");
        let source = sources.join(format!("{test}.frde"));
        let modules: String = its.iter().map(|f| format!("#[path = \"../../{f}\"]\nmod {};\n", module(f))).collect();
        if !its.is_empty() {
            fs::write(&source, &modules).map_err(|e| e.to_string())?;
        }
        let whole = if its.is_empty() { test.as_ref() } else { source.as_os_str() };
        // Without the folder of this checkout, which would be in the program: it has to be the same in all of them.
        let words = said(script(copy, "l.sh").arg(layer).env("TEST", whole).env("V", "1"))?.replace(&format!("={}/", copy.display()), "=../");
        let path = to.join(format!("{layer}-{test}"));
        // Not where steps are counted.
        let marks = (!measures(file)).then_some("--marks");
        let from = || made_from(copy, if its.is_empty() { std::slice::from_ref(file) } else { its }, &format!("{words} {modules} {marks:?}"));
        once(&Passed::shared(), &path, every, &from, &|| {
            let made = path.with_extension("new");
            done(compiler()?
                .current_dir(copy.join("frde-lang"))
                .args(words.split_whitespace())
                .arg("-o").arg(&made).arg("--with").arg(root().join("frde-lang/target/vault.elf"))
                .args(marks)
                .env("FRDE_STD", library(copy))
                .env("CARGO_MANIFEST_DIR", copy.join(folder)))?;
            fs::rename(&made, &path).map_err(|e| e.to_string())
        })?;
        Ok(Program { file: file.clone(), its: its.clone(), folder: format!("{folder}/"), path: path.to_str().unwrap().into() })
    });
    all.into_iter().collect()
}

/// The compiler's own tests. The names of those that attack it are in `frde-lang/layers.toml`.
pub const SCRIPTS: [&str; 7] = ["frde-lang/d.sh", "frde-lang/p.sh", "frde-lang/w.sh", "frde-lang/n.sh", "frde-lang/i.sh", "frde-lang/r.sh", "frde-lang/b.sh"];

/// This compiler makes the next ones from now on, in all checkouts on this computer. It's there in one moment, because
/// someone could be using the one before.
fn approve(made: &Path, tried: &str) -> Res<()> {
    let folder = PathBuf::from(std::env::var("HOME").map_err(|e| e.to_string())?).join(".cache/frde-lang");
    let new = folder.join(tried);
    let bad = |e| format!("{}: {e}", folder.display());
    fs::create_dir_all(&folder).and_then(|()| fs::copy(made, &new)).map_err(bad)?;
    // Someone can have made another one while this one was tried.
    if hash(&[&new]) != tried {
        fs::remove_file(&new).map_err(bad)?;
        return Err("the compiler changed while it was tested. Try again.".into());
    }
    fs::rename(&new, folder.join("frde")).map_err(bad)
}

/// The hash of all that decides whether these pass. Another compiler can have made the one that is used here, so it
/// isn't enough that its source is the same.
fn decides(source: &[PathBuf], made: &Path) -> String {
    hash_with(&source.iter().map(|f| f.as_path()).chain([made]).collect::<Vec<_>>(), "")
}

/// What these scripts say is wrong. Each compares with what is written down. `turn` waits until we may use the whole
/// computer: once for each, because they take minutes, and others can go in between.
pub fn problems(passed: &Passed, turn: &dyn Fn() -> Turn) -> Vec<String> {
    if let Err(why) = compiler() {
        return vec![why];
    }
    let list = match said(Command::new("git").current_dir(root()).args(["ls-files", "-z", "--cached", "--others", "--exclude-standard", "frde-lang", "crates/json-derive"])) {
        Ok(list) => list,
        Err(why) => return vec![why],
    };
    let files: Vec<PathBuf> = list.split_terminator('\0').map(|f| root().join(f)).filter(|f| f.is_file()).collect();
    let made = root().join("frde-lang/target/frde");
    let tried = hash(&[&made]);
    let all = decides(&files, &made);
    let (mut wrong, mut new) = (vec![], false);
    for name in SCRIPTS.map(|script| script.trim_start_matches("frde-lang/")) {
        if passed.has(name, &all) {
            continue;
        }
        let _turn = turn();
        new = true;
        passed.remove(name, &all);
        // It says nothing if it's also happy with a compiler that refuses everything, or one that takes everything and makes nothing.
        if ["false", "true"].iter().any(|bad| done(script(&root(), name).env("FRDE", bad)).is_ok()) {
            wrong.push(format!("{name} can't fail: a compiler that does nothing passes it."));
            continue;
        }
        match done(&mut script(&root(), name)) {
            // Only the one that is there from the start to the end is the one that passed.
            Ok(()) if hash(&[&made]) != tried => wrong.push(format!("the compiler changed while {name} tested it. Try again.")),
            Ok(()) => passed.add(name, &all),
            Err(why) => wrong.push(why),
        }
    }
    // One that something is wrong with doesn't make any others.
    if new && wrong.is_empty() {
        wrong.extend(approve(&made, &tried).err());
    }
    wrong
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Otherwise `r.sh` would wait for the turn that we have while we wait for it.
    #[test]
    fn our_scripts_have_our_turn() {
        assert!(script(&root(), "r.sh").get_envs().any(|(name, value)| name == "TURN" && value.is_some_and(|v| !v.is_empty())));
    }

    /// Whatever can be remembered is with nothing that can't be, and no file is lost.
    #[test]
    fn each_file_is_in_one_program() {
        let all = files(&root());
        let made = grouped(all.clone());
        let mut again: Vec<String> = made.iter().flat_map(|(name, its)| if its.is_empty() { vec![name.clone()] } else { its.clone() }).collect();
        again.sort();
        assert_eq!(again, all);
        let its = |name: &str| made.iter().find(|m| m.0 == name).unwrap().1.len();
        assert_eq!([its(SAME), its(NEW_KEYS)], TOGETHER.map(|(_, files)| files.len()), "one of these is gone, or measures something now");
        for alone in ["tools", "heap", "worst"] {
            assert!(made.iter().any(|m| m.0 == format!("crates/sim/tests/{alone}.frde") && m.1.is_empty()), "{alone}");
        }
        // Only what is wanted, as for the rules.
        let one = "crates/sim/tests/net.frde".to_string();
        assert_eq!(grouped(vec![one.clone()]), [(NEW_KEYS.to_string(), vec![one])]);
    }

    /// A file that goes into a program is never left out, and others don't make it again.
    #[test]
    fn what_goes_into_a_program_is_known() {
        let dir = std::env::temp_dir().join(format!("fos-inside-{}", std::process::id()));
        let all = [("crates/a/src/lib.frde", "include_str!(\"words.txt\") mod other; mod both; mod tests { mod turns; }"), ("crates/a/src/words.txt", "it says other.frde"), ("crates/a/tests/one.frde", "include_str!(\"../../../docs/deep.md\") mod helps;"),
            // The layer has a module that is called like this test, and tests of its own in a folder with that name.
            ("crates/a/src/other.frde", ""), ("crates/a/tests/other.frde", "#[path = \"../src/leads.frde\"] mod leads;"), ("crates/a/src/tests/turns.frde", ""), ("crates/a/src/tests/other.frde", ""), ("crates/a/src/deep/tests/turns.frde", ""),
            // The compiler looks for the modules of what a path leads to where that path is written.
            ("crates/a/tests/help/mod.frde", "mod more;"), ("crates/a/tests/more.frde", ""),
            ("crates/a/src/leads.frde", "mod both;"), ("crates/a/src/both.frde", ""), ("crates/a/tests/both.frde", ""),
            ("crates/a/tests/helps.frde", "#[path = \"far.frde\"] mod x;"), ("crates/a/tests/far.frde", ""), ("crates/a/tests/files/x.frde", ""),
            ("docs/deep.md", ""), ("docs/not.md", ""), ("README.md", ""), ("xtask/src/a.rs", ""), ("Cargo.lock", "")];
        for (f, text) in all {
            fs::create_dir_all(dir.join(f).parent().unwrap()).unwrap();
            fs::write(dir.join(f), text).unwrap();
        }
        let files = list(&dir).unwrap();
        assert_eq!(files.iter().collect::<BTreeSet<_>>(), all.map(|f| f.0.to_string()).iter().collect());
        let of = |its: &[&str]| -> Vec<String> {
            let its: Vec<_> = its.iter().map(|f| f.to_string()).collect();
            inside(&dir, &files, &its).0.iter().map(|f| f.strip_prefix(&dir).unwrap().to_str().unwrap().to_string()).collect()
        };
        let always = ["Cargo.lock", "crates/a/src/both.frde", "crates/a/src/deep/tests/turns.frde", "crates/a/src/leads.frde", "crates/a/src/lib.frde", "crates/a/src/other.frde",
            "crates/a/src/tests/other.frde", "crates/a/src/tests/turns.frde", "crates/a/src/words.txt", "crates/a/tests/files/x.frde", "crates/a/tests/help/mod.frde", "crates/a/tests/more.frde"];
        assert_eq!(of(&[]), always);
        for its in [&["crates/a/tests/one.frde", "crates/a/tests/helps.frde", "crates/a/tests/far.frde", "docs/deep.md"][..], &["crates/a/tests/other.frde", "crates/a/tests/both.frde"]] {
            let mut all = [&always[..], its].concat();
            all.sort();
            assert_eq!(of(&its[..1]), all);
        }
        fs::remove_dir_all(&dir).unwrap();
        // In ours, the reference is in the program that includes it, and in no other.
        let files = list(&root()).unwrap();
        let has = |test: &str, file: &str| inside(&root(), &files, &[format!("crates/sim/tests/{test}.frde")]).0.contains(&root().join(file));
        assert_eq!([has("screen", "docs/reference.md"), has("tools", "docs/reference.md")], [true, false]);
        // `ui` has a module with this name.
        assert_eq!([has("panes", "crates/sim/tests/panes.frde"), has("tools", "crates/sim/tests/panes.frde")], [true, false]);
    }

    /// The rules are tried in a copy, while someone can change what is in the checkout.
    #[test]
    fn a_copy_is_compiled_with_what_is_in_it() {
        let dir = std::env::temp_dir().join(format!("fos-copy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for f in list(&root()).unwrap().iter().filter(|f| ["frde-lang/", "crates/", "Cargo."].iter().any(|p| f.starts_with(p))) {
            fs::create_dir_all(dir.join(f).parent().unwrap()).unwrap();
            fs::copy(root().join(f), dir.join(f)).unwrap();
        }
        let (test, std) = ("crates/json/tests/form.frde", library(&dir));
        fs::write(dir.join(test), "#[test] fn its_own() { assert!(std::only_in_the_copy()); }").unwrap();
        let ours = fs::read_to_string(&std).unwrap();
        // Whether the test in there passes.
        let look = |says: bool| {
            fs::write(&std, format!("{ours}\npub fn only_in_the_copy() -> bool {{ {says} }}\n")).unwrap();
            let made = tests(&dir, &dir.join("target/made"), Some(&[test].into()), false).unwrap();
            Command::new(&made[0].path).output().unwrap().status.success()
        };
        assert_eq!([look(true), look(false), look(true)], [true, false, true]);
        // One that only the copy has counts too.
        let from = || made_from(&dir, &[], "").unwrap();
        let before = from();
        fs::write(dir.join("frde-lang/std/only_here.frde"), "").unwrap();
        assert_ne!(from(), before);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_what_would_be_the_same_is_not_made_again() {
        let dir = std::env::temp_dir().join(format!("fos-once-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (to, source) = (dir.join("made"), dir.join("source"));
        let passed = Passed::at(dir.join("passed"));
        let from = || Ok(fs::read_to_string(&source).unwrap());
        // Whether it was made, and how that went.
        let go = |every: bool, make: &dyn Fn()| {
            let ran = std::cell::Cell::new(false);
            let r = once(&passed, &to, every, &from, &|| { ran.set(true); make(); Ok(()) });
            (ran.get(), r.is_ok())
        };
        let copy = || { fs::copy(&source, &to).unwrap(); };
        fs::write(&source, "1").unwrap();
        assert_eq!([go(false, &copy), go(false, &copy), go(true, &copy), go(false, &copy)], [(true, true), (false, true), (true, true), (false, true)]);
        // Someone put another one there, or took it away.
        fs::write(&to, "x").unwrap();
        assert_eq!([go(false, &copy), go(false, &copy)], [(true, true), (false, true)]);
        fs::remove_file(&to).unwrap();
        assert!(go(false, &copy).0);
        // Changed while it was made: nobody knows from which it is.
        fs::write(&source, "2").unwrap();
        assert!(go(false, &|| { copy(); fs::write(&source, "3").unwrap() }).0);
        fs::write(&source, "2").unwrap();
        assert!(go(false, &copy).0);
        // Something else goes into it that `from` doesn't know.
        assert_eq!([go(false, &copy), go(true, &|| fs::write(&to, "other").unwrap())], [(false, true), (true, false)]);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Each of these alone is enough to make it again.
    #[test]
    fn whatever_decides_is_in_the_name() {
        let dir = std::env::temp_dir().join(format!("fos-from-{}", std::process::id()));
        let library = dir.join("library/src/lib.rs");
        for f in [&library, &dir.join("Cargo.lock"), &dir.join("library/src/deep/x.rs")] {
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(f, "1").unwrap();
        }
        let words = format!("a={}:feature", library.display());
        let of = |words: &str| made_from(&dir, &[], words).unwrap();
        let first = of(&words);
        assert_eq!(of(&words), first);
        assert_ne!(of(&words.replace("feature", "other")), first);
        for f in ["library/src/deep/x.rs", "Cargo.lock"] {
            fs::write(dir.join(f), "2").unwrap();
            assert_ne!(of(&words), first, "{f}");
            fs::write(dir.join(f), "1").unwrap();
        }
        assert_eq!(of(&words), first);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn another_compiler_of_the_same_source_is_looked_at_again() {
        let folder = std::env::temp_dir().join(format!("fos-compiler-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let (source, made) = (folder.join("main.rs"), folder.join("frde"));
        fs::write(&source, "same").unwrap();
        let of = |bytes: &str| {
            fs::write(&made, bytes).unwrap();
            decides(std::slice::from_ref(&source), &made)
        };
        let (right, wrong) = (of("right"), of("wrong"));
        assert_ne!(right, wrong);
        assert_eq!(right, of("right"));
        fs::remove_dir_all(&folder).unwrap();
    }
}
