use crate::{
    check::{measures_time_or_counts_steps, nice, Program},
    land::Res,
    passed::{each, hash, hash_with, Passed, Results, Turn},
    site,
    unused::{forget_lists_next_to, lists_next_to},
    vm::root,
};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn counts_only_if_something_names_it(file: &str) -> bool {
    match file.split('/').collect::<Vec<_>>()[..] {
        ["xtask" | "docs", ..] => true,
        ["crates" | "frde-db", _, "tests", name] => name.ends_with(".frde"),
        [name] => name.ends_with(".md"),
        _ => false,
    }
}

pub fn files_that_nothing_made(folder: &Path) -> Res<Vec<String>> {
    let is_a_copy_without_git = folder != root();
    if is_a_copy_without_git {
        let all = every_file_in(folder).into_iter().map(|f| f.strip_prefix(folder).unwrap().to_string_lossy().to_string());
        return Ok(all.filter(|f| !f.starts_with("target/")).collect());
    }
    let list = said(Command::new("git").current_dir(folder).args(["ls-files", "-z", "--cached", "--others", "--exclude-standard"]))?;
    Ok(list.split_terminator('\0').filter(|f| folder.join(f).is_file()).map(String::from).collect())
}

type AllCodeInThem = String;

fn files_that_can_be_in_a_program_with(folder: &Path, files: &[String], its: &[String]) -> (Vec<PathBuf>, AllCodeInThem) {
    let folder_and_name = |f: &str| f.rsplit_once('/').map_or((String::new(), f.to_string()), |(at, name)| (at.to_string(), name.to_string()));
    let there: BTreeSet<&str> = files.iter().map(|f| &f[..]).collect();
    let (mut rest, mut new): (Vec<&String>, Vec<&String>) = files.iter().partition(|f| counts_only_if_something_names_it(f) && !its.contains(f));
    let left: BTreeSet<String> = rest.iter().map(|f| folder_and_name(f).1).collect();
    let (mut all, mut text) = (vec![], String::new());
    type Named = (String, Vec<String>, String);
    let mut named_as_a_module_or_in_a_path: Vec<Named> = vec![];
    let mut last_folder_and_name_of_what_could_be_paths = BTreeSet::new();
    while !new.is_empty() {
        for by in new.iter().filter(|f| [".frde", ".rs"].iter().any(|e| f.ends_with(e))) {
            let with_comments = fs::read_to_string(folder.join(by)).unwrap_or_default();
            let code: String = with_comments.lines().filter(|l| !l.trim_start().starts_with("//")).flat_map(|l| [l, "\n"]).collect();
            let word = |c: char| c.is_alphanumeric() || "_-./".contains(c);
            for w in code.split(|c| !word(c)).filter(|w| left.contains(&folder_and_name(w).1)) {
                named_as_a_module_or_in_a_path.push((folder_and_name(w).1, (!w.contains('/')).then(|| w.to_string()).into_iter().collect(), by.to_string()));
            }
            for m in code.split("mod ").skip(1).filter_map(|m| m.split(|c| !word(c)).find(|w| !w.is_empty())) {
                let both = [format!("{m}.frde"), format!("{m}.rs")];
                named_as_a_module_or_in_a_path.extend(both.iter().filter(|name| left.contains(*name)).map(|name| (name.clone(), both.to_vec(), by.to_string())));
            }
            last_folder_and_name_of_what_could_be_paths.extend(code.split('"').filter(|t| t.ends_with(".frde") || t.ends_with(".rs")).map(|t| (folder_and_name(&folder_and_name(t).0).1, folder_and_name(t).1)));
            text += &code;
        }
        all.append(&mut new);
        // WHY: layers have modules that are called like a test, so a name without a folder means the file next to whoever says it, if there is one.
        // The compiler looks for the modules of what a path leads to where that path is written, so for those this says nothing.
        let counts = |f: &String| named_as_a_module_or_in_a_path.iter().filter(|(name, ..)| *name == folder_and_name(f).1).any(|(_, without_a_folder, by)| {
            let (at, own) = folder_and_name(by);
            let a_path_leads_to_it = [folder_and_name(&at).1, "..".into()].into_iter().any(|to| last_folder_and_name_of_what_could_be_paths.contains(&(to, own.clone())));
            let next_to_it: Vec<_> = without_a_folder.iter().map(|b| format!("{at}/{b}")).collect();
            a_path_leads_to_it || next_to_it.contains(f) || !next_to_it.iter().any(|n| there.contains(&n[..]))
        });
        (new, rest) = rest.into_iter().partition(|f| counts(f));
    }
    all.sort();
    (all.into_iter().map(|f| folder.join(f)).collect(), text)
}

fn hash_of_all_that_decides_what_is_made(folder: &Path, its: &[String], words: &str) -> Res<String> {
    let (mut all, text) = files_that_can_be_in_a_program_with(folder, &files_that_nothing_made(folder)?, its);
    for library in words.split_whitespace().filter_map(|w| Some(w.split_once("=/")?.1.split_once("/src/lib.rs")?.0)) {
        all.extend(every_file_in(&Path::new("/").join(library)));
    }
    let ours_also_for_a_copy = ["frde", "vault.elf"].map(|f| root().join("frde-lang/target").join(f));
    all.extend(ours_also_for_a_copy);
    let another_compiler_if_someone_asks_for_it = std::env::var_os("FRDE");
    all.extend(another_compiler_if_someone_asks_for_it.map(|f| root().join("frde-lang").join(f)).filter(|f| f.is_file()));
    let mut said: Vec<_> = std::env::vars_os().map(|(k, v)| (k.to_string_lossy().to_string(), v)).filter(|(k, _)| k.starts_with("FRDE") || text.contains(&format!("env!(\"{k}\""))).collect();
    said.sort();
    let names: Vec<_> = all.iter().map(|f| f.as_path()).collect();
    Ok(hash_with(&names, &format!("{names:?} {folder:?} {words} {said:?}")))
}

fn every_file_in(folder: &Path) -> Vec<PathBuf> {
    let mut all: Vec<_> = fs::read_dir(folder).into_iter().flatten().flat_map(|e| e.map(|e| e.path())).collect();
    all.sort();
    all.into_iter().flat_map(|f| if f.is_dir() { every_file_in(&f) } else { vec![f] }).collect()
}

fn make_unless_nothing_changed(passed: &Passed, to: &Path, anyway: bool, from: &dyn Fn() -> Res<String>, make: &dyn Fn() -> Res<()>) -> Res<()> {
    let before = from()?;
    // WHY: a program can stay the same when what it doesn't use changes, but the list next to it says that too.
    let there = || to.is_file().then(|| {
        let all = [vec![to.to_path_buf()], lists_next_to(to)].concat();
        hash_with(&all.iter().map(PathBuf::as_path).collect::<Vec<_>>(), &before)
    });
    let was = there().filter(|t| passed.has("made", t));
    if was.is_some() && !anyway {
        return Ok(());
    }
    make()?;
    let now = there().ok_or(format!("{} wasn't made", to.display()))?;
    let nobody_knows_what_it_was_made_from = from()? != before;
    if nobody_knows_what_it_was_made_from {
        return Ok(());
    }
    if let Some(was) = was.filter(|was| *was != now) {
        passed.forget_as_it_runs_again("made", &was);
        return Err(format!("{} is another one now, although `./os check` would have said that nothing in it changed. Something goes into it that `hash_of_all_that_decides_what_is_made` in lang.rs doesn't know, or the compiler doesn't always do the same. Solve that before anything else.", to.display()));
    }
    passed.add("made", &now);
    Ok(())
}

pub fn system(every: bool) -> Res<()> {
    let (passed, edition) = (Passed::shared_by_checkouts_that_decide_the_same_about(Results::Tests), root().join("extensions/computer.frde"));
    compiler()?;
    done(script(&root(), "vault.sh").arg("--if-older"))?;
    let from = |layers: &[&str]| {
        let words = layers.iter().map(|l| said(script(&root(), "l.sh").arg(l).env("V", "1"))).collect::<Res<Vec<_>>>()?;
        let visits = ["tests/first.mjs"].map(|f| root().join("crates/web").join(f));
        Ok(hash_with(&visits.each_ref().map(|f| f.as_path()), &hash_of_all_that_decides_what_is_made(&root(), &[], &words.concat())?))
    };
    make_unless_nothing_changed(&passed, &root().join("target/kernel.efi"), every, &|| from(&["kernel", "run"]), &|| kernel(&edition, false, false).map(drop))?;
    make_unless_nothing_changed(&passed, &root().join("target/page.wasm"), every, &|| from(&["web"]), &|| page().map(drop))?;
    make_unless_nothing_changed(&passed, &root().join("target/apps.wasm"), every, &|| from(&["run"]), &|| what_runs_apps().map(drop))?;
    try_in_node(&root().join("target/page.wasm"))?;
    try_in_chrome(&root().join("target/page.wasm"))?;
    try_the_website(&root().join("target/page.wasm"))
}

pub fn kernel(edition_with_its_extensions: &Path, checks_its_own_registers: bool, quick: bool) -> Res<PathBuf> {
    let to = root().join("target").join(match (checks_its_own_registers, quick) {
        (true, _) => "kernel-registers.efi",
        // WHY: by another name, so that nobody can take it for the one that was made in full.
        (_, true) => "kernel-quick.efi",
        _ => "kernel.efi",
    });
    let features = if checks_its_own_registers { "registers" } else { "" };
    compiler()?;
    forget_lists_next_to(&to)?;
    done(script(&root(), "k.sh").arg(&to).env("FRDE_OS_EDITION", edition_with_its_extensions).env("FEATURES", features).env("FRDE_KEEP", if quick { where_l_sh_keeps_unchanged_functions() } else { PathBuf::new() }).envs((!quick).then_some(("USED", &to))))?;
    Ok(to)
}

fn where_l_sh_keeps_unchanged_functions() -> PathBuf {
    PathBuf::from(std::env::var("HOME").expect("a home")).join(".cache/frde-lang/kept")
}

pub fn all_programs_of_a_check(tests: &[Program]) -> Vec<PathBuf> {
    let ours = ["target/kernel.efi", "target/page.wasm", "target/apps.wasm", "frde-lang/target/frde"].map(|p| root().join(p));
    let rust_made_it = |p: &&Program| p.file.ends_with(".rs");
    ours.into_iter().chain(tests.iter().filter(|p| !rust_made_it(p)).map(|p| p.path.clone().into())).collect()
}

pub fn page() -> Res<PathBuf> {
    for_browsers("page.wasm", "web")
}

pub fn rest_of(page: &Path) -> PathBuf {
    page.with_extension("wasm.rest")
}

pub fn what_runs_apps() -> Res<PathBuf> {
    for_browsers("apps.wasm", "run")
}

fn for_browsers(name: &str, layer: &str) -> Res<PathBuf> {
    let to = root().join("target").join(name);
    compiler()?;
    forget_lists_next_to(&to)?;
    done(script(&root(), "web.sh").arg(&to).arg(layer).env("USED", &to))?;
    Ok(to)
}

pub fn page_of_the_database() -> Res<PathBuf> {
    let to = root().join("target/db.js");
    let [components, for_data] = [("fos_web_ui", "web-ui"), ("fos_web_data", "web-data")].map(|(name, layer)| format!("{name}={}", root().join(format!("crates/{layer}/src/lib.frde")).display()));
    done(compiler()?.env("FRDE_STD", std_of(&root())).args(["build", "--js=asks-a-program", &components, &for_data]).arg(root().join("crates/web/db/db.frde")).arg("-o").arg(&to))?;
    Ok(to)
}

pub fn vault_that_locks_the_disk_of_the_page() -> Res<PathBuf> {
    let to = root().join("target/vault.wasm");
    done(nice("sh").arg(root().join("crates/vault/page.sh")).arg(&to))?;
    Ok(to)
}

pub fn page_in_which_the_whole_system_ran() -> Res<PathBuf> {
    let to = page()?;
    try_in_node(&to)?;
    Ok(to)
}

fn try_in_node(page: &Path) -> Res<()> {
    let passed = Passed::shared_by_checkouts_that_decide_the_same_about(Results::Tests);
    let program = hash(&[page, &rest_of(page), &root().join("frde-lang/page.mjs"), &root().join("crates/web/page/worker.js")]);
    passed.run_unless_it_passed("page", &program, || done(Command::new("node").current_dir(root().join("frde-lang")).arg("page.mjs").arg(page)))?;
    let visits = root().join("crates/web/tests/first.mjs");
    passed.run_unless_it_passed("first", &hash(&[page, &rest_of(page), &visits]), || done(nice("node").arg(&visits).arg(page)))
}

pub const IN_CHROME: [&str; 3] = ["crates/web/tests/draws.mjs", "crates/web/tests/apps.mjs", "crates/web/tests/walls.mjs"];

fn try_in_chrome(page: &Path) -> Res<()> {
    let (passed, [chrome, worker]) = (Passed::shared_by_checkouts_that_decide_the_same_about(Results::Tests), ["tests/chrome.mjs", "page/worker.js"].map(|f| root().join("crates/web").join(f)));
    for file in IN_CHROME {
        let test = root().join(file);
        let name = &file.replace('/', "-");
        let apps = &page.with_file_name("apps.wasm");
        let all = hash(&[page, &rest_of(page), apps, &test, &chrome, &worker]);
        passed.run_unless_it_passed(name, &all, || done(nice("node").arg(&test).args([page, apps])))?;
    }
    Ok(())
}

fn try_the_website(page: &Path) -> Res<()> {
    let (passed, site) = (Passed::shared_by_checkouts_that_decide_the_same_about(Results::Tests), root().join("target/site"));
    let _ = fs::remove_dir_all(&site);
    let version = site::write_all_that_browsers_get(&site, page, "")?;
    for name in ["lock", "late", "db"] {
        let test = root().join(format!("crates/web/tests/{name}.mjs"));
        passed.run_unless_it_passed(name, &hash_with(&[&test], &version), || done(nice("node").arg(&test).arg(&site)))?;
    }
    Ok(())
}

pub fn compiler() -> Res<Command> {
    let make_itself_if_its_source_changed = &mut script(&root(), "make.sh");
    done(make_itself_if_its_source_changed)?;
    let mut c = nice(root().join("frde-lang/target/frde").to_str().unwrap());
    c.env("FRDE_KEEP", "");
    Ok(c)
}

// WHY: also for a copy, the compiler would take the one of the checkout that it was made in. Then another one would be looked at than went into the program.
fn std_of(folder: &Path) -> PathBuf {
    folder.join("frde-lang/std/lib.frde")
}

fn script(root: &Path, name: &str) -> Command {
    let mut c = nice("sh");
    let nothing_from_the_last_time = "";
    c.current_dir(root.join("frde-lang")).arg(name).env("TURN", "taken").env("FRDE_KEEP", nothing_from_the_last_time).env("FRDE_STD", std_of(root));
    c
}

fn said(by: &mut Command) -> Res<String> {
    let out = by.output().map_err(|e| format!("{by:?}: {e}"))?;
    let text = |b: &[u8]| String::from_utf8_lossy(b).to_string();
    let first_words_without_every_library: Vec<_> = [by.get_program()].into_iter().chain(by.get_args()).take(4).map(|w| w.to_string_lossy()).collect();
    if out.status.success() { Ok(text(&out.stdout)) } else { Err(format!("{} failed:\n{}{}", first_words_without_every_library.join(" "), text(&out.stdout), text(&out.stderr))) }
}
fn done(by: &mut Command) -> Res<()> {
    said(by).map(drop)
}

fn files_with_tests(root: &Path) -> Vec<String> {
    let list = |folder: PathBuf| -> Vec<PathBuf> { fs::read_dir(folder).map(|all| all.map(|e| e.unwrap().path()).collect()).unwrap_or_default() };
    let ours = |f: &PathBuf| f.extension().is_some_and(|e| e == "frde");
    let mut all = vec![];
    for layer in ["crates", "frde-db"].into_iter().flat_map(|all| list(root.join(all))) {
        let inside = list(layer.join("src")).iter().any(|f| ours(f) && fs::read_to_string(f).unwrap().contains("#[test]"));
        let one_program_for_all_in_src = layer.join("src/lib.frde");
        all.extend(inside.then_some(one_program_for_all_in_src));
        all.extend(list(layer.join("tests")).into_iter().filter(ours));
    }
    all.sort();
    all.iter().map(|f| f.strip_prefix(root).unwrap().to_str().expect("a name that is text").to_string()).collect()
}

pub fn module(file: &str) -> &str {
    file.rsplit('/').next().unwrap().trim_end_matches(".frde")
}

pub fn far() -> PathBuf {
    root().join("target/debug/fos-far")
}

// WHY: these tests share almost everything, so compiling each file by itself takes many times longer.
const TOGETHER_WITH_THE_SLOWEST_FIRST: [(&str, &[&str]); 2] = [
    (SAME, &["history", "world_chaos", "screen", "drawing", "t3", "browser", "log_chaos", "tabs", "link", "extensions", "panes", "map"]),
    (NEW_KEYS, &["effects", "net"]),
];
pub const SAME: &str = "crates/sim/tests/together";
const HAS_ALL_OF_THE_DATABASE: &str = "frde-db/finance/tests/firm.frde";
pub const NEW_KEYS: &str = "crates/sim/tests/encrypting";

fn layer_as_l_sh_names_it(folder: &str) -> String {
    match folder.strip_prefix("frde-db/") {
        Some("access") => "frde_db".into(),
        Some(part) => format!("db_{part}"),
        None => folder.trim_start_matches("crates/").into(),
    }
}

type NameOrItsOnlyFile = String;
type FilesInItAsModules = Vec<String>;

fn programs_to_make_of(mut files: Vec<String>) -> Vec<(NameOrItsOnlyFile, FilesInItAsModules)> {
    let mut all = vec![];
    for (name, its) in TOGETHER_WITH_THE_SLOWEST_FIRST {
        let its = its.iter().map(|f| format!("crates/sim/tests/{f}.frde")).filter(|f| files.contains(f) && !measures_time_or_counts_steps(f)).collect::<Vec<_>>();
        files.retain(|f| !its.contains(f));
        all.extend((!its.is_empty()).then(|| (name.to_string(), its)));
    }
    all.into_iter().chain(files.into_iter().map(|f| (f, vec![]))).collect()
}

pub fn tests(copy: &Path, to: &Path, only: Option<&BTreeSet<&str>>, every: bool) -> Res<Vec<Program>> {
    compiler()?;
    done(script(&root(), "vault.sh").arg("--if-older"))?;
    fs::create_dir_all(to).map_err(|e| e.to_string())?;
    let files: Vec<String> = files_with_tests(copy).into_iter().filter(|f| only.is_none_or(|o| o.contains(&f[..]))).collect();
    let sources = copy.join("target/together");
    fs::create_dir_all(&sources).map_err(|e| e.to_string())?;
    const FEW_AS_THE_COMPILER_USES_SEVERAL_CORES: usize = 4;
    let all = each(&programs_to_make_of(files), FEW_AS_THE_COMPILER_USES_SEVERAL_CORES, None, |(file, its)| {
        let (folder, name) = file.split_once("/src/").or(file.split_once("/tests/")).unwrap();
        let test = if file.contains("/src/") { "1" } else { name.trim_end_matches(".frde") };
        let layer = &layer_as_l_sh_names_it(folder);
        let source = sources.join(format!("{test}.frde"));
        let modules: String = its.iter().map(|f| format!("#[path = \"../../{f}\"]\nmod {};\n", module(f))).collect();
        if !its.is_empty() {
            fs::write(&source, &modules).map_err(|e| e.to_string())?;
        }
        let whole = if its.is_empty() { test.as_ref() } else { source.as_os_str() };
        // WHY: the folder of this checkout would be in the program, which has to be the same in all of them.
        let words = said(script(copy, "l.sh").arg(layer).env("TEST", whole).env("V", "1"))?.replace(&format!("={}/", copy.display()), "=../");
        let path = to.join(format!("{layer}-{test}"));
        let looks_for_mistakes_in_what_nothing_uses = [SAME, HAS_ALL_OF_THE_DATABASE].contains(&&file[..]).then_some("--all");
        let marks = (!measures_time_or_counts_steps(file)).then_some("--marks");
        let from = || hash_of_all_that_decides_what_is_made(copy, if its.is_empty() { std::slice::from_ref(file) } else { its }, &format!("{words} {modules} {marks:?} {looks_for_mistakes_in_what_nothing_uses:?}"));
        make_unless_nothing_changed(&Passed::shared_by_checkouts_that_decide_the_same_about(Results::Tests), &path, every, &from, &|| {
            let made = path.with_extension("new");
            done(compiler()?
                .current_dir(copy.join("frde-lang"))
                .args(words.split_whitespace())
                .arg("-o").arg(&made).arg("--with").arg(root().join("frde-lang/target/vault.elf"))
                .args(marks).args(looks_for_mistakes_in_what_nothing_uses)
                .arg("--used").arg(to.join(format!("{layer}-{test}.used")))
                .env("FRDE_STD", std_of(copy))
                .env("CARGO_MANIFEST_DIR", copy.join(folder)))?;
            fs::rename(&made, &path).map_err(|e| e.to_string())
        })?;
        Ok(Program { file: file.clone(), its: its.clone(), folder: format!("{folder}/"), path: path.to_str().unwrap().into() })
    });
    all.into_iter().collect()
}

pub const TESTS_OF_THE_COMPILER: [&str; 9] = ["frde-lang/d.sh", "frde-lang/p.sh", "frde-lang/w.sh", "frde-lang/n.sh", "frde-lang/s.sh", "frde-lang/j.sh", "frde-lang/i.sh", "frde-lang/r.sh", "frde-lang/b.sh"];

fn let_it_make_the_next_ones_in_all_checkouts(made: &Path, tried: &str) -> Res<()> {
    let folder = PathBuf::from(std::env::var("HOME").map_err(|e| e.to_string())?).join(".cache/frde-lang");
    let new = folder.join(tried);
    let bad = |e| format!("{}: {e}", folder.display());
    fs::create_dir_all(&folder).and_then(|()| fs::copy(made, &new)).map_err(bad)?;
    let someone_made_another_one_meanwhile = hash(&[&new]) != tried;
    if someone_made_another_one_meanwhile {
        fs::remove_file(&new).map_err(bad)?;
        return Err("the compiler changed while it was tested. Try again.".into());
    }
    // WHY: renamed, because someone could be using the one before.
    fs::rename(&new, folder.join("frde")).map_err(bad)
}

// WHY: also the compiler as it was made, because another one can have made it from the same source.
fn hash_of_all_that_decides_whether_they_pass(source: &[PathBuf], made: &Path) -> String {
    hash_with(&source.iter().map(|f| f.as_path()).chain([made]).collect::<Vec<_>>(), "")
}

pub fn problems(passed: &Passed, turn: &dyn Fn() -> Turn) -> Vec<String> {
    if let Err(why) = compiler() {
        return vec![why];
    }
    let list = match said(Command::new("git").current_dir(root()).args(["ls-files", "-z", "--cached", "--others", "--exclude-standard", "frde-lang", "crates/json-derive", "crates/web-ui", "crates/web-data", "assets/fonts"])) {
        Ok(list) => list,
        Err(why) => return vec![why],
    };
    let files: Vec<PathBuf> = list.split_terminator('\0').map(|f| root().join(f)).filter(|f| f.is_file()).collect();
    let made = root().join("frde-lang/target/frde");
    let tried = hash(&[&made]);
    let all = hash_of_all_that_decides_whether_they_pass(&files, &made);
    let (mut wrong, mut new) = (vec![], false);
    for name in TESTS_OF_THE_COMPILER.map(|script| script.trim_start_matches("frde-lang/")) {
        if passed.has(name, &all) {
            continue;
        }
        let _turn_that_others_can_have_before_the_next_one = turn();
        new = true;
        passed.forget_as_it_runs_again(name, &all);
        let (refuses_everything, takes_everything_and_makes_nothing) = ("false", "true");
        if [refuses_everything, takes_everything_and_makes_nothing].iter().any(|bad| done(script(&root(), name).env("FRDE", bad)).is_ok()) {
            wrong.push(format!("{name} can't fail: a compiler that does nothing passes it."));
            continue;
        }
        match done(&mut script(&root(), name)) {
            Ok(()) if hash(&[&made]) != tried => wrong.push(format!("the compiler changed while {name} tested it. Try again.")),
            Ok(()) => passed.add(name, &all),
            Err(why) => wrong.push(why),
        }
    }
    if new && wrong.is_empty() {
        wrong.extend(let_it_make_the_next_ones_in_all_checkouts(&made, &tried).err());
    }
    wrong
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn our_scripts_have_our_turn() {
        assert!(script(&root(), "r.sh").get_envs().any(|(name, value)| name == "TURN" && value.is_some_and(|v| !v.is_empty())), "it would wait for the turn that we have while we wait for it");
    }

    #[test]
    fn each_file_is_in_one_program() {
        let all = files_with_tests(&root());
        let made = programs_to_make_of(all.clone());
        let mut again: Vec<String> = made.iter().flat_map(|(name, its)| if its.is_empty() { vec![name.clone()] } else { its.clone() }).collect();
        again.sort();
        assert_eq!(again, all);
        let its = |name: &str| made.iter().find(|m| m.0 == name).unwrap().1.len();
        assert_eq!([its(SAME), its(NEW_KEYS)], TOGETHER_WITH_THE_SLOWEST_FIRST.map(|(_, files)| files.len()), "one of these is gone, or measures something now");
        for alone in ["tools", "heap", "worst"] {
            assert!(made.iter().any(|m| m.0 == format!("crates/sim/tests/{alone}.frde") && m.1.is_empty()), "{alone}");
        }
        let only_this_is_wanted = "crates/sim/tests/net.frde".to_string();
        assert_eq!(programs_to_make_of(vec![only_this_is_wanted.clone()]), [(NEW_KEYS.to_string(), vec![only_this_is_wanted])]);
    }

    #[test]
    fn a_file_that_goes_into_a_program_is_never_left_out_and_no_other_counts() {
        let dir = std::env::temp_dir().join(format!("fos-inside-{}", std::process::id()));
        let a_layer = [("crates/a/src/lib.frde", "include_str!(\"words.txt\") mod other; mod both; mod tests { mod turns; }"), ("crates/a/src/words.txt", "it says other.frde"), ("crates/a/tests/one.frde", "include_str!(\"../../../docs/deep.md\") mod helps;")];
        let modules_called_like_a_test = [("crates/a/src/other.frde", ""), ("crates/a/tests/other.frde", "#[path = \"../src/leads.frde\"] mod leads;"), ("crates/a/src/tests/turns.frde", ""), ("crates/a/src/tests/other.frde", ""), ("crates/a/src/deep/tests/turns.frde", "")];
        let modules_of_what_a_path_leads_to = [("crates/a/tests/help/mod.frde", "mod more;"), ("crates/a/tests/more.frde", ""),
            ("crates/a/src/leads.frde", "mod both;"), ("crates/a/src/both.frde", ""), ("crates/a/tests/both.frde", ""),
            ("crates/a/tests/helps.frde", "#[path = \"far.frde\"] mod x;"), ("crates/a/tests/far.frde", ""), ("crates/a/tests/files/x.frde", "")];
        let others = [("docs/deep.md", ""), ("docs/not.md", ""), ("README.md", ""), ("xtask/src/a.rs", ""), ("Cargo.lock", "")];
        let all = [&a_layer[..], &modules_called_like_a_test, &modules_of_what_a_path_leads_to, &others].concat();
        for (f, text) in &all {
            fs::create_dir_all(dir.join(f).parent().unwrap()).unwrap();
            fs::write(dir.join(f), text).unwrap();
        }
        let files = files_that_nothing_made(&dir).unwrap();
        assert_eq!(files.iter().collect::<BTreeSet<_>>(), all.iter().map(|f| f.0.to_string()).collect::<Vec<_>>().iter().collect());
        let of = |its: &[&str]| -> Vec<String> {
            let its: Vec<_> = its.iter().map(|f| f.to_string()).collect();
            files_that_can_be_in_a_program_with(&dir, &files, &its).0.iter().map(|f| f.strip_prefix(&dir).unwrap().to_str().unwrap().to_string()).collect()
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
    }

    #[test]
    fn in_ours_a_file_is_in_the_program_that_includes_it_and_in_no_other() {
        let files = files_that_nothing_made(&root()).unwrap();
        let has = |test: &str, file: &str| files_that_can_be_in_a_program_with(&root(), &files, &[format!("crates/sim/tests/{test}.frde")]).0.contains(&root().join(file));
        assert_eq!([has("screen", "docs/reference.md"), has("tools", "docs/reference.md")], [true, false]);
        assert_eq!([has("panes", "crates/sim/tests/panes.frde"), has("tools", "crates/sim/tests/panes.frde")], [true, false], "`ui` has a module with this name");
    }

    #[test]
    fn a_copy_is_compiled_with_what_is_in_it_and_not_in_the_checkout() {
        let dir = std::env::temp_dir().join(format!("fos-copy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for f in files_that_nothing_made(&root()).unwrap().iter().filter(|f| ["frde-lang/", "crates/", "Cargo."].iter().any(|p| f.starts_with(p))) {
            fs::create_dir_all(dir.join(f).parent().unwrap()).unwrap();
            fs::copy(root().join(f), dir.join(f)).unwrap();
        }
        let (test, std) = ("crates/json/tests/form.frde", std_of(&dir));
        fs::write(dir.join(test), "#[test] fn its_own() { assert!(std::only_in_the_copy()); }").unwrap();
        let ours = fs::read_to_string(&std).unwrap();
        let passes_when_its_std = |says: bool| {
            fs::write(&std, format!("{ours}\npub fn only_in_the_copy() -> bool {{ {says} }}\n")).unwrap();
            let made = tests(&dir, &dir.join("target/made"), Some(&[test].into()), false).unwrap();
            Command::new(&made[0].path).output().unwrap().status.success()
        };
        assert_eq!([passes_when_its_std(true), passes_when_its_std(false), passes_when_its_std(true)], [true, false, true]);
        let from = || hash_of_all_that_decides_what_is_made(&dir, &[], "").unwrap();
        let before = from();
        fs::write(dir.join("frde-lang/std/only_here.frde"), "").unwrap();
        assert_ne!(from(), before, "a file that only the copy has doesn't count");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_what_would_be_the_same_is_not_made_again() {
        let dir = std::env::temp_dir().join(format!("fos-once-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (to, source) = (dir.join("made"), dir.join("source"));
        let passed = Passed::at(dir.join("passed"));
        let from = || Ok(fs::read_to_string(&source).unwrap());
        let was_made_and_is_fine = |anyway: bool, make: &dyn Fn()| {
            let ran = std::cell::Cell::new(false);
            let r = make_unless_nothing_changed(&passed, &to, anyway, &from, &|| { ran.set(true); make(); Ok(()) });
            (ran.get(), r.is_ok())
        };
        let copy = || { fs::copy(&source, &to).unwrap(); };
        fs::write(&source, "1").unwrap();
        assert_eq!([was_made_and_is_fine(false, &copy), was_made_and_is_fine(false, &copy), was_made_and_is_fine(true, &copy), was_made_and_is_fine(false, &copy)], [(true, true), (false, true), (true, true), (false, true)]);
        let put_another_one_there = || fs::write(&to, "x").unwrap();
        put_another_one_there();
        assert_eq!([was_made_and_is_fine(false, &copy), was_made_and_is_fine(false, &copy)], [(true, true), (false, true)]);
        fs::remove_file(&to).unwrap();
        assert!(was_made_and_is_fine(false, &copy).0);
        fs::write(&source, "2").unwrap();
        assert!(was_made_and_is_fine(false, &|| { copy(); fs::write(&source, "3").unwrap() }).0);
        fs::write(&source, "2").unwrap();
        assert!(was_made_and_is_fine(false, &copy).0, "it changed while it was made, so nobody knows from which it is");
        let something_goes_into_it_that_from_does_not_know = || fs::write(&to, "other").unwrap();
        assert_eq!([was_made_and_is_fine(false, &copy), was_made_and_is_fine(true, &something_goes_into_it_that_from_does_not_know)], [(false, true), (true, false)]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn each_thing_that_decides_is_enough_to_make_it_again() {
        let dir = std::env::temp_dir().join(format!("fos-from-{}", std::process::id()));
        let library = dir.join("library/src/lib.rs");
        for f in [&library, &dir.join("Cargo.lock"), &dir.join("library/src/deep/x.rs")] {
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(f, "1").unwrap();
        }
        let words = format!("a={}:feature", library.display());
        let of = |words: &str| hash_of_all_that_decides_what_is_made(&dir, &[], words).unwrap();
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
            hash_of_all_that_decides_whether_they_pass(std::slice::from_ref(&source), &made)
        };
        let (right, wrong) = (of("right"), of("wrong"));
        assert_ne!(right, wrong);
        assert_eq!(right, of("right"));
        fs::remove_dir_all(&folder).unwrap();
    }
}
