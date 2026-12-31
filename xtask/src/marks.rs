use crate::{
    check::names,
    land::git,
    passed::{hex, Passed},
    vm::root,
};
use fos_sim::rounds::TENTH;
use sha1::{Digest, Sha1};
use std::{
    collections::{BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
};

type ListOfFunctions<'a> = &'a [u8];

pub fn apart(program: &[u8]) -> (&[u8], Option<ListOfFunctions<'_>>) {
    let list = || {
        let (all, size) = program.strip_suffix(b"frde marks")?.split_last_chunk::<8>()?;
        all.split_at_checked(all.len().checked_sub(u64::from_le_bytes(*size) as usize)?)
    };
    list().map_or((program, None), |(program, list)| (program, Some(list)))
}

type HashOfAName = [u8; 8];
type NumberOfWhatItDoes = String;
const WHAT_COMES_BEFORE_ALL_FUNCTIONS: usize = 0;

pub struct Marked {
    functions_in_the_order_of_their_marks: Vec<(HashOfAName, NumberOfWhatItDoes)>,
    at: HashMap<HashOfAName, usize>,
    asks_which_tenth_to_do: Vec<HashOfAName>,
}
impl Marked {
    pub fn read(program: &[u8]) -> Option<Marked> {
        let of = |l: &str| l.split_once(' ').map(|(number, name)| (Sha1::digest(name)[..8].try_into().unwrap(), number.to_string()));
        let all: Vec<(HashOfAName, NumberOfWhatItDoes)> = std::str::from_utf8(apart(program).1?).ok()?.lines().map(of).collect::<Option<_>>()?;
        let at: HashMap<_, _> = all.iter().enumerate().map(|(i, (name, _))| (*name, i)).collect();
        let mut asks_which_tenth_to_do: Vec<HashOfAName> = std::str::from_utf8(apart(program).1?).ok()?.lines().zip(&all)
            .filter(|(l, _)| l.split_once(' ').is_some_and(|(_, name)| name.starts_with("rounds::tenth"))).map(|(_, f)| f.0).collect();
        let anyone_could_have_asked = asks_which_tenth_to_do.is_empty() && names(program, TENTH);
        if anyone_could_have_asked {
            asks_which_tenth_to_do.push(all.get(WHAT_COMES_BEFORE_ALL_FUNCTIONS)?.0);
        }
        let no_two_have_one_name = at.len() == all.len();
        (no_two_have_one_name && !all.is_empty()).then_some(Marked { functions_in_the_order_of_their_marks: all, at, asks_which_tenth_to_do })
    }
    fn what_they_do_together_if_none_is_gone(&self, names: &[u8]) -> Option<[u8; 20]> {
        let mut sum = Sha1::new();
        for name in names.chunks(8) {
            sum.update(&self.functions_in_the_order_of_their_marks[*self.at.get(name)?].1);
        }
        Some(sum.finalize().into())
    }
}

type FolderWithAFileForEachTimeItPassed = PathBuf;
pub struct Test(pub FolderWithAFileForEachTimeItPassed);
pub struct PassedBefore {
    file: PathBuf,
    commit: String,
    enough_for_these_rounds: bool,
}
fn which_rounds(tenth: Option<u8>) -> u8 {
    tenth.map_or(b'a', |n| b'0' + n)
}
impl Test {
    pub fn of(passed: &Passed, program: &str, test: &str) -> Test {
        Test(passed.0.join("tests").join(hex(&Sha1::digest(format!("{program} {test}")))))
    }
    pub fn passed_when_it_did_the_same(&self, now: &Marked, tenth: Option<u8>) -> Vec<PassedBefore> {
        let files = fs::read_dir(&self.0).into_iter().flatten().flatten().map(|e| e.path());
        files.filter_map(|file| {
            let all = fs::read(&file).ok()?;
            let (did, rest) = all.split_first_chunk::<20>()?;
            let (commit, rest) = rest.split_at_checked(40)?;
            let (did_rounds, names) = rest.split_first()?;
            let is_whole = file.ends_with(hex(&Sha1::digest(&all))) && !names.is_empty();
            let does_the_same = is_whole && now.what_they_do_together_if_none_is_gone(names)? == *did;
            let asked = names.chunks(8).any(|n| now.asks_which_tenth_to_do.iter().any(|a| a == n));
            let enough_for_these_rounds = !asked || [which_rounds(tenth), which_rounds(None)].contains(did_rounds);
            does_the_same.then(|| PassedBefore { file, commit: String::from_utf8_lossy(commit).to_string(), enough_for_these_rounds })
        }).collect()
    }
    pub fn forget_as_it_runs_again(&self, known: &[PassedBefore]) {
        known.iter().for_each(|k| stop_if_still_there(fs::remove_file(&k.file)));
    }
    pub fn add(&self, now: &Marked, commit: &str, tenth: Option<u8>, marks_of_its_process_and_of_who_started_it: [&[u8]; 2]) {
        let all = &now.functions_in_the_order_of_their_marks;
        let (functions, marks) = (all.len() - 1, marks_of_its_process_and_of_who_started_it);
        if commit.len() != 40 || marks.iter().any(|m| m.len() != functions.next_multiple_of(4096)) {
            return;
        }
        let entered = (0..functions).filter(|i| marks.iter().any(|m| m[*i] != 0)).map(|i| i + 1);
        let names: Vec<u8> = [WHAT_COMES_BEFORE_ALL_FUNCTIONS].into_iter().chain(entered).flat_map(|i| all[i].0).collect();
        let all = [&now.what_they_do_together_if_none_is_gone(&names).expect("its own names")[..], commit.as_bytes(), &[which_rounds(tenth)], &names].concat();
        let called_after_its_content = self.0.join(hex(&Sha1::digest(&all)));
        let new = self.0.join(format!("new-{}", std::process::id()));
        fs::create_dir_all(&self.0).unwrap();
        fs::write(&new, &all).unwrap();
        fs::rename(&new, called_after_its_content).unwrap();
        const FURTHER_THAN_BRANCHES_GO_BACK: usize = 20;
        let mut times: Vec<_> = fs::read_dir(&self.0).unwrap().flatten().filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
        times.sort();
        times.iter().rev().skip(FURTHER_THAN_BRANCHES_GO_BACK).for_each(|(_, f)| drop(fs::remove_file(f)));
    }
}

pub struct FolderUntilDropped(pub PathBuf);
impl FolderUntilDropped {
    pub fn new(name: &str) -> FolderUntilDropped {
        let all = root().join("target/marks");
        let marks = all.join(format!("{}-{}", name.replace('/', "-"), std::process::id()));
        let left_by_an_earlier_process_with_our_number = &marks;
        stop_if_still_there(fs::remove_dir_all(left_by_an_earlier_process_with_our_number));
        let left_by_one_that_was_stopped = |f: &PathBuf| f.to_string_lossy().rsplit('-').next().is_some_and(|p| p.parse::<u32>().is_ok() && !Path::new("/proc").join(p).exists());
        fs::read_dir(&all).into_iter().flatten().flatten().map(|e| e.path()).filter(left_by_one_that_was_stopped).for_each(|f| drop(fs::remove_dir_all(f)));
        fs::create_dir_all(&marks).unwrap();
        FolderUntilDropped(marks)
    }
}
impl Drop for FolderUntilDropped {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

type CommitAtWhichItPassedAsItIs = String;

pub struct Run {
    now: Marked,
    tenth: Option<u8>,
    tests: Vec<(String, Test, Option<CommitAtWhichItPassedAsItIs>)>,
    marks: FolderUntilDropped,
}
impl Run {
    pub fn of_those_that_could_do_something_else(passed: &Passed, name: &str, program: &[u8], tests: BTreeSet<String>, tenth: Option<u8>, every: bool) -> Option<Run> {
        let now = Marked::read(program)?;
        let tests = tests.into_iter().filter_map(|t| {
            let its = Test::of(passed, name, &t);
            let known = its.passed_when_it_did_the_same(&now, tenth);
            if known.iter().any(|k| k.enough_for_these_rounds) && !every {
                return None;
            }
            its.forget_as_it_runs_again(&known);
            let commit = known.into_iter().find(|k| k.enough_for_these_rounds).map(|k| k.commit);
            Some((t, its, commit))
        }).collect();
        Some(Run { now, tenth, tests, marks: FolderUntilDropped::new(name) })
    }
    pub fn count(&self) -> usize {
        self.tests.len()
    }
    pub fn words(&self) -> Vec<String> {
        [format!("--marks={}", self.marks.0.display()), "--exact".into()].into_iter().chain(self.tests.iter().map(|t| t.0.clone())).collect()
    }
    pub fn remember_what_passed_and_say_which_marks_are_wrong(self) -> Vec<String> {
        let commit = git(&root(), &["rev-parse", "HEAD"]).unwrap_or_default();
        let of = |name: &str| fs::read(self.marks.0.join(name)).ok();
        let never_started = |name: &str| of(name).is_none();
        let runner = of("the runner").unwrap_or_default();
        self.tests.iter().filter_map(|(name, its, known)| match of(&format!("{name}.ok")) {
            Some(marks) => {
                its.add(&self.now, &commit, self.tenth, [&marks, &runner]);
                None
            }
            None if never_started(name) => None,
            None => known.as_ref().map(|commit| format!(
                "THE MARKS ARE WRONG about {name}: it fails, but `./os check` would have skipped it, because every function that it enters is as it was when it passed. \
                 What it depends on and they don't see is in `git diff {commit}`, or it doesn't always do the same. Solve that before anything else: until then, checks can miss mistakes."
            )),
        }).collect()
    }
}
// WHY: what is still there would be believed.
fn stop_if_still_there(removed: std::io::Result<()>) {
    assert!(removed.as_ref().err().is_none_or(|e| e.kind() == std::io::ErrorKind::NotFound), "{removed:?}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        check::{self, nice, usual, Program},
        lang,
        passed::{each, HowMuch::{self, ATenthOfTheRounds, Everything, WhatCouldDoSomethingElse}},
    };
    use std::{
        process::Command,
        sync::atomic::{AtomicUsize, Ordering::Relaxed},
    };

    const COMMIT: &str = "0123456789012345678901234567890123456789";
    const LIB: &str = "
        pub trait Shape { fn sides(&self) -> u32; }
        pub struct Cube; pub struct Ball;
        impl Shape for Cube { #[inline(never)] fn sides(&self) -> u32 { 6 } }
        impl Shape for Ball { #[inline(never)] fn sides(&self) -> u32 { 1 } }
        pub static SHAPES: [&(dyn Shape + Sync); 2] = [&Cube, &Ball];
        #[inline(never)] pub fn sides(n: usize) -> u32 { SHAPES[n].sides() }

        pub static NAMES: [&str; 2] = [\"one\", \"two\"];
        #[inline(never)] pub fn name(n: usize) -> &'static str { NAMES[n] }

        fn small(x: u32) -> u32 { x + 1 }
        #[inline(never)] pub fn uses_small(x: u32) -> u32 { small(x) * 2 }

        pub static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(5);
        #[inline(never)] pub fn count() -> u32 { COUNT.load(std::sync::atomic::Ordering::Relaxed) }

        #[inline(never)] pub fn on_a_thread(x: u32) -> u32 { x ^ 9 }
        #[inline(never)] pub fn file() -> &'static [u8] { include_bytes!(\"file.txt\") }

        #[inline(never)] fn plus(x: u32, more: u32) -> u32 { x + more }
        #[inline(never)] pub fn plus_ten(x: u32) -> u32 { plus(x, 10) }

        #[inline(never)] pub fn like_a(x: u32) -> u32 { x * 7 + 3 }
        #[inline(never)] pub fn like_b(x: u32) -> u32 { x * 7 + 3 }

        pub mod a { #[inline(never)] pub fn same(x: u32) -> u32 { x / 3 } }
        pub mod b { #[inline(never)] pub fn same(x: u32) -> u32 { x / 5 } }

        #[inline(never)] pub fn each(l: &mut [u32], f: &dyn Fn(u32) -> u32) { for x in l { *x = f(*x); } }
        #[inline(never)] pub fn doubled(l: &mut [u32]) { each(l, &|x| x * 2) }
        #[inline(never)] pub fn halved(l: &mut [u32]) { each(l, &|x| x / 2) }

        #[inline(never)] pub fn checked(l: &[u32], n: usize) -> u32 { assert!(n != 77, \"not that one\"); l[n] }
        #[inline(never)] pub fn first() -> u32 { 1 }
        pub static FIRST: fn() -> u32 = first;
        pub static WHO: (u32, &fn() -> u32) = (3, &FIRST);
        #[inline(never)] pub fn who() -> u32 { WHO.0 + (WHO.1)() }
    ";
    const TESTS: &str = "
        #[test] fn cube() { assert!(a::sides(0) == 6); }
        #[test] fn ball() { assert!(a::sides(1) > 0); }
        #[test] fn name() { assert!(a::name(0) != a::name(1)); }
        #[test] fn small() { assert!(a::uses_small(1) > 0); }
        #[test] fn count() { a::COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed); assert!(a::count() > 0); }
        #[test] fn count_again() { assert!(a::count() > 0); }
        #[test] fn thread() { std::thread::spawn(|| assert!(a::on_a_thread(1) > 0)).join().unwrap(); }
        #[test] fn forgotten_thread() { std::thread::spawn(|| while a::on_a_thread(1) > 0 {}); std::thread::sleep(std::time::Duration::from_millis(300)); }
        #[test] fn file() { assert!(a::file().len() > 0); }
        #[test] fn plus() { assert!(a::plus_ten(1) > 0); }
        #[test] fn like_a() { assert!(a::like_a(1) > 0); }
        #[test] fn like_b() { assert!(a::like_b(1) > 0); }
        #[test] fn same_a() { assert!(a::a::same(9) < 9); }
        #[test] fn same_b() { assert!(a::b::same(9) < 9); }
        #[test] fn doubled() { let mut l = [1, 2]; a::doubled(&mut l); assert!(l[0] > 0); }
        #[test] fn halved() { let mut l = [8, 2]; a::halved(&mut l); assert!(l[0] > 0); }
        #[test] fn checked() { assert!(a::checked(&[1; 100], std::env::args().count()) > 0); }
        #[test] fn who() { assert!(a::who() > 0); }
        #[test] fn broken() { assert!(a::first() == 0); }
        #[test] #[should_panic] fn panics() { a::checked(&[1], 1); }";

    struct Try {
        name_of_its_own: String,
        dir: PathBuf,
        passed: Passed,
    }
    impl Try {
        fn new(name: &str) -> Try {
            let dir = std::env::temp_dir().join(format!("fos-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Try { name_of_its_own: name.into(), passed: Passed(dir.join("passed")), dir }
        }
        fn build(&self, lib: &str, tests: &str, file: &str, with: &[&str]) -> PathBuf {
            static N: AtomicUsize = AtomicUsize::new(0);
            let dir = self.dir.join(N.fetch_add(1, Relaxed).to_string());
            fs::create_dir(&dir).unwrap();
            for (f, text) in [("lib.frde", lib), ("t.frde", tests), ("file.txt", file)] {
                fs::write(dir.join(f), text).unwrap();
            }
            let out = lang::compiler().unwrap().current_dir(&dir).args(["a=lib.frde", "t=t.frde:test:a", "--marks", "-o", "program"]).args(with).output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            dir.join("program")
        }
        fn run(&self, program: &Path, names: BTreeSet<String>) -> Vec<String> {
            self.run_tenth(program, names, None)
        }
        fn run_tenth(&self, program: &Path, names: BTreeSet<String>, tenth: Option<u8>) -> Vec<String> {
            let run = Run::of_those_that_could_do_something_else(&self.passed, &self.name_of_its_own, &fs::read(program).unwrap(), names, tenth, true).unwrap();
            nice(program.to_str().unwrap()).args(run.words()).env_remove(TENTH).envs(tenth.map(|n| (TENTH, n.to_string()))).output().unwrap();
            run.remember_what_passed_and_say_which_marks_are_wrong()
        }
        fn test(&self, name: &str) -> Test {
            Test::of(&self.passed, &self.name_of_its_own, name)
        }
        fn have_to_run_again(&self, now: &Marked) -> BTreeSet<&'static str> {
            names().filter(|t| self.test(t).passed_when_it_did_the_same(now, None).is_empty()).collect()
        }
    }
    fn names() -> impl Iterator<Item = &'static str> {
        TESTS.split("fn ").skip(1).map(|t| t.split('(').next().unwrap())
    }

    #[test]
    fn a_test_runs_again_when_something_that_it_enters_changed() {
        let it = Try::new("marks");
        const FAILS_OR_HAS_TO_PANIC_ANYWHERE: &str = "broken panics";
        let set = |names: &str| -> BTreeSet<String> { names.split_whitespace().chain(FAILS_OR_HAS_TO_PANIC_ANYWHERE.split(' ')).map(String::from).collect() };
        let program = it.build(LIB, TESTS, "one", &[]);
        let whole = fs::read(&program).unwrap();
        let first = Marked::read(&whole).unwrap();
        assert_eq!(it.have_to_run_again(&first).len(), names().count(), "nothing ran yet");
        assert_eq!(it.run(&program, names().map(String::from).collect()), [""; 0]);
        let left = |lib: &str, tests: &str, file: &str| -> BTreeSet<String> {
            let now = Marked::read(&fs::read(it.build(lib, tests, file, &[])).unwrap()).unwrap();
            it.have_to_run_again(&now).into_iter().map(String::from).collect()
        };
        assert_eq!(left(LIB, TESTS, "one"), set(""));
        let through_a_table = [
            ("u32 { 6 }", "u32 { 7 }", "cube"),
            ("[&Cube, &Ball]", "[&Ball, &Cube]", "cube ball"),
        ];
        let in_data_that_data_leads_to = [
            ("\"two\"", "\"three\"", "name"),
            ("(3, &FIRST)", "(4, &FIRST)", "who"),
            ("u32 { 1 }\n        pub static FIRST", "u32 { 2 }\n        pub static FIRST", "who"),
            ("fn() -> u32 = first", "fn() -> u32 = count", "who"),
        ];
        let passed_like_the_line_of_a_panic = [("plus(x, 10)", "plus(x, 11)", "plus")];
        let put_in_place_where_it_is_called = [("x + 1", "x + 2", "small")];
        let what_a_static_starts_as = [
            ("AtomicU32::new(5)", "AtomicU32::new(6)", "count count_again"),
        ];
        let on_another_thread = [
            ("x ^ 9", "x ^ 8", "thread forgotten_thread"),
        ];
        let were_the_same_and_now_one_is_not = [
            ("fn like_b(x: u32) -> u32 { x * 7 + 3 }", "fn like_b(x: u32) -> u32 { x * 7 + 4 }", "like_b"),
        ];
        let in_one_place = [
            ("x / 5", "x / 6", "same_b"),
            ("|x| x / 2", "|x| x / 4", "halved"),
            ("n != 77", "n != 78", "checked"),
        ];
        let only_moved_or_entered_by_nobody = [
            ("\n        pub trait Shape", "\n\n\n        pub fn new(l: &mut [u32]) { each(l, &|x| x + 5) }\n        pub trait Shape", ""),
            ("pub fn on_a_thread", "pub fn nobody() -> u32 { count() + 7 } #[inline(never)] pub fn on_a_thread", ""),
        ];
        let changes = [&through_a_table[..], &in_data_that_data_leads_to, &passed_like_the_line_of_a_panic, &put_in_place_where_it_is_called, &what_a_static_starts_as, &on_another_thread, &were_the_same_and_now_one_is_not, &in_one_place, &only_moved_or_entered_by_nobody].concat();
        each(&changes, 6, None, |(from, to, which)| {
            assert_eq!(LIB.matches(from).count(), 1, "{from}");
            let changed = left(&LIB.replace(from, to), TESTS, "one");
            let the_compiler_may_have_kept_the_other: BTreeSet<String> = if *which == "like_b" { set("like_a like_b") } else { set(which) };
            assert!(changed.is_superset(&set(which)) && changed.is_subset(&the_compiler_may_have_kept_the_other), "{to}: {changed:?}");
        });
        assert_eq!(left(LIB, TESTS, "two"), set("file"));
        let another_test_before_the_others = format!("#[test] fn new() {{ static N: u32 = 3; let mut l = [N]; a::each(&mut l, &|x| x + 4); }}\n{TESTS}");
        assert_eq!(left(LIB, &another_test_before_the_others, "one"), set(""));
        assert_eq!(left(LIB, &TESTS.replace("#[test] fn cube", "#[test] #[should_panic] fn cube"), "one"), set("cube"));
        assert_eq!(left(LIB, TESTS, "one"), set(""), "back again, although others ran meanwhile");

        let with_another_number_in_line = |line: usize| {
            let list = apart(&whole).1.unwrap();
            let before: usize = list.split_inclusive(|b| *b == b'\n').take(line).map(<[u8]>::len).sum();
            let mut other = whole.clone();
            other[whole.len() - 18 - list.len() + before] ^= 1;
            Marked::read(&other).unwrap()
        };
        assert_eq!(it.have_to_run_again(&with_another_number_in_line(WHAT_COMES_BEFORE_ALL_FUNCTIONS)).len(), names().count());
        let marks = |at: usize| {
            let mut marks = vec![0; (first.functions_in_the_order_of_their_marks.len() - 1).next_multiple_of(4096)];
            marks[at] = 1;
            marks
        };
        let its = it.test("made up");
        its.add(&first, COMMIT, None, [&marks(3), &marks(5)]);
        assert_eq!([&first, &with_another_number_in_line(4), &with_another_number_in_line(5), &with_another_number_in_line(6)].map(|now| its.passed_when_it_did_the_same(now, None).len()), [1, 0, 1, 0], "what the one that starts them enters belongs to every test too");

        let its = it.test("cube").0;
        let file = fs::read_dir(&its).unwrap().next().unwrap().unwrap().path();
        let good = fs::read(&file).unwrap();
        let flipped = [&good[..30], &[good[30] ^ 1], &good[31..]].concat();
        for bad in [&good[..good.len() - 8], &good[..20], &[], &flipped] {
            fs::write(&file, bad).unwrap();
            assert!(it.have_to_run_again(&first).contains("cube"), "what isn't whole was believed");
        }
        fs::write(&file, &good).unwrap();
        assert!(!it.have_to_run_again(&first).contains("cube"));
        let marks_of_another_program = [&[1; 4096][..], &[0; 100]];
        it.test("new").add(&first, COMMIT, None, marks_of_another_program);
        assert!(it.test("new").passed_when_it_did_the_same(&first, None).is_empty());
        let (with_a_part_of_its_marks, without) = (&whole[..whole.len() - 1], b"frde marks");
        assert!(Marked::read(with_a_part_of_its_marks).is_none() && Marked::read(without).is_none());
        fs::remove_dir_all(&it.dir).unwrap();
    }

    #[test]
    fn all_that_rustc_made_belongs_to_whoever_calls_a_part_of_it() {
        let it = Try::new("marks-vault");
        assert!(nice("./vault.sh").arg("--if-older").current_dir(root().join("frde-lang")).status().unwrap().success());
        let (vault, other) = (root().join("frde-lang/target/vault.elf"), it.dir.join("other.elf"));
        fs::write(&other, [fs::read(&vault).unwrap(), vec![0]].concat()).unwrap();
        let lib = "extern \"C\" { fn vault_random(to: *mut u8, n: usize); }
            pub fn random() -> bool { let mut b = [0u8; 32]; unsafe { vault_random(b.as_mut_ptr(), 32) }; b != [0; 32] }";
        let tests = "#[test] fn cube() { assert!(a::random()); } #[test] fn ball() {}";
        let build = |with: &Path| it.build(lib, tests, "", &["--with", with.to_str().unwrap()]);
        let first = build(&vault);
        it.run(&first, ["ball", "cube"].map(String::from).into());
        let left = |program: &Path| it.have_to_run_again(&Marked::read(&fs::read(program).unwrap()).unwrap()).into_iter().filter(|t| ["ball", "cube"].contains(t)).collect::<Vec<_>>();
        assert_eq!((left(&first), left(&build(&other))), (vec![], vec!["cube"]));
        fs::remove_dir_all(&it.dir).unwrap();
    }

    #[test]
    fn a_tenth_only_counts_for_the_same_tenth_and_never_for_all() {
        let it = Try::new("marks-tenth");
        let lib = "pub mod rounds { #[inline(never)] pub fn tenth() -> bool { std::env::var(\"TENTH\").is_ok() } }";
        let tests = "#[test] fn long() { a::rounds::tenth(); } #[test] fn plain() {}";
        let build = |lib: &str, tests: &str| it.build(lib, tests, "", &[]);
        let both = || ["long", "plain"].map(String::from).into();
        let enough = |program: &Path| {
            let now = Marked::read(&fs::read(program).unwrap()).unwrap();
            ["long", "plain"].map(|t| [Some(3), Some(4), None].map(|tenth| it.test(t).passed_when_it_did_the_same(&now, tenth).iter().filter(|k| k.enough_for_these_rounds).count()))
        };
        let program = build(lib, tests);
        it.run_tenth(&program, both(), Some(3));
        assert_eq!(enough(&program), [[1, 0, 0], [1, 1, 1]]);
        it.run_tenth(&program, both(), Some(4));
        assert_eq!(enough(&program), [[0, 1, 0], [1, 1, 1]], "when it runs again, no earlier time counts");
        it.run(&program, both());
        assert_eq!(enough(&program), [[1, 1, 1], [1, 1, 1]], "all of them are enough for each");
        let anyone_could_have_asked = build(&lib.replace("tenth()", "part()"), &tests.replace("tenth()", "part()"));
        let program = anyone_could_have_asked;
        it.run_tenth(&program, both(), Some(3));
        assert_eq!(enough(&program), [[1, 0, 0], [1, 0, 0]]);
        let needs_a_tenth = build(lib, &tests.replace("a::rounds::tenth();", "assert!(a::rounds::tenth());"));
        let program = needs_a_tenth;
        it.run_tenth(&program, both(), Some(3));
        assert_eq!((enough(&program), it.run(&program, both())), ([[1, 0, 0], [1, 1, 1]], vec![]), "it fails with all rounds, and the marks aren't why");
        fs::remove_dir_all(&it.dir).unwrap();
    }

    #[test]
    fn what_a_stopped_run_left_is_no_result_of_one_with_its_number() {
        let it = Try::new("marks-left");
        let program = it.build("pub fn one() -> u32 { 1 }", "#[test] fn good() {} #[test] fn bad() { assert!(a::one() == 2); }", "", &[]);
        let all = root().join("target/marks");
        let mine = all.join(format!("{}-{}", it.name_of_its_own, std::process::id()));
        fs::create_dir_all(&mine).unwrap();
        let now = Marked::read(&fs::read(&program).unwrap()).unwrap();
        fs::write(mine.join("bad.ok"), vec![1; (now.functions_in_the_order_of_their_marks.len() - 1).next_multiple_of(4096)]).unwrap();
        let mut other = Command::new("true").spawn().unwrap();
        let (dead, runs) = (all.join(format!("left-{}", other.id())), all.join("left-1"));
        other.wait().unwrap();
        [&dead, &runs].iter().for_each(|f| fs::create_dir_all(f).unwrap());
        assert_eq!(it.run(&program, ["bad", "good"].map(String::from).into()), [""; 0]);
        assert_eq!(["bad", "good"].map(|t| it.test(t).passed_when_it_did_the_same(&now, None).len()), [0, 1]);
        assert_eq!([&mine, &dead, &runs].map(|f| f.exists()), [false, false, true], "only those whose process is gone");
        fs::remove_dir(&runs).unwrap();
        let nobody_asks_how_it_ended = Run::of_those_that_could_do_something_else(&it.passed, &it.name_of_its_own, &fs::read(&program).unwrap(), BTreeSet::new(), None, true).unwrap();
        drop(nobody_asks_how_it_ended);
        assert!(!mine.exists());
        fs::remove_dir_all(&it.dir).unwrap();
    }

    #[test]
    fn a_landing_skips_what_would_do_the_same_and_a_run_of_everything_finds_wrong_marks() {
        if !usual() {
            return;
        }
        let it = Try::new("marks-land");
        let file = it.dir.join("file");
        let lib = |n: u32| format!("#[inline(never)] pub fn one() -> u32 {{ {n} }}");
        let (next, path) = (it.dir.join("next"), it.dir.join("path"));
        let tests = format!("#[test] fn one() {{ assert!(a::one() > 0); let _ = std::fs::rename({next:?}, {path:?}); }} #[test] fn two() {{ assert!(std::fs::read({file:?}).is_ok()); }}");
        let build = |n| it.build(&lib(n), &tests, "", &[]);
        let (one, two) = (build(1), build(2));
        let name = "crates/sim/tests/history.frde";
        let of = |path: &Path| Program { file: name.into(), its: vec![], folder: String::new(), path: path.to_str().unwrap().into() };
        let checks = |path: &Path, how_much: HowMuch| check::run_what_has_not_passed_as_it_is(&[of(path)], &it.passed, how_much, &|| None);
        fs::write(&file, "").unwrap();
        assert!(checks(&one, ATenthOfTheRounds));
        fs::remove_file(&file).unwrap();
        assert!(checks(&one, WhatCouldDoSomethingElse), "all of it passed as it is");
        assert!(checks(&two, WhatCouldDoSomethingElse), "nobody sees the file");
        assert!(!checks(&two, Everything));
        assert!(!checks(&two, WhatCouldDoSomethingElse), "it isn't believed any more");
        fs::write(&file, "").unwrap();
        assert!(checks(&two, Everything));
        fs::remove_file(&file).unwrap();
        assert!(checks(&two, WhatCouldDoSomethingElse), "now all of it passed");
        fs::write(&file, "").unwrap();
        let three = build(3);
        fs::hard_link(&three, &path).unwrap();
        let takes_its_place_while_it_runs = &next;
        fs::hard_link(&two, takes_its_place_while_it_runs).unwrap();
        assert!(!checks(&path, ATenthOfTheRounds) && !next.exists());
        let its = Test::of(&it.passed, name, "one");
        assert!(its.passed_when_it_did_the_same(&Marked::read(&fs::read(&three).unwrap()).unwrap(), None).is_empty(), "nobody knows which one it was");
        let names = || ["one", "two"].map(String::from).into();
        fs::write(&file, "").unwrap();
        assert_eq!(it.run(&one, names()), [""; 0]);
        let its = it.test("two").0;
        let known = fs::read(fs::read_dir(&its).unwrap().next().unwrap().unwrap().path()).unwrap();
        let passed_in_another_checkout_too = [&known[..20], COMMIT.as_bytes(), &known[60..]].concat();
        fs::write(its.join(hex(&Sha1::digest(&passed_in_another_checkout_too))), passed_in_another_checkout_too).unwrap();
        fs::remove_file(&file).unwrap();
        let wrong = it.run(&two, names());
        assert!(wrong.len() == 1 && wrong[0].contains("WRONG about two") && wrong[0].contains("git diff"), "{wrong:?}");
        assert_eq!(it.run(&two, names()), [""; 0], "only once");
        fs::remove_dir_all(&it.dir).unwrap();
    }
}
