use crate::{
    check::{from_toml, repeats, usual},
    lang,
    marks::{FolderUntilDropped, Marked, Test},
    passed::{built, each, hash, hash_with, turn, turn_to_build_unless_all_is_fine, HowMuch, Passed, Results, Turn},
    steps,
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

// WHY: a test ends itself after 300, which would look as if it had noticed something.
const LONGEST_FOR_A_GUARD_SECS: u64 = 290;

#[derive(Clone, PartialEq, FromJson)]
#[json(deny_unknown_fields)]
struct Rule {
    rule: String,
    file: String,
    code: String,
    without: String,
    test: String,
}

impl Rule {
    fn name_of_its_step(&self) -> String {
        format!("rules/{}", self.rule.trim_end_matches('/'))
    }
    fn number_that_stays_when_others_come_and_go(&self) -> usize {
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

pub fn gone(old: &str, new: &str) -> Vec<String> {
    let names = |text| -> BTreeSet<String> { parse(text).unwrap_or_default().into_iter().map(|r| r.rule).collect() };
    names(old).difference(&names(new)).cloned().collect()
}

pub fn new_or_changed_for_the_reviewer_to_judge(old: &str, new: &str) -> Vec<String> {
    let old = parse(old).unwrap_or_default();
    parse(new).unwrap_or_default().into_iter().filter(|r| !old.contains(r)).map(|r| r.rule).collect()
}

fn with_a_switch_for_each_rule(text: &str, rules: &[(usize, &Rule)]) -> Result<String, String> {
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

// WHY: a switch, because building the code again for every rule would take many minutes.
const SWITCH_AT_THE_END_OF_EACH_CRATE: &str = "
extern crate std as rule_std;
#[allow(dead_code)]
pub(crate) fn rule_is_off(n: usize) -> bool {
    static OFF: rule_std::sync::OnceLock<Option<usize>> = rule_std::sync::OnceLock::new();
    *OFF.get_or_init(|| rule_std::env::var(\"RULE_OFF\").ok()?.parse().ok()) == Some(n)
}
";

fn files_with_switches(root: &Path, rules: &[Rule]) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let list = Command::new("git").current_dir(root).args(["ls-files", "-z", "--cached", "--others", "--exclude-standard"]).output().map_err(|e| e.to_string())?;
    let mut files = BTreeMap::new();
    for f in String::from_utf8_lossy(&list.stdout).split_terminator('\0') {
        let still_there = fs::read(root.join(f));
        if let Ok(bytes) = still_there {
            files.insert(f.to_string(), bytes);
        }
    }
    let changed: BTreeSet<&String> = rules.iter().map(|r| &r.file).collect();
    let mut crates = BTreeSet::new();
    for file in changed {
        let its: Vec<_> = rules.iter().filter(|r| r.file == *file).map(|r| (r.number_that_stays_when_others_come_and_go(), r)).collect();
        let text = files.get(file).and_then(|b| String::from_utf8(b.clone()).ok()).ok_or(format!("rules.toml names {file}, which isn't there."))?;
        files.insert(file.clone(), with_a_switch_for_each_rule(&text, &its)?.into());
        crates.insert(file.split_once("/src/").ok_or(format!("{file} isn't in a crate."))?.0);
    }
    for c in crates {
        files.get_mut(&format!("{c}/src/lib.frde")).ok_or(format!("{c} isn't a library, so its rules can't be taken out."))?.extend(SWITCH_AT_THE_END_OF_EACH_CRATE.bytes());
    }
    Ok(files)
}

fn make_it_hold_exactly_these(to: &Path, files: &BTreeMap<String, Vec<u8>>) -> std::io::Result<()> {
    fn remove_others(dir: &Path, to: &Path, files: &BTreeMap<String, Vec<u8>>) -> std::io::Result<()> {
        for e in fs::read_dir(dir)? {
            let path = e?.path();
            if path.is_dir() {
                remove_others(&path, to, files)?;
            } else if !path.strip_prefix(to).is_ok_and(|p| files.contains_key(&*p.to_string_lossy())) {
                fs::remove_file(path)?;
            }
        }
        Ok(())
    }
    fs::create_dir_all(to)?;
    remove_others(to, to, files)?;
    for (name, bytes) in files {
        let path = to.join(name);
        let would_be_built_again_for_nothing = fs::read(&path).ok().as_ref() == Some(bytes);
        if !would_be_built_again_for_nothing {
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(path, bytes)?;
        }
    }
    Ok(())
}

type ProgramOfEachTestFile = BTreeMap<String, String>;
type Build<'a> = dyn Fn(&Path, &Path, &BTreeSet<&str>) -> Result<ProgramOfEachTestFile, String> + 'a;

fn build(copy: &Path, target: &Path, wanted: &BTreeSet<&str>, landing: bool) -> Result<ProgramOfEachTestFile, String> {
    let all = lang::tests(copy, target, Some(wanted), landing).map_err(|e| format!("The code doesn't build with its rules switchable:\n{e}"))?;
    Ok(all.into_iter().flat_map(|p| if p.its.is_empty() { vec![(p.file, p.path)] } else { p.its.into_iter().map(|f| (f, p.path.clone())).collect() }).collect())
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Ran {
    Passed,
    Failed,
    TooSlow,
    MissingOrSkipped,
}

type SaidIfItFailedWithEveryRuleInPlace = String;

// WHY: with all of its rounds, because whether a tenth notices that a rule is gone could be luck.
fn test(program: &str, folder: &Path, file: &str, name: &str, off: Option<usize>, secs: u64, marks: Option<&Path>) -> (Ran, SaidIfItFailedWithEveryRuleInPlace) {
    let mut c = Command::new(program);
    let its_name_among_other_files = format!("{}::{name}", lang::module(file));
    c.current_dir(folder).args(["--exact", name, &its_name_among_other_files]).env("FAR", lang::far()).env_remove(steps::WHERE_A_QUEUE_READS_THEM).env_remove("FRDE_REVIEWS").env_remove("RULE_OFF").env_remove(TENTH).stdout(Stdio::piped()).stderr(if off.is_none() { Stdio::piped() } else { Stdio::null() });
    c.args(marks.map(|m| format!("--marks={}", m.display())));
    if let Some(n) = off {
        c.env("RULE_OFF", n.to_string());
    }
    let mut child = c.spawn().expect("start a test program");
    // WHY: on a thread, or a test that says a lot would wait forever for someone to read it.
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
    (if said.contains("test result: ok. 1 passed") { Ran::Passed } else { Ran::MissingOrSkipped }, String::new())
}

#[expect(clippy::too_many_arguments, reason = "its test needs to change each of them")]
fn what_no_test_guards(root: &Path, own: &Path, build: &Build, passed: &Passed, text: &str, secs: u64, repeats: &dyn Fn(&str, &Path) -> bool, every: bool, turn: &dyn Fn() -> Option<Turn>) -> Result<Vec<String>, String> {
    let mut rules: Vec<(usize, Rule)> = parse(text)?.into_iter().map(|r| (r.number_that_stays_when_others_come_and_go(), r)).collect();
    let to = own.join("code");
    let all: Vec<Rule> = rules.iter().map(|(_, r)| r.clone()).collect();
    make_it_hold_exactly_these(&to, &files_with_switches(root, &all)?).map_err(|e| format!("copying the code: {e}"))?;
    let wanted = all.iter().map(|r| r.test.split(' ').next().unwrap_or("")).collect();
    let programs = build(&to, &own.join("build"), &wanted)?;
    let entry = |file: &str| file.replace('/', "-");
    let program = |r: &Rule| r.test.split(' ').next().unwrap_or("").to_string();
    let whole = |file: &str| hash(&[programs[file].as_ref()]);
    struct Built {
        whole: String,
        does_with_these_rules: String,
        repeats: bool,
    }
    let built: BTreeMap<String, Built> = programs.iter().map(|(f, p)| {
        let (whole, code) = built(p.as_ref());
        (f.clone(), Built { whole, does_with_these_rules: hash_with(&[], &(code + text)), repeats: repeats(f, p.as_ref()) })
    }).collect();
    let that_always_do_the_same: BTreeSet<&String> = built.iter().filter(|(_, b)| b.repeats).map(|(f, _)| &programs[f]).collect();
    let marked: BTreeMap<&String, Marked> = that_always_do_the_same.into_iter().filter_map(|p| Some((p, Marked::read(&fs::read(p).ok()?)?))).collect();
    let marked = |r: &Rule| marked.get(programs.get(&program(r))?);
    let its = |r: &Rule| Test::of(passed, "rule", &r.number_that_stays_when_others_come_and_go().to_string());
    let fine_with_all_that_its_test_enters = |r: &Rule| marked(r).map_or(vec![], |now| its(r).passed_when_it_did_the_same(now, None));
    let fine_with_the_whole_program = |r: &Rule| built.get(&program(r)).is_some_and(|b| b.repeats && !every && passed.has(&entry(&program(r)), &b.does_with_these_rules));
    let left = |r: &Rule| !fine_with_the_whole_program(r) && (every || !usual() || fine_with_all_that_its_test_enters(r).is_empty());
    if !rules.iter().any(|(_, r)| left(r)) {
        return Ok(vec![]);
    }
    let _turn = turn();
    // WHY: only now, because something can fail for someone else while we wait.
    let skipped: BTreeSet<String> = rules.iter().filter(|(_, r)| !left(r)).map(|(_, r)| program(r)).collect();
    rules.retain(|(_, r)| left(r));
    // WHY: forgotten before they run, so that nothing is believed if we're stopped meanwhile.
    let would_skip: BTreeSet<usize> = rules.iter().filter(|(_, r)| { let all = fine_with_all_that_its_test_enters(r); its(r).forget_as_it_runs_again(&all); !all.is_empty() }).map(|(n, _)| *n).collect();
    let marks = FolderUntilDropped::new(&format!("rules-{}", hash_with(&[], &own.to_string_lossy())));
    let folder_of = |which: &str, off: Option<usize>| marks.0.join(hash_with(&[], &format!("{which} {off:?}")));
    rules.iter().filter_map(|(_, r)| Some((program(r), built.get(&program(r))?))).for_each(|(f, b)| passed.forget_as_it_runs_again(&entry(&f), &b.does_with_these_rules));
    let with_every_rule_in_place: BTreeSet<(&str, Option<usize>)> = rules.iter().map(|(_, r)| (r.test.as_str(), None)).collect();
    let mut runs: Vec<_> = with_every_rule_in_place.into_iter().collect();
    runs.extend(rules.iter().map(|(n, r)| (r.test.as_str(), Some(*n))));
    // WHY: if it did, what someone else finds meanwhile would be lost when we say that all is fine.
    const NEVER_GIVES_WAY: Option<&Turn> = None;
    let work = |(which, off): &(&str, Option<usize>)| {
        let (file, name) = which.split_once(' ').unwrap_or((which, ""));
        let folder = to.join(file.split_once("/tests/").map_or("", |f| f.0));
        let marks = rules.iter().any(|(_, r)| r.test == *which && marked(r).is_some()).then(|| folder_of(which, *off));
        marks.iter().for_each(|m| fs::create_dir(m).unwrap());
        let step = off.and_then(|n| rules.iter().find(|(its, _)| *its == n)).map(|(_, r)| r.name_of_its_step());
        step.iter().for_each(|s| steps::begins(s));
        let ran = programs.get(file).map_or((Ran::MissingOrSkipped, String::new()), |p| test(p, &folder, file, name, *off, secs, marks.as_deref()));
        step.iter().for_each(|s| steps::was_tried(s));
        ran
    };
    let half_as_some_use_several_threads = thread::available_parallelism().map_or(2, |n| n.get() / 2).max(1);
    let mut ran: BTreeMap<_, _> = runs.iter().copied().zip(each(&runs, half_as_some_use_several_threads, NEVER_GIVES_WAY, work)).collect();
    let not_built_again_meanwhile: BTreeSet<String> = built.iter().filter(|(f, b)| whole(f) == b.whole).map(|(f, _)| f.clone()).collect();
    let mut wrong = vec![];
    let mut fine: BTreeSet<String> = rules.iter().map(|(_, r)| program(r)).collect();
    for (n, r) in &rules {
        let (rule, test) = (&r.rule, &r.test);
        let both = [None, Some(*n)].map(|off| ran[&(test.as_str(), off)].0);
        let problem = match (both[0], both[1]) {
            (Ran::Passed, Ran::Failed) => None,
            (Ran::MissingOrSkipped, _) => Some(format!("\"{rule}\" is guarded by \"{test}\", but no such test runs. If it moved, change it in rules.toml.")),
            (Ran::Failed, _) => {
                let said_once_also_if_it_guards_several = ran.get_mut(&(test.as_str(), None)).map(|r| std::mem::take(&mut r.1)).filter(|s| !s.is_empty());
                Some(format!("\"{test}\" fails in the copy of the code, with every rule in place. So it can't guard \"{rule}\".{}", said_once_also_if_it_guards_several.map_or(String::new(), |s| format!(" It said:\n{s}"))))
            }
            (_, Ran::TooSlow) | (Ran::TooSlow, _) => {
                Some(format!("\"{test}\" takes more than {secs} seconds, with or without the rule \"{rule}\". Choose a quicker test."))
            }
            _ => Some(format!(
                "Nothing guards \"{rule}\": without it, \"{test}\" still passes. Either that test got weaker, or it never tested this. \
                 Make it fail without the rule. Don't remove the rule."
            )),
        };
        steps::ends(&r.name_of_its_step(), problem.is_none(), problem.as_deref().unwrap_or(""));
        if problem.is_some() {
            fine.remove(&program(r));
            if would_skip.contains(n) && !both.contains(&Ran::TooSlow) {
                wrong.push(format!("THE MARKS ARE WRONG about the rule \"{rule}\": `./os check` would have skipped it, because all that its test enters is as it was when it was fine. Solve that before anything else."));
            }
        } else if let Some(now) = marked(r).filter(|_| not_built_again_meanwhile.contains(&program(r))) {
            let (file, name) = test.split_once(' ').unwrap_or((test, ""));
            let entered = |off: Option<usize>, end: &str| {
                let of = |f: &str| fs::read(folder_of(test, off).join(f)).ok();
                let test = of(&format!("{name}{end}")).or(of(&format!("{}::{name}{end}", lang::module(file))))?;
                Some(test.iter().zip(of("the runner")?).map(|(a, b)| a | b).collect::<Vec<u8>>())
            };
            const PASSED: &str = ".ok";
            const FAILED: &str = "";
            if let (Some(with), Some(without)) = (entered(None, PASSED), entered(Some(*n), FAILED)) {
                let no_commit = "0".repeat(40);
                its(r).add(now, &no_commit, None, [&with, &without]);
            }
        }
        wrong.extend(problem);
    }
    let all_of_its_rules_were_tried = |f: &String| !skipped.contains(f);
    fine.retain(all_of_its_rules_were_tried);
    for (file, before) in fine.iter().filter_map(|f| Some((f, built.get(f)?))) {
        if !not_built_again_meanwhile.contains(file) {
            wrong.push(format!("{file} was built again during the checks. Try again."));
        } else if before.repeats {
            passed.add(&entry(file), &before.does_with_these_rules);
        }
    }
    Ok(wrong)
}

pub fn problems(root: &Path, landing: bool) -> Vec<String> {
    let text = fs::read_to_string(root.join("rules.toml")).unwrap_or_default();
    let build = |copy: &Path, target: &Path, wanted: &BTreeSet<&str>| {
        let _turn = turn_to_build_unless_all_is_fine(landing);
        build(copy, target, wanted, landing)
    };
    what_no_test_guards(root, &root.join("target/rules"), &build, &Passed::shared_by_checkouts_that_decide_the_same_about(Results::Rules), &text, LONGEST_FOR_A_GUARD_SECS, &|file, program| usual() && repeats(file, program), HowMuch::of(landing) == HowMuch::Everything, &|| Some(turn("tests", landing))).unwrap_or_else(|e| vec![e])
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULE: &str = "[[rule]]\nrule = \"NAME\"\nfile = \"a/src/lib.frde\"\ncode = \"CODE\"\nwithout = \"OFF\"\ntest = \"a/tests/t.frde TEST\"\n";
    fn rule(name: &str, code: &str, off: &str, test: &str) -> String {
        RULE.replace("NAME", name).replace("CODE", code).replace("OFF", off).replace("TEST", test)
    }

    #[test]
    fn a_switch_needs_one_place_of_its_own() {
        let all = parse(&[rule("one", "x > 1", "true", "t"), rule("two", "> 1 && y", "", "t"), rule("three", "y", "false", "t")].concat()).unwrap();
        let on = |text: &str, which: &[usize]| with_a_switch_for_each_rule(text, &which.iter().map(|n| (*n, &all[*n])).collect::<Vec<_>>());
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
        assert_eq!(new_or_changed_for_the_reviewer_to_judge(&one, &format!("{one}{two}")), ["two"]);
        assert_eq!(new_or_changed_for_the_reviewer_to_judge(&format!("{one}{two}"), &two), [""; 0]);
        for other in [rule("one", "c", "b", "t"), rule("one", "a", "c", "t"), rule("one", "a", "b", "other")] {
            assert_eq!((gone(&one, &other).len(), new_or_changed_for_the_reviewer_to_judge(&one, &other)), (0, vec!["one".to_string()]));
        }
    }

    struct SmallSystem {
        dir: std::path::PathBuf,
    }

    impl SmallSystem {
        fn new(name: &str) -> SmallSystem {
            let small = SmallSystem { dir: std::env::temp_dir().join(format!("fos-rules-{name}-{}", std::process::id())) };
            let _ = fs::remove_dir_all(&small.dir);
            small.write(".gitignore", "/target\n/passed\n");
            small.write("a/src/lib.frde", "#![no_std]\n#![forbid(unsafe_code)]\npub fn small(x: u32) -> bool { x < 10 }\npub fn even(x: u32) -> bool { x % 2 == 0 }\n");
            small.write("a/tests/t.frde", "
            #[test] fn small() { assert!(a::small(3) && !a::small(30)); }
            #[test] fn weak() { assert!(a::small(3) && a::even(2)); }
            #[test] fn broken() { assert!(a::small(30)); }
            #[test] fn slow() { while a::even(2) { std::thread::sleep(std::time::Duration::from_millis(9)) } }
            #[test] #[ignore] fn skipped() { assert!(!a::small(30)); }");
            assert!(Command::new("git").current_dir(&small.dir).args(["init", "-q"]).status().unwrap().success());
            small
        }
        fn write(&self, f: &str, text: &str) {
            fs::create_dir_all(self.dir.join(f).parent().unwrap()).unwrap();
            fs::write(self.dir.join(f), text).unwrap();
        }
        fn compile_its_one_layer(from: &Path, to: &Path) -> Result<(), String> {
            let out = lang::compiler().unwrap().current_dir(from).args(["a=a/src/lib.frde", "t=a/tests/t.frde:test:a", "-o"]).arg(to).output().unwrap();
            if out.status.success() { Ok(()) } else { Err(format!("it doesn't build: {}", String::from_utf8_lossy(&out.stderr))) }
        }
        fn build(copy: &Path, target: &Path, _: &BTreeSet<&str>) -> Result<ProgramOfEachTestFile, String> {
            fs::create_dir_all(target).unwrap();
            let program = target.join("t-program");
            Self::compile_its_one_layer(copy, &program)?;
            Ok([("a/tests/t.frde".to_string(), program.to_str().unwrap().to_string())].into())
        }
        fn look(&self, rules: &str, secs: u64) -> Result<Vec<String>, String> {
            self.look_while(rules, secs, true, &|| None)
        }
        fn look_while(&self, rules: &str, secs: u64, repeats: bool, turn: &dyn Fn() -> Option<Turn>) -> Result<Vec<String>, String> {
            what_no_test_guards(&self.dir, &self.dir.join("target/rules"), &Self::build, &Passed::at(self.dir.join("passed")), rules, secs, &|_, _| repeats, false, turn)
        }
    }

    impl Drop for SmallSystem {
        fn drop(&mut self) {
            if !thread::panicking() {
                fs::remove_dir_all(&self.dir).unwrap();
            }
        }
    }

    #[test]
    fn finds_what_nothing_guards() {
        let small = SmallSystem::new("finds");
        for (test, what) in [("small", None), ("weak", Some("Nothing guards")), ("broken", Some("with every rule in place")),
            ("slow", Some("more than 3 seconds")), ("skipped", Some("no such test runs")), ("other", Some("no such test runs"))] {
            let is_on_meanwhile_or_small_fails_for_another_reason = rule("even", "x % 2 == 0", "false", "weak");
            let list = [is_on_meanwhile_or_small_fails_for_another_reason, rule("small", "x < 10", "true", test)].concat();
            let others_can_take_long_on_a_busy_computer = LONGEST_FOR_A_GUARD_SECS;
            let secs = if test == "slow" { 3 } else { others_can_take_long_on_a_busy_computer };
            let found = small.look(&list, secs).unwrap();
            assert_eq!(found.len(), what.is_some() as usize, "{test}: {found:?}");
            assert!(what.is_none_or(|w| found[0].contains(w) && found[0].contains("\"small\"")), "{test}: {found:?}");
        }
        let found = small.look(&[rule("even", "x % 2 == 0", "false", "broken"), rule("small", "x < 10", "true", "broken")].concat(), LONGEST_FOR_A_GUARD_SECS).unwrap();
        assert_eq!(found.iter().map(|f| ["broken failed", "t.frde:4", "exit status: 1"].map(|w| f.contains(w))).collect::<Vec<_>>(), [[true; 3], [false; 3]], "what a test said has to be there once, also if it guards several: {found:?}");
    }

    #[test]
    fn what_was_fine_is_remembered_for_the_same_rules_and_tests() {
        let small = SmallSystem::new("remembers");
        let good = rule("small", "x < 10", "true", "small");
        let tried = |rules: &str| {
            let turns = std::cell::Cell::new(0);
            let found = small.look_while(rules, LONGEST_FOR_A_GUARD_SECS, true, &|| { turns.set(turns.get() + 1); None }).unwrap();
            (found.len(), turns.get())
        };
        assert_eq!([tried(&good), tried(&good)], [(0, 1), (0, 0)]);
        assert_eq!([tried(&good.replace("true", "x < 9")), tried(&good)], [(1, 1), (0, 0)], "it was something else for a while");
        let tests = fs::read_to_string(small.dir.join("a/tests/t.frde")).unwrap();
        small.write("a/tests/t.frde", &tests.replace("&& !a::small(30)", ""));
        assert_eq!([tried(&good), tried(&good)], [(1, 1), (1, 1)]);
        small.write("a/tests/t.frde", &tests);
        assert_eq!(tried(&good), (0, 0));
        let someone_builds_it_again_meanwhile = || {
            let all = "find \"$0\" -name 't-*' -type f -perm -u+x -exec sh -c 'printf x >> \"$0\"' {} \\;";
            assert!(Command::new("sh").args(["-c", all]).arg(small.dir.join("target/rules/build")).status().unwrap().success());
            None
        };
        let found = small.look_while(&good, LONGEST_FOR_A_GUARD_SECS, false, &someone_builds_it_again_meanwhile).unwrap();
        assert!(found.len() == 1 && found[0].contains("built again"), "{found:?}");
    }

    #[test]
    fn the_real_code_has_no_switches_after_rules_were_tried() {
        let small = SmallSystem::new("real");
        assert_eq!(small.look(&rule("small", "x < 10", "true", "small"), LONGEST_FOR_A_GUARD_SECS).unwrap(), [""; 0]);
        let real = small.dir.join("real");
        SmallSystem::compile_its_one_layer(&small.dir, &real).unwrap();
        assert!(!fs::read(&real).unwrap().windows(8).any(|w| w == b"RULE_OFF"));
        assert!(Command::new(&real).env("RULE_OFF", "0").args(["--exact", "weak"]).status().unwrap().success());
    }

    #[test]
    fn what_does_not_build_or_was_deleted_guards_nothing() {
        let small = SmallSystem::new("deleted");
        assert!(small.look(&rule("small", "x < 10", "nonsense", "small"), LONGEST_FOR_A_GUARD_SECS).unwrap_err().contains("doesn't build"));
        fs::remove_file(small.dir.join("a/tests/t.frde")).unwrap();
        assert!(small.look(&rule("small", "x < 10", "true", "small"), LONGEST_FOR_A_GUARD_SECS).is_err());
    }

    #[test]
    fn a_test_is_found_among_those_of_other_files() {
        let program = std::env::temp_dir().join(format!("fos-found-{}", std::process::id()));
        for (has, found) in [("x", Ran::Passed), ("t::x", Ran::Passed), ("u::x", Ran::MissingOrSkipped)] {
            // WHY: another process writes it, because a file that we have open can't be started.
            let text = format!("printf '#!/bin/sh\nfor a; do [ \"$a\" = {has} ] && echo \"test result: ok. 1 passed\"; done; true\n' > {0} && chmod +x {0}", program.display());
            assert!(Command::new("sh").args(["-c", &text]).status().unwrap().success());
            assert_eq!(test(program.to_str().unwrap(), &std::env::temp_dir(), "a/tests/t.frde", "x", None, LONGEST_FOR_A_GUARD_SECS, None).0, found, "{has}");
        }
        fs::remove_file(&program).unwrap();
    }

    #[test]
    fn only_what_a_change_reaches_is_tried_again_unless_all_is_asked_for() {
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
        let look = |rules: &str, every: bool| what_no_test_guards(&dir, &dir.join("target/rules"), &build, &passed, rules, LONGEST_FOR_A_GUARD_SECS, &|_, _| true, every, &|| None).unwrap();
        let which_ran = |rules: &str, every: bool| {
            let last_written_down = || parse(&both).unwrap().iter().map(|r| fs::read_dir(&Test::of(&passed, "rule", &r.number_that_stays_when_others_come_and_go().to_string()).0).into_iter().flatten().flatten().map(|f| f.metadata().unwrap().modified().unwrap()).max()).collect::<Vec<_>>();
            let before = last_written_down();
            thread::sleep(Duration::from_millis(20));
            assert_eq!(look(rules, every), [""; 0]);
            last_written_down().iter().zip(before).map(|(a, b)| *a != b).collect::<Vec<_>>()
        };
        assert_eq!(which_ran(&both, false), [true, true]);
        let only_one_enters_it = &LIB.replace("x % 2 == 0", "x < 99 && x % 2 == 0").replace("fn even", "fn new() {}\npub fn even");
        write("a/src/lib.frde", only_one_enters_it);
        assert_eq!([which_ran(&both, false), which_ran(&both, false)], [[false, true], [false, false]]);
        write("a/src/lib.frde", &LIB.replace("{ 1 }", "{ 2 }"));
        assert_eq!(which_ran(&both, false), [true, false]);
        write("a/src/lib.frde", &LIB.replace("{ 1 }", "{ 3 }"));
        let other = both.replace("without = \"true\"", "without = \"x < 99\"");
        assert_eq!(look(&other, false), [""; 0]);
        assert_eq!(which_ran(&[even.clone(), small.clone()].concat(), false), [true, false], "other rules that come and go changed it");
        write("a/src/lib.frde", &LIB.replace("{ 1 }", "{ 4 }"));
        assert_eq!([which_ran(&both, false), which_ran(&both, true), which_ran(&both, true)], [[true, false], [true, true], [true, true]], "all is all, also when nothing changed");
        write("a/src/lib.frde", &LIB.replace("{ 1 }", "{ 5 }"));
        let change_what_the_marks_do_not_see = || write("file", "");
        change_what_the_marks_do_not_see();
        assert_eq!(look(&both, false), [""; 0]);
        let found = look(&both, true);
        assert!(found.len() == 2 && found.iter().any(|f| f.contains("MARKS ARE WRONG about the rule \"even\"")), "{found:?}");
        assert_eq!(look(&both, false).len(), 1, "it isn't believed any more");
        fs::remove_dir_all(&dir).unwrap();
    }
}
