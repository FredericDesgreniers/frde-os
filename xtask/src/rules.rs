//! Takes important rules out of the code, and demands that a test notices each.
//!
//! Building the code again for every rule would take many minutes. So a copy is
//! built once, in which every rule in `rules.toml` can be switched off, and then
//! only the test that guards a rule has to run without it.
use crate::{
    check::{from_toml, repeats, usual},
    lang,
    marks::{Folder, Marked, Test},
    passed::{built, each, hash, hash_with, to_build, turn, Passed, Turn},
};
use fos_json::FromJson;
use fos_sim::rounds::TENTH;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

/// A test that takes longer is too slow to guard a rule, or hangs without it. Just less than the five minutes after which a
/// test ends itself, because that would look as if it had noticed something.
const TEST_SECS: u64 = 290;

#[derive(Clone, PartialEq, FromJson)]
#[json(deny_unknown_fields)]
struct Rule {
    /// What always holds, in plain words.
    rule: String,
    file: String,
    /// The part of the file that sees to it. It must be there exactly once.
    code: String,
    /// What to run in its place.
    without: String,
    /// The file of a test program, and the name of the test that must fail then.
    test: String,
}

impl Rule {
    /// The number of its switch. It's made of all that the entry says, so that it stays the same when others come and go.
    fn number(&self) -> usize {
        let all = [&self.rule, &self.file, &self.code, &self.without, &self.test].map(|t| format!("{} {t}", t.len())).concat();
        usize::from_str_radix(&hash_with(&[], &all)[..15], 16).expect("a hash")
    }
}

#[derive(FromJson)]
#[json(deny_unknown_fields)]
struct Rules {
    rule: Vec<Rule>,
}

fn parse(text: &str) -> Result<Vec<Rule>, String> {
    let all = from_toml::<Rules>(text).map_err(|e| format!("rules.toml: {e}"))?.rule;
    let names: BTreeSet<_> = all.iter().map(|r| &r.rule).collect();
    if names.len() != all.len() {
        return Err("rules.toml has two rules with the same words.".into());
    }
    Ok(all)
}

/// The rules that a change to `rules.toml` no longer has. New ones are welcome.
pub fn gone(old: &str, new: &str) -> Vec<String> {
    let names = |text| -> BTreeSet<String> { parse(text).unwrap_or_default().into_iter().map(|r| r.rule).collect() };
    names(old).difference(&names(new)).cloned().collect()
}

/// The rules that are new or have another entry than before. Whether such an entry
/// is honest takes judgement, so the reviewer hears of them.
pub fn changed(old: &str, new: &str) -> Vec<String> {
    let old = parse(old).unwrap_or_default();
    parse(new).unwrap_or_default().into_iter().filter(|r| !old.contains(r)).map(|r| r.rule).collect()
}

/// A file in which every rule has a switch, with its number.
fn switched(text: &str, rules: &[(usize, &Rule)]) -> Result<String, String> {
    let mut places = vec![];
    for (n, r) in rules {
        let found: Vec<_> = text.match_indices(&r.code).map(|(at, _)| at).collect();
        let [at] = found[..] else {
            return Err(format!(
                "\"{}\": its code is {} times in {}, instead of once. If it changed, change it in rules.toml too. Don't remove the rule.",
                r.rule, found.len(), r.file
            ));
        };
        places.push((at, *n, *r));
    }
    places.sort_by_key(|p| p.0);
    let mut out = String::new();
    let mut done = 0;
    for (at, n, r) in places {
        if at < done {
            return Err(format!("\"{}\" shares some of its code with another rule. Choose less code for one of them.", r.rule));
        }
        out += &text[done..at];
        out += &format!("{{ if crate::rule_is_off({n}) {{ {} }} else {{ {} }} }}", r.without, r.code);
        done = at + r.code.len();
    }
    Ok(out + &text[done..])
}

/// Goes at the end of each crate that has rules. The number comes from outside,
/// because one program is used for all rules.
const SWITCH: &str = "
extern crate std as rule_std;
#[allow(dead_code)]
pub(crate) fn rule_is_off(n: usize) -> bool {
    static OFF: rule_std::sync::OnceLock<Option<usize>> = rule_std::sync::OnceLock::new();
    *OFF.get_or_init(|| rule_std::env::var(\"RULE_OFF\").ok()?.parse().ok()) == Some(n)
}
";

/// The files of the copy, and what is in them.
fn copy(root: &Path, rules: &[Rule]) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let list = Command::new("git").current_dir(root).args(["ls-files", "-z", "--cached", "--others", "--exclude-standard"]).output().map_err(|e| e.to_string())?;
    let mut files = BTreeMap::new();
    for f in String::from_utf8_lossy(&list.stdout).split_terminator('\0') {
        // One that was deleted can still be on the list.
        if let Ok(bytes) = fs::read(root.join(f)) {
            files.insert(f.to_string(), bytes);
        }
    }
    let changed: BTreeSet<&String> = rules.iter().map(|r| &r.file).collect();
    let mut crates = BTreeSet::new();
    for file in changed {
        let its: Vec<_> = rules.iter().filter(|r| r.file == *file).map(|r| (r.number(), r)).collect();
        let text = files.get(file).and_then(|b| String::from_utf8(b.clone()).ok()).ok_or(format!("rules.toml names {file}, which isn't there."))?;
        files.insert(file.clone(), switched(&text, &its)?.into());
        crates.insert(file.split_once("/src/").ok_or(format!("{file} isn't in a crate."))?.0);
    }
    for c in crates {
        files.get_mut(&format!("{c}/src/lib.frde")).ok_or(format!("{c} isn't a library, so its rules can't be taken out."))?.extend(SWITCH.bytes());
    }
    Ok(files)
}

/// Make a folder hold exactly these files. What stays the same isn't written, so
/// that it isn't built again.
fn sync(to: &Path, files: &BTreeMap<String, Vec<u8>>) -> std::io::Result<()> {
    fn clean(dir: &Path, to: &Path, files: &BTreeMap<String, Vec<u8>>) -> std::io::Result<()> {
        for e in fs::read_dir(dir)? {
            let path = e?.path();
            if path.is_dir() {
                clean(&path, to, files)?;
            } else if !path.strip_prefix(to).is_ok_and(|p| files.contains_key(&*p.to_string_lossy())) {
                fs::remove_file(path)?;
            }
        }
        Ok(())
    }
    fs::create_dir_all(to)?;
    clean(to, to, files)?;
    for (name, bytes) in files {
        let path = to.join(name);
        if fs::read(&path).ok().as_ref() != Some(bytes) {
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(path, bytes)?;
        }
    }
    Ok(())
}

/// Builds the test programs that the rules name from a copy: the file of each, and the program.
type Build<'a> = dyn Fn(&Path, &Path, &BTreeSet<&str>) -> Result<BTreeMap<String, String>, String> + 'a;

fn build(copy: &Path, target: &Path, wanted: &BTreeSet<&str>, landing: bool) -> Result<BTreeMap<String, String>, String> {
    let all = lang::tests(copy, target, Some(wanted), landing).map_err(|e| format!("The code doesn't build with its rules switchable:\n{e}"))?;
    Ok(all.into_iter().flat_map(|p| if p.its.is_empty() { vec![(p.file, p.path)] } else { p.its.into_iter().map(|f| (f, p.path.clone())).collect() }).collect())
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Ran {
    Passed,
    Failed,
    TooSlow,
    /// There is no such test, or it's skipped.
    Missing,
}

/// With all of its rounds: whether a tenth notices that a rule is gone could be luck.
/// Also what it said if it failed with every rule in place, because nobody expected that.
fn test(program: &str, folder: &Path, file: &str, name: &str, off: Option<usize>, secs: u64, marks: Option<&Path>) -> (Ran, String) {
    let mut c = Command::new(program);
    // Where its file is one of several in a program, that is in front of its name. No program has both.
    c.current_dir(folder).args(["--exact", name, &format!("{}::{name}", lang::module(file))]).env("FAR", lang::far()).env_remove("RULE_OFF").env_remove(TENTH).stdout(Stdio::piped()).stderr(if off.is_none() { Stdio::piped() } else { Stdio::null() });
    c.args(marks.map(|m| format!("--marks={}", m.display())));
    if let Some(n) = off {
        c.env("RULE_OFF", n.to_string());
    }
    let mut child = c.spawn().expect("start a test program");
    // Someone has to read this, or a test that says a lot would wait forever.
    fn read(mut from: impl std::io::Read + Send + 'static) -> thread::JoinHandle<String> {
        thread::spawn(move || {
            let mut all = vec![];
            let _ = from.read_to_end(&mut all);
            String::from_utf8_lossy(&all).to_string()
        })
    }
    let (said, errors) = (read(child.stdout.take().unwrap()), child.stderr.take().map(read));
    let end = Instant::now() + Duration::from_secs(secs);
    let status = loop {
        if let Some(s) = child.try_wait().unwrap() {
            break s;
        }
        if Instant::now() > end {
            let _ = child.kill();
            let _ = child.wait();
            return (Ran::TooSlow, String::new());
        }
        thread::sleep(Duration::from_millis(20));
    };
    let said = said.join().unwrap();
    if !status.success() {
        return (Ran::Failed, errors.map_or(String::new(), |e| format!("{said}{}{status}", e.join().unwrap())));
    }
    (if said.contains("test result: ok. 1 passed") { Ran::Passed } else { Ran::Missing }, String::new())
}

/// Every rule that no test guards, with what to do about it.
/// What was fine with the same rules and the same program isn't tried again, if that
/// program `repeats` what it did. Of another program, only those rules are tried whose test enters something that changed
/// since, with the rule or without it, unless `every` one is. `turn` waits until we may use the whole computer.
#[expect(clippy::too_many_arguments, reason = "its test needs to change each of them")]
fn unguarded(root: &Path, own: &Path, build: &Build, passed: &Passed, text: &str, secs: u64, repeats: &dyn Fn(&str, &Path) -> bool, every: bool, turn: &dyn Fn() -> Option<Turn>) -> Result<Vec<String>, String> {
    let mut rules: Vec<(usize, Rule)> = parse(text)?.into_iter().map(|r| (r.number(), r)).collect();
    let to = own.join("code");
    let all: Vec<Rule> = rules.iter().map(|(_, r)| r.clone()).collect();
    sync(&to, &copy(root, &all)?).map_err(|e| format!("copying the code: {e}"))?;
    let wanted = all.iter().map(|r| r.test.split(' ').next().unwrap_or("")).collect();
    let programs = build(&to, &own.join("build"), &wanted)?;
    let entry = |file: &str| file.replace('/', "-");
    let program = |r: &Rule| r.test.split(' ').next().unwrap_or("").to_string();
    let whole = |file: &str| hash(&[programs[file].as_ref()]);
    /// A test program as it was built: all of it, what it does with these rules, and whether it `repeats` that.
    struct Built {
        whole: String,
        does: String,
        repeats: bool,
    }
    let built: BTreeMap<String, Built> = programs.iter().map(|(f, p)| {
        let (whole, code) = built(p.as_ref());
        (f.clone(), Built { whole, does: hash_with(&[], &(code + text)), repeats: repeats(f, p.as_ref()) })
    }).collect();
    // What each function of these does, where the program says so and always does the same.
    let paths: BTreeSet<&String> = built.iter().filter(|(_, b)| b.repeats).map(|(f, _)| &programs[f]).collect();
    let marked: BTreeMap<&String, Marked> = paths.into_iter().filter_map(|p| Some((p, Marked::read(&fs::read(p).ok()?)?))).collect();
    let marked = |r: &Rule| marked.get(programs.get(&program(r))?);
    let its = |r: &Rule| Test::of(passed, "rule", &r.number().to_string());
    let known = |r: &Rule| marked(r).map_or(vec![], |now| its(r).passed(now, None));
    let whole_program = |r: &Rule| built.get(&program(r)).is_some_and(|b| b.repeats && passed.has(&entry(&program(r)), &b.does));
    let left = |r: &Rule| !whole_program(r) && (every || !usual() || known(r).is_empty());
    if !rules.iter().any(|(_, r)| left(r)) {
        return Ok(vec![]);
    }
    let _turn = turn();
    // Only now, because something can fail for someone else while we wait.
    let skipped: BTreeSet<String> = rules.iter().filter(|(_, r)| !left(r)).map(|(_, r)| program(r)).collect();
    rules.retain(|(_, r)| left(r));
    // If we're stopped now, that they were fine says nothing any more.
    let would_skip: BTreeSet<usize> = rules.iter().filter(|(_, r)| { let all = known(r); its(r).forget(&all); !all.is_empty() }).map(|(n, _)| *n).collect();
    let marks = Folder::new(&format!("rules-{}", hash_with(&[], &own.to_string_lossy())));
    let folder_of = |which: &str, off: Option<usize>| marks.0.join(hash_with(&[], &format!("{which} {off:?}")));
    rules.iter().filter_map(|(_, r)| Some((program(r), built.get(&program(r))?))).for_each(|(f, b)| passed.remove(&entry(&f), &b.does));
    // Each test also runs with all rules in place: if it fails then, it says nothing.
    let mut runs: Vec<(&str, Option<usize>)> = rules.iter().map(|(_, r)| (r.test.as_str(), None)).collect::<BTreeSet<_>>().into_iter().collect();
    runs.extend(rules.iter().map(|(n, r)| (r.test.as_str(), Some(*n))));
    // Without giving way, or what someone else finds meanwhile is lost when we say that all is fine.
    let work = |(which, off): &(&str, Option<usize>)| {
        let (file, name) = which.split_once(' ').unwrap_or((which, ""));
        let folder = to.join(file.split_once("/tests/").map_or("", |f| f.0));
        let marks = rules.iter().any(|(_, r)| r.test == *which && marked(r).is_some()).then(|| folder_of(which, *off));
        marks.iter().for_each(|m| fs::create_dir(m).unwrap());
        programs.get(file).map_or((Ran::Missing, String::new()), |p| test(p, &folder, file, name, *off, secs, marks.as_deref()))
    };
    // Some tests use several threads themselves.
    let many = thread::available_parallelism().map_or(2, |n| n.get() / 2).max(1);
    let mut ran: BTreeMap<_, _> = runs.iter().copied().zip(each(&runs, many, None, work)).collect();
    // Someone can have built another one while we waited or ran, so it's not known which one was fine.
    let same: BTreeSet<String> = built.iter().filter(|(f, b)| whole(f) == b.whole).map(|(f, _)| f.clone()).collect();
    let mut wrong = vec![];
    let mut fine: BTreeSet<String> = rules.iter().map(|(_, r)| program(r)).collect();
    for (n, r) in &rules {
        let (rule, test) = (&r.rule, &r.test);
        let both = [None, Some(*n)].map(|off| ran[&(test.as_str(), off)].0);
        let problem = match (both[0], both[1]) {
            (Ran::Passed, Ran::Failed) => None,
            (Ran::Missing, _) => Some(format!("\"{rule}\" is guarded by \"{test}\", but no such test runs. If it moved, change it in rules.toml.")),
            (Ran::Failed, _) => {
                // Once is enough if it guards several.
                let said = ran.get_mut(&(test.as_str(), None)).map(|r| std::mem::take(&mut r.1)).filter(|s| !s.is_empty());
                Some(format!("\"{test}\" fails in the copy of the code, with every rule in place. So it can't guard \"{rule}\".{}", said.map_or(String::new(), |s| format!(" It said:\n{s}"))))
            }
            (_, Ran::TooSlow) | (Ran::TooSlow, _) => {
                Some(format!("\"{test}\" takes more than {secs} seconds, with or without the rule \"{rule}\". Choose a quicker test."))
            }
            _ => Some(format!(
                "Nothing guards \"{rule}\": without it, \"{test}\" still passes. Either that test got weaker, or it never tested this. \
                 Make it fail without the rule. Don't remove the rule."
            )),
        };
        if problem.is_some() {
            fine.remove(&program(r));
            if would_skip.contains(n) && !both.contains(&Ran::TooSlow) {
                wrong.push(format!("THE MARKS ARE WRONG about the rule \"{rule}\": `./os check` would have skipped it, because all that its test enters is as it was when it was fine. Solve that before anything else."));
            }
        } else if let Some(now) = marked(r).filter(|_| same.contains(&program(r))) {
            // What it enters with the rule, and what without. Both decided this, and a test that failed keeps its marks too.
            let (file, name) = test.split_once(' ').unwrap_or((test, ""));
            let all = |off: Option<usize>, end: &str| {
                let of = |f: &str| fs::read(folder_of(test, off).join(f)).ok();
                let test = of(&format!("{name}{end}")).or(of(&format!("{}::{name}{end}", lang::module(file))))?;
                Some(test.iter().zip(of("the runner")?).map(|(a, b)| a | b).collect::<Vec<u8>>())
            };
            if let (Some(with), Some(without)) = (all(None, ".ok"), all(Some(*n), "")) {
                its(r).add(now, &"0".repeat(40), None, [&with, &without]);
            }
        }
        wrong.extend(problem);
    }
    // A landing skips a program only if all of its rules were tried with it.
    fine.retain(|f| !skipped.contains(f));
    for (file, before) in fine.iter().filter_map(|f| Some((f, built.get(f)?))) {
        if !same.contains(file) {
            wrong.push(format!("{file} was built again during the checks. Try again."));
        } else if before.repeats {
            passed.add(&entry(file), &before.does);
        }
    }
    Ok(wrong)
}

pub fn problems(root: &Path, landing: bool) -> Vec<String> {
    let text = fs::read_to_string(root.join("rules.toml")).unwrap_or_default();
    let build = |copy: &Path, target: &Path, wanted: &BTreeSet<&str>| {
        let _turn = to_build(landing);
        build(copy, target, wanted, landing)
    };
    unguarded(root, &root.join("target/rules"), &build, &Passed::shared(), &text, TEST_SECS, &|file, program| usual() && repeats(file, program), landing, &|| Some(turn("tests", landing))).unwrap_or_else(|e| vec![e])
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULE: &str = "[[rule]]\nrule = \"NAME\"\nfile = \"a/src/lib.frde\"\ncode = \"CODE\"\nwithout = \"OFF\"\ntest = \"a/tests/t.frde TEST\"\n";
    fn rule(name: &str, code: &str, off: &str, test: &str) -> String {
        RULE.replace("NAME", name).replace("CODE", code).replace("OFF", off).replace("TEST", test)
    }

    #[test]
    fn a_switch_needs_one_place() {
        let all = parse(&[rule("one", "x > 1", "true", "t"), rule("two", "> 1 && y", "", "t"), rule("three", "y", "false", "t")].concat()).unwrap();
        let on = |text: &str, which: &[usize]| switched(text, &which.iter().map(|n| (*n, &all[*n])).collect::<Vec<_>>());
        let both = "if { if crate::rule_is_off(0) { true } else { x > 1 } } && { if crate::rule_is_off(2) { false } else { y } } {}";
        assert_eq!(on("if x > 1 && y {}", &[2, 0]).unwrap(), both);
        assert!(on("if x > 2 {}", &[0]).unwrap_err().contains("is 0 times"));
        assert!(on("x > 1 || x > 1", &[0]).unwrap_err().contains("is 2 times"));
        assert!(on("x > 1 && y", &[0, 1]).unwrap_err().contains("shares"));
    }

    #[test]
    fn only_less_is_a_loss() {
        let (one, two) = (rule("one", "a", "b", "t"), rule("two", "a", "b", "t"));
        assert_eq!(gone(&one, &format!("{one}{two}")), [""; 0]);
        assert_eq!(gone(&format!("{one}{two}"), &two), ["one"]);
        assert_eq!(gone(&one, "not a list"), ["one"]);
        assert!(parse(&format!("{one}{one}")).is_err());
        assert_eq!(changed(&one, &format!("{one}{two}")), ["two"]);
        assert_eq!(changed(&format!("{one}{two}"), &two), [""; 0]);
        for other in [rule("one", "c", "b", "t"), rule("one", "a", "c", "t"), rule("one", "a", "b", "other")] {
            assert_eq!((gone(&one, &other).len(), changed(&one, &other)), (0, vec!["one".to_string()]));
        }
    }

    /// On a small system of its own, with every way in which a rule can be without a guard.
    #[test]
    fn finds_what_nothing_guards() {
        let dir = std::env::temp_dir().join(format!("fos-rules-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let write = |f: &str, text: &str| {
            fs::create_dir_all(dir.join(f).parent().unwrap()).unwrap();
            fs::write(dir.join(f), text).unwrap();
        };
        write(".gitignore", "/target\n/passed\n");
        write("a/src/lib.frde", "#![no_std]\n#![forbid(unsafe_code)]\npub fn small(x: u32) -> bool { x < 10 }\npub fn even(x: u32) -> bool { x % 2 == 0 }\n");
        write("a/tests/t.frde", "
            #[test] fn small() { assert!(a::small(3) && !a::small(30)); }
            #[test] fn weak() { assert!(a::small(3) && a::even(2)); }
            #[test] fn broken() { assert!(a::small(30)); }
            #[test] fn slow() { while a::even(2) { std::thread::sleep(std::time::Duration::from_millis(9)) } }
            #[test] #[ignore] fn skipped() { assert!(!a::small(30)); }");
        assert!(Command::new("git").current_dir(&dir).args(["init", "-q"]).status().unwrap().success());
        // `lang::tests` knows the layers, and this is only one.
        let compile = |from: &Path, to: &Path| {
            let out = lang::compiler().unwrap().current_dir(from).args(["a=a/src/lib.frde", "t=a/tests/t.frde:test:a", "-o"]).arg(to).output().unwrap();
            if out.status.success() { Ok(()) } else { Err(format!("it doesn't build: {}", String::from_utf8_lossy(&out.stderr))) }
        };
        let build = |copy: &Path, target: &Path, _: &BTreeSet<&str>| {
            fs::create_dir_all(target).unwrap();
            let program = target.join("t-program");
            compile(copy, &program)?;
            Ok([("a/tests/t.frde".to_string(), program.to_str().unwrap().to_string())].into())
        };
        let look = |rules: &str, secs: u64| unguarded(&dir, &dir.join("target/rules"), &build, &Passed::at(dir.join("passed")), rules, secs, &|_, _| true, false, &|| None);
        for (test, what) in [("small", None), ("weak", Some("Nothing guards")), ("broken", Some("with every rule in place")),
            ("slow", Some("more than 3 seconds")), ("skipped", Some("no such test runs")), ("other", Some("no such test runs"))] {
            // The second rule is on during the first, or `small` would fail for another reason.
            let list = [rule("even", "x % 2 == 0", "false", "weak"), rule("small", "x < 10", "true", test)].concat();
            // Only one of them ever takes that long, unless the computer has much else to do.
            let found = look(&list, if test == "slow" { 3 } else { TEST_SECS }).unwrap();
            assert_eq!(found.len(), what.is_some() as usize, "{test}: {found:?}");
            assert!(what.is_none_or(|w| found[0].contains(w) && found[0].contains("\"small\"")), "{test}: {found:?}");
        }
        // What a test said is there once, also if it guards several.
        let found = look(&[rule("even", "x % 2 == 0", "false", "broken"), rule("small", "x < 10", "true", "broken")].concat(), TEST_SECS).unwrap();
        assert_eq!(found.iter().map(|f| ["broken failed", "t.frde:4", "exit status: 1"].map(|w| f.contains(w))).collect::<Vec<_>>(), [[true; 3], [false; 3]], "{found:?}");
        // What was fine is remembered, but only with the same rules and the same tests.
        let good = rule("small", "x < 10", "true", "small");
        let tried = |rules: &str| {
            let turns = std::cell::Cell::new(0);
            let found = unguarded(&dir, &dir.join("target/rules"), &build, &Passed::at(dir.join("passed")), rules, TEST_SECS, &|_, _| true, false, &|| { turns.set(turns.get() + 1); None }).unwrap();
            (found.len(), turns.get())
        };
        assert_eq!([tried(&good), tried(&good)], [(0, 1), (0, 0)]);
        // Also after it was something else for a while.
        assert_eq!([tried(&good.replace("true", "x < 9")), tried(&good)], [(1, 1), (0, 0)]);
        let tests = fs::read_to_string(dir.join("a/tests/t.frde")).unwrap();
        write("a/tests/t.frde", &tests.replace("&& !a::small(30)", ""));
        assert_eq!([tried(&good), tried(&good)], [(1, 1), (1, 1)]);
        write("a/tests/t.frde", &tests);
        assert_eq!(tried(&good), (0, 0));
        // One that is never remembered can't be exchanged either.
        let exchange = || {
            let all = "find \"$0\" -name 't-*' -type f -perm -u+x -exec sh -c 'printf x >> \"$0\"' {} \\;";
            assert!(Command::new("sh").args(["-c", all]).arg(dir.join("target/rules/build")).status().unwrap().success());
            None
        };
        let found = unguarded(&dir, &dir.join("target/rules"), &build, &Passed::at(dir.join("passed")), &good, TEST_SECS, &|_, _| false, false, &exchange).unwrap();
        assert!(found.len() == 1 && found[0].contains("built again"), "{found:?}");
        // The real code still builds and runs without any of this.
        let real = dir.join("real");
        compile(&dir, &real).unwrap();
        assert!(!fs::read(&real).unwrap().windows(8).any(|w| w == b"RULE_OFF"));
        assert!(Command::new(&real).env("RULE_OFF", "0").args(["--exact", "weak"]).status().unwrap().success());
        assert!(look(&rule("small", "x < 10", "nonsense", "small"), TEST_SECS).unwrap_err().contains("doesn't build"));
        // A test that was deleted isn't found in the copy either.
        fs::remove_file(dir.join("a/tests/t.frde")).unwrap();
        assert!(look(&rule("small", "x < 10", "true", "small"), TEST_SECS).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// In a program of several files, the file is in front of the name.
    #[test]
    fn a_test_is_found_among_other_files() {
        let program = std::env::temp_dir().join(format!("fos-found-{}", std::process::id()));
        for (has, found) in [("x", Ran::Passed), ("t::x", Ran::Passed), ("u::x", Ran::Missing)] {
            // Another process writes it, because a file that we have open can't be started.
            let text = format!("printf '#!/bin/sh\nfor a; do [ \"$a\" = {has} ] && echo \"test result: ok. 1 passed\"; done; true\n' > {0} && chmod +x {0}", program.display());
            assert!(Command::new("sh").args(["-c", &text]).status().unwrap().success());
            assert_eq!(test(program.to_str().unwrap(), &std::env::temp_dir(), "a/tests/t.frde", "x", None, TEST_SECS, None).0, found, "{has}");
        }
        fs::remove_file(&program).unwrap();
    }

    /// Of a program that changed, a check only tries the rules that the change can reach. A landing tries all.
    #[test]
    fn only_what_a_change_reaches_is_tried_again() {
        if !usual() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("fos-reach-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let write = |f: &str, text: &str| {
            fs::create_dir_all(dir.join(f).parent().unwrap()).unwrap();
            fs::write(dir.join(f), text).unwrap();
        };
        const LIB: &str = "#[inline(never)] pub fn small(x: u32) -> bool { x < 10 }\n#[inline(never)] pub fn even(x: u32) -> bool { x % 2 == 0 }\n#[inline(never)] pub fn after() -> u32 { 1 }\n";
        let tests = format!("#[test] fn small() {{ assert!(a::small(3)); let ok = !a::small(30); if !ok {{ assert!(a::after() > 9); }} }}\n#[test] fn even() {{ assert!(a::even(2) && !a::even(3) && !std::path::Path::new({:?}).exists()); }}", dir.join("file"));
        write(".gitignore", "/target\n/passed\n");
        write("a/src/lib.frde", LIB);
        write("a/tests/t.frde", &tests);
        assert!(Command::new("git").current_dir(&dir).args(["init", "-q"]).status().unwrap().success());
        let build = |copy: &Path, target: &Path, _: &BTreeSet<&str>| {
            fs::create_dir_all(target).unwrap();
            let program = target.join("t-program");
            let out = lang::compiler().unwrap().current_dir(copy).args(["a=a/src/lib.frde", "t=a/tests/t.frde:test:a", "--marks", "-o"]).arg(&program).output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            Ok([("a/tests/t.frde".to_string(), program.to_str().unwrap().to_string())].into())
        };
        let (small, even) = (rule("small", "x < 10", "true", "small"), rule("even", "x % 2 == 0", "true", "even"));
        let both = [small.clone(), even.clone()].concat();
        let passed = Passed::at(dir.join("passed"));
        let look = |rules: &str, every: bool| unguarded(&dir, &dir.join("target/rules"), &build, &passed, rules, TEST_SECS, &|_, _| true, every, &|| None).unwrap();
        // When each was written down last says which ones ran.
        let ran = |rules: &str, every: bool| {
            let when = || parse(&both).unwrap().iter().map(|r| fs::read_dir(&Test::of(&passed, "rule", &r.number().to_string()).0).into_iter().flatten().flatten().map(|f| f.metadata().unwrap().modified().unwrap()).max()).collect::<Vec<_>>();
            let before = when();
            thread::sleep(Duration::from_millis(20));
            assert_eq!(look(rules, every), [""; 0]);
            when().iter().zip(before).map(|(a, b)| *a != b).collect::<Vec<_>>()
        };
        assert_eq!(ran(&both, false), [true, true]);
        // Something that both enter, one, or only the one that fails without its rule.
        write("a/src/lib.frde", &LIB.replace("x % 2 == 0", "x < 99 && x % 2 == 0").replace("fn even", "fn new() {}\npub fn even"));
        assert_eq!([ran(&both, false), ran(&both, false)], [[false, true], [false, false]]);
        write("a/src/lib.frde", &LIB.replace("{ 1 }", "{ 2 }"));
        assert_eq!(ran(&both, false), [true, false]);
        // Its own words, and others that come and go.
        write("a/src/lib.frde", &LIB.replace("{ 1 }", "{ 3 }"));
        let other = both.replace("without = \"true\"", "without = \"x < 99\"");
        assert_eq!(look(&other, false), [""; 0]);
        assert_eq!(ran(&[even.clone(), small.clone()].concat(), false), [true, false]);
        // A check that skipped one can't say to a landing that all of the program was fine.
        write("a/src/lib.frde", &LIB.replace("{ 1 }", "{ 4 }"));
        assert_eq!([ran(&both, false), ran(&both, true), ran(&both, true)], [[true, false], [true, true], [false, false]]);
        // Something that the marks don't see. A check is wrong then, and a landing says so.
        write("a/src/lib.frde", &LIB.replace("{ 1 }", "{ 5 }"));
        write("file", "");
        assert_eq!(look(&both, false), [""; 0]);
        let found = look(&both, true);
        assert!(found.len() == 2 && found.iter().any(|f| f.contains("MARKS ARE WRONG about the rule \"even\"")), "{found:?}");
        assert_eq!(look(&both, false).len(), 1, "it isn't believed any more");
        fs::remove_dir_all(&dir).unwrap();
    }
}
