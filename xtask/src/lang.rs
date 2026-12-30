//! Builds what runs on a computer and in a web page, and the tests of the layers, with our own
//! language, which is in `frde-lang/`. Its scripts know which files a program is made of.
use crate::{
    check::{measures, nice, Program},
    land::Res,
    passed::{each, hash, hash_with, Passed, Turn},
    vm::root,
};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// The kernel with the extensions in this list. With `tested`, one that looks after its own registers and says how that went.
pub fn kernel(edition: &Path, tested: bool) -> Res<PathBuf> {
    let to = root().join("target").join(if tested { "kernel-registers.efi" } else { "kernel.efi" });
    let features = if tested { "registers" } else { "" };
    compiler()?;
    done(script(&root(), "k.sh").arg(&to).env("FRDE_OS_EDITION", edition).env("FEATURES", features))?;
    Ok(to)
}

/// What runs in a web page.
pub fn page() -> Res<PathBuf> {
    let to = root().join("target/page.wasm");
    compiler()?;
    done(script(&root(), "web.sh").arg(&to))?;
    Ok(to)
}

/// The same, once the whole system has run in it, in Node. Nothing else goes online. Only who tests or publishes needs Node.
pub fn tried_page() -> Res<PathBuf> {
    let to = page()?;
    let passed = Passed::shared();
    let program = hash(&[&to, &root().join("frde-lang/page.mjs")]);
    if !passed.has("page", &program) {
        done(Command::new("node").current_dir(root().join("frde-lang")).arg("page.mjs").arg(&to))?;
        passed.add("page", &program);
    }
    Ok(to)
}

/// The compiler, which makes itself if its source changed.
pub fn compiler() -> Res<Command> {
    done(&mut script(&root(), "make.sh"))?;
    Ok(nice(root().join("frde-lang/target/frde").to_str().unwrap()))
}

fn script(root: &Path, name: &str) -> Command {
    let mut c = nice("sh");
    // The turn for it is ours to take, so it may not wait for one itself.
    c.current_dir(root.join("frde-lang")).arg(name).env("TURN", "taken");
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
    (SAME, &["history", "world_chaos", "screen", "t3", "browser", "log_chaos", "tabs", "link", "extensions", "panes"]),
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
pub fn tests(copy: &Path, to: &Path, only: Option<&BTreeSet<&str>>) -> Res<Vec<Program>> {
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
            fs::write(&source, modules).map_err(|e| e.to_string())?;
        }
        let whole = if its.is_empty() { test.as_ref() } else { source.as_os_str() };
        // Without the folder of this checkout, which would be in the program: it has to be the same in all of them.
        let words = said(script(copy, "l.sh").arg(layer).env("TEST", whole).env("V", "1"))?.replace(&format!("={}/", copy.display()), "=../");
        let path = to.join(format!("{layer}-{test}"));
        let made = path.with_extension("new");
        done(compiler()?
            .current_dir(copy.join("frde-lang"))
            .args(words.split_whitespace())
            .arg("-o").arg(&made).arg("--with").arg(root().join("frde-lang/target/vault.elf"))
            // Not in a copy without rules, and not where steps are counted.
            .args((only.is_none() && !measures(file)).then_some("--marks"))
            .env("CARGO_MANIFEST_DIR", copy.join(folder)))?;
        fs::rename(&made, &path).map_err(|e| e.to_string())?;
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
