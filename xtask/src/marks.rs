//! Which tests a change can't reach. A test program that was compiled with `--marks` says what each of its functions
//! does, as a number, and which of them each test enters. If all of those still have the number that they had when the
//! test passed, it would do exactly the same again. `frde-lang/src/marks.rs` says what is in such a number.
//!
//! In doubt, a test runs: whatever is missing, damaged or not understood here is as if it never passed.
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

/// The program itself, and behind it the list of its functions, if it was compiled with marks.
pub fn apart(program: &[u8]) -> (&[u8], Option<&[u8]>) {
    let list = || {
        let (all, size) = program.strip_suffix(b"frde marks")?.split_last_chunk::<8>()?;
        all.split_at_checked(all.len().checked_sub(u64::from_le_bytes(*size) as usize)?)
    };
    list().map_or((program, None), |(program, list)| (program, Some(list)))
}

type Name = [u8; 8];
/// The functions of a program, in the order of their marks: a hash of what each is called, and the number of what it does.
/// The first is what comes before all of them.
pub struct Marked {
    all: Vec<(Name, String)>,
    at: HashMap<Name, usize>,
    /// Those that say which tenth of the rounds to do. If nobody knows which that is, it's what every test enters.
    asks: Vec<Name>,
}
impl Marked {
    pub fn read(program: &[u8]) -> Option<Marked> {
        let of = |l: &str| l.split_once(' ').map(|(number, name)| (Sha1::digest(name)[..8].try_into().unwrap(), number.to_string()));
        let all: Vec<(Name, String)> = std::str::from_utf8(apart(program).1?).ok()?.lines().map(of).collect::<Option<_>>()?;
        let at: HashMap<_, _> = all.iter().enumerate().map(|(i, (name, _))| (*name, i)).collect();
        let mut asks: Vec<Name> = std::str::from_utf8(apart(program).1?).ok()?.lines().zip(&all)
            .filter(|(l, _)| l.split_once(' ').is_some_and(|(_, name)| name.starts_with("rounds::tenth"))).map(|(_, f)| f.0).collect();
        if asks.is_empty() && names(program, TENTH) {
            asks.push(all.first()?.0);
        }
        // Which of two with one name was entered, nobody could say.
        (at.len() == all.len() && !all.is_empty()).then_some(Marked { all, at, asks })
    }
    /// What the functions with these names do, all together. Nothing if one of them is gone.
    fn does(&self, names: &[u8]) -> Option<[u8; 20]> {
        let mut sum = Sha1::new();
        for name in names.chunks(8) {
            sum.update(&self.all[*self.at.get(name)?].1);
        }
        Some(sum.finalize().into())
    }
}

/// What one test entered, each time that it passed. Each file is for one time: what all of these functions did, the commit
/// that it was built from or that others came on top of, which tenth of its rounds it did or `a` for all, and the functions'
/// names. It's called after its content, so that one that is damaged or was only written in part is never believed.
pub struct Test(pub PathBuf);
/// One of those times, if all of these functions still do that.
pub struct Before {
    file: PathBuf,
    commit: String,
    /// Whether it says anything about a run with these rounds. If the test asked for them, it does only if they
    /// were the same ones, or all.
    enough: bool,
}
fn rounds(tenth: Option<u8>) -> u8 {
    tenth.map_or(b'a', |n| b'0' + n)
}
impl Test {
    pub fn of(passed: &Passed, program: &str, test: &str) -> Test {
        Test(passed.0.join("tests").join(hex(&Sha1::digest(format!("{program} {test}")))))
    }
    /// Each time that it passed when it did exactly what it does in this program.
    pub fn passed(&self, now: &Marked, tenth: Option<u8>) -> Vec<Before> {
        let files = fs::read_dir(&self.0).into_iter().flatten().flatten().map(|e| e.path());
        files.filter_map(|file| {
            let all = fs::read(&file).ok()?;
            let (did, rest) = all.split_first_chunk::<20>()?;
            let (commit, rest) = rest.split_at_checked(40)?;
            let (did_rounds, names) = rest.split_first()?;
            let right = file.ends_with(hex(&Sha1::digest(&all))) && !names.is_empty() && now.does(names)? == *did;
            let asked = names.chunks(8).any(|n| now.asks.iter().any(|a| a == n));
            let enough = !asked || [rounds(tenth), rounds(None)].contains(did_rounds);
            right.then(|| Before { file, commit: String::from_utf8_lossy(commit).to_string(), enough })
        }).collect()
    }
    /// It runs again. If it's stopped now, that it passed says nothing any more.
    pub fn forget(&self, known: &[Before]) {
        known.iter().for_each(|k| gone(fs::remove_file(&k.file)));
    }
    /// It passed, and these are the marks of its process and of the one that started it.
    pub fn add(&self, now: &Marked, commit: &str, tenth: Option<u8>, marks: [&[u8]; 2]) {
        let functions = now.all.len() - 1;
        if commit.len() != 40 || marks.iter().any(|m| m.len() != functions.next_multiple_of(4096)) {
            return;
        }
        let entered = (0..functions).filter(|i| marks.iter().any(|m| m[*i] != 0)).map(|i| i + 1);
        let names: Vec<u8> = [0].into_iter().chain(entered).flat_map(|i| now.all[i].0).collect();
        let all = [&now.does(&names).expect("its own names")[..], commit.as_bytes(), &[rounds(tenth)], &names].concat();
        let new = self.0.join(format!("new-{}", std::process::id()));
        fs::create_dir_all(&self.0).unwrap();
        fs::write(&new, &all).unwrap();
        fs::rename(&new, self.0.join(hex(&Sha1::digest(&all)))).unwrap();
        // Branches go back and forth, but nobody goes back far.
        let mut times: Vec<_> = fs::read_dir(&self.0).unwrap().flatten().filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
        times.sort();
        times.iter().rev().skip(20).for_each(|(_, f)| drop(fs::remove_file(f)));
    }
}

/// A folder for the marks of what runs now. It's gone when this is dropped.
pub struct Folder(pub PathBuf);
impl Folder {
    pub fn new(name: &str) -> Folder {
        let all = root().join("target/marks");
        let marks = all.join(format!("{}-{}", name.replace('/', "-"), std::process::id()));
        // Nothing from an earlier run may look like it's from this one, not even if its process had the same number.
        gone(fs::remove_dir_all(&marks));
        // What was stopped couldn't take its own away.
        let dead = |f: &PathBuf| f.to_string_lossy().rsplit('-').next().is_some_and(|p| p.parse::<u32>().is_ok() && !Path::new("/proc").join(p).exists());
        fs::read_dir(&all).into_iter().flatten().flatten().map(|e| e.path()).filter(dead).for_each(|f| drop(fs::remove_dir_all(f)));
        fs::create_dir_all(&marks).unwrap();
        Folder(marks)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The tests of one program that run now.
pub struct Run {
    now: Marked,
    tenth: Option<u8>,
    /// Each with the commit at which it passed, if it would do exactly the same again.
    tests: Vec<(String, Test, Option<String>)>,
    marks: Folder,
}
impl Run {
    /// Without those that would do the same again, unless `every` one has to run. Nothing if the program has no marks.
    pub fn new(passed: &Passed, name: &str, program: &[u8], tests: BTreeSet<String>, tenth: Option<u8>, every: bool) -> Option<Run> {
        let now = Marked::read(program)?;
        let tests = tests.into_iter().filter_map(|t| {
            let its = Test::of(passed, name, &t);
            let known = its.passed(&now, tenth);
            if known.iter().any(|k| k.enough) && !every {
                return None;
            }
            its.forget(&known);
            let commit = known.into_iter().find(|k| k.enough).map(|k| k.commit);
            Some((t, its, commit))
        }).collect();
        Some(Run { now, tenth, tests, marks: Folder::new(name) })
    }
    pub fn count(&self) -> usize {
        self.tests.len()
    }
    pub fn words(&self) -> Vec<String> {
        [format!("--marks={}", self.marks.0.display()), "--exact".into()].into_iter().chain(self.tests.iter().map(|t| t.0.clone())).collect()
    }
    /// Remembers what passed, and says which tests failed that would have been skipped.
    pub fn over(self) -> Vec<String> {
        let commit = git(&root(), &["rev-parse", "HEAD"]).unwrap_or_default();
        let of = |name: &str| fs::read(self.marks.0.join(name)).ok();
        let runner = of("the runner").unwrap_or_default();
        self.tests.iter().filter_map(|(name, its, known)| match of(&format!("{name}.ok")) {
            Some(marks) => {
                its.add(&self.now, &commit, self.tenth, [&marks, &runner]);
                None
            }
            // It didn't even start.
            None if of(name).is_none() => None,
            None => known.as_ref().map(|commit| format!(
                "THE MARKS ARE WRONG about {name}: it fails, but `./os check` would have skipped it, because every function that it enters is as it was when it passed. \
                 What it depends on and they don't see is in `git diff {commit}`, or it doesn't always do the same. Solve that before anything else: until then, checks can miss mistakes."
            )),
        }).collect()
    }
}
/// What isn't there any more can't be believed. Something else than that it never was has to stop us.
fn gone(removed: std::io::Result<()>) {
    assert!(removed.as_ref().err().is_none_or(|e| e.kind() == std::io::ErrorKind::NotFound), "{removed:?}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        check::{self, nice, usual, Program},
        lang,
        passed::each,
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
        /// Others run at the same time.
        name: String,
        dir: PathBuf,
        passed: Passed,
    }
    impl Try {
        fn new(name: &str) -> Try {
            let dir = std::env::temp_dir().join(format!("fos-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Try { name: name.into(), passed: Passed(dir.join("passed")), dir }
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
        /// Runs all, and says what it finds wrong.
        fn run(&self, program: &Path, names: BTreeSet<String>) -> Vec<String> {
            self.run_tenth(program, names, None)
        }
        fn run_tenth(&self, program: &Path, names: BTreeSet<String>, tenth: Option<u8>) -> Vec<String> {
            let run = Run::new(&self.passed, &self.name, &fs::read(program).unwrap(), names, tenth, true).unwrap();
            nice(program.to_str().unwrap()).args(run.words()).env_remove(TENTH).envs(tenth.map(|n| (TENTH, n.to_string()))).output().unwrap();
            run.over()
        }
        fn test(&self, name: &str) -> Test {
            Test::of(&self.passed, &self.name, name)
        }
        /// Those that have to run again.
        fn left(&self, now: &Marked) -> BTreeSet<&'static str> {
            names().filter(|t| self.test(t).passed(now, None).is_empty()).collect()
        }
    }
    fn names() -> impl Iterator<Item = &'static str> {
        TESTS.split("fn ").skip(1).map(|t| t.split('(').next().unwrap())
    }

    #[test]
    fn a_test_runs_again_when_something_that_it_enters_changed() {
        let it = Try::new("marks");
        // One that failed never counts, and neither does one that has to panic: that can happen anywhere.
        const ALWAYS: &str = "broken panics";
        let set = |names: &str| -> BTreeSet<String> { names.split_whitespace().chain(ALWAYS.split(' ')).map(String::from).collect() };
        let program = it.build(LIB, TESTS, "one", &[]);
        let whole = fs::read(&program).unwrap();
        let first = Marked::read(&whole).unwrap();
        assert_eq!(it.left(&first).len(), names().count(), "nothing ran yet");
        assert_eq!(it.run(&program, names().map(String::from).collect()), [""; 0]);
        let left = |lib: &str, tests: &str, file: &str| -> BTreeSet<String> {
            let now = Marked::read(&fs::read(it.build(lib, tests, file, &[])).unwrap()).unwrap();
            it.left(&now).into_iter().map(String::from).collect()
        };
        assert_eq!(left(LIB, TESTS, "one"), set(""));
        let changes = [
            // Through a table, and only for whom it leads there.
            ("u32 { 6 }", "u32 { 7 }", "cube"),
            ("[&Cube, &Ball]", "[&Ball, &Cube]", "cube ball"),
            // Data that data leads to.
            ("\"two\"", "\"three\"", "name"),
            ("(3, &FIRST)", "(4, &FIRST)", "who"),
            ("u32 { 1 }\n        pub static FIRST", "u32 { 2 }\n        pub static FIRST", "who"),
            ("fn() -> u32 = first", "fn() -> u32 = count", "who"),
            // A panic is told its line like this, and only that doesn't count.
            ("plus(x, 10)", "plus(x, 11)", "plus"),
            // Put in place where it's called.
            ("x + 1", "x + 2", "small"),
            // What a static starts as.
            ("AtomicU32::new(5)", "AtomicU32::new(6)", "count count_again"),
            ("x ^ 9", "x ^ 8", "thread forgotten_thread"),
            // Two that were the same, and now one of them isn't.
            ("fn like_b(x: u32) -> u32 { x * 7 + 3 }", "fn like_b(x: u32) -> u32 { x * 7 + 4 }", "like_b"),
            ("x / 5", "x / 6", "same_b"),
            ("|x| x / 2", "|x| x / 4", "halved"),
            ("n != 77", "n != 78", "checked"),
            // Only moved, with other numbers for lines, closures and places in memory.
            ("\n        pub trait Shape", "\n\n\n        pub fn new(l: &mut [u32]) { each(l, &|x| x + 5) }\n        pub trait Shape", ""),
            // Nobody enters it.
            ("pub fn on_a_thread", "pub fn nobody() -> u32 { count() + 7 } #[inline(never)] pub fn on_a_thread", ""),
        ];
        each(&changes, 6, None, |(from, to, which)| {
            assert_eq!(LIB.matches(from).count(), 1, "{from}");
            let changed = left(&LIB.replace(from, to), TESTS, "one");
            // Which of two that are the same is there is up to the compiler, and then the other one's test runs too.
            let more: BTreeSet<String> = if *which == "like_b" { set("like_a like_b") } else { set(which) };
            assert!(changed.is_superset(&set(which)) && changed.is_subset(&more), "{to}: {changed:?}");
        });
        assert_eq!(left(LIB, TESTS, "two"), set("file"));
        // Another test before the others, which has a closure and a static of its own.
        let more = format!("#[test] fn new() {{ static N: u32 = 3; let mut l = [N]; a::each(&mut l, &|x| x + 4); }}\n{TESTS}");
        assert_eq!(left(LIB, &more, "one"), set(""));
        // One that has to panic from now on.
        assert_eq!(left(LIB, &TESTS.replace("#[test] fn cube", "#[test] #[should_panic] fn cube"), "one"), set("cube"));
        // And back again, although others ran meanwhile.
        assert_eq!(left(LIB, TESTS, "one"), set(""));

        // The same program, but what is in this line of its list does something else.
        let other = |line: usize| {
            let list = apart(&whole).1.unwrap();
            let before: usize = list.split_inclusive(|b| *b == b'\n').take(line).map(<[u8]>::len).sum();
            let mut other = whole.clone();
            other[whole.len() - 18 - list.len() + before] ^= 1;
            Marked::read(&other).unwrap()
        };
        // What runs before all functions belongs to every test.
        assert_eq!(it.left(&other(0)).len(), names().count());
        // And so does what the one that starts them enters after that.
        let marks = |at: usize| {
            let mut marks = vec![0; (first.all.len() - 1).next_multiple_of(4096)];
            marks[at] = 1;
            marks
        };
        let its = it.test("made up");
        its.add(&first, COMMIT, None, [&marks(3), &marks(5)]);
        assert_eq!([&first, &other(4), &other(5), &other(6)].map(|now| its.passed(now, None).len()), [1, 0, 1, 0]);

        // What isn't whole is never believed.
        let its = it.test("cube").0;
        let file = fs::read_dir(&its).unwrap().next().unwrap().unwrap().path();
        let good = fs::read(&file).unwrap();
        let flipped = [&good[..30], &[good[30] ^ 1], &good[31..]].concat();
        for bad in [&good[..good.len() - 8], &good[..20], &[], &flipped] {
            fs::write(&file, bad).unwrap();
            assert!(it.left(&first).contains("cube"));
        }
        fs::write(&file, &good).unwrap();
        assert!(!it.left(&first).contains("cube"));
        // Marks that aren't those of this program say nothing.
        it.test("new").add(&first, COMMIT, None, [&[1; 4096], &[0; 100]]);
        assert!(it.test("new").passed(&first, None).is_empty());
        // A program without marks, or with a part of them.
        assert!(Marked::read(&whole[..whole.len() - 1]).is_none() && Marked::read(b"frde marks").is_none());
        fs::remove_dir_all(&it.dir).unwrap();
    }

    /// What rustc made is linked in as it is, and nobody sees what is entered in there.
    #[test]
    fn the_vault_belongs_to_whoever_calls_it() {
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
        let left = |program: &Path| it.left(&Marked::read(&fs::read(program).unwrap()).unwrap()).into_iter().filter(|t| ["ball", "cube"].contains(t)).collect::<Vec<_>>();
        assert_eq!((left(&first), left(&build(&other))), (vec![], vec!["cube"]));
        fs::remove_dir_all(&it.dir).unwrap();
    }

    /// What passed with a tenth of its rounds says nothing about the others, and nothing at all to a landing.
    #[test]
    fn a_tenth_only_counts_for_the_same_tenth() {
        let it = Try::new("marks-tenth");
        let lib = "pub mod rounds { #[inline(never)] pub fn tenth() -> bool { std::env::var(\"TENTH\").is_ok() } }";
        let tests = "#[test] fn long() { a::rounds::tenth(); } #[test] fn plain() {}";
        let build = |lib: &str, tests: &str| it.build(lib, tests, "", &[]);
        let both = || ["long", "plain"].map(String::from).into();
        let enough = |program: &Path| {
            let now = Marked::read(&fs::read(program).unwrap()).unwrap();
            ["long", "plain"].map(|t| [Some(3), Some(4), None].map(|tenth| it.test(t).passed(&now, tenth).iter().filter(|k| k.enough).count()))
        };
        let program = build(lib, tests);
        it.run_tenth(&program, both(), Some(3));
        assert_eq!(enough(&program), [[1, 0, 0], [1, 1, 1]]);
        it.run_tenth(&program, both(), Some(4));
        assert_eq!(enough(&program), [[0, 1, 0], [1, 1, 1]], "when it runs again, no earlier time counts");
        it.run(&program, both());
        assert_eq!(enough(&program), [[1, 1, 1], [1, 1, 1]], "all of them are enough for each");
        // If the one that asks has another name, anyone could have asked.
        let program = build(&lib.replace("tenth()", "part()"), &tests.replace("tenth()", "part()"));
        it.run_tenth(&program, both(), Some(3));
        assert_eq!(enough(&program), [[1, 0, 0], [1, 0, 0]]);
        // One that needs a tenth fails with all rounds, and nobody can say that the marks are why.
        let program = build(lib, &tests.replace("a::rounds::tenth();", "assert!(a::rounds::tenth());"));
        it.run_tenth(&program, both(), Some(3));
        assert_eq!((enough(&program), it.run(&program, both())), ([[1, 0, 0], [1, 1, 1]], vec![]));
        fs::remove_dir_all(&it.dir).unwrap();
    }

    /// A check can be stopped, and a later one can have the number of its process.
    #[test]
    fn what_an_earlier_run_left_is_no_result() {
        let it = Try::new("marks-left");
        let program = it.build("pub fn one() -> u32 { 1 }", "#[test] fn good() {} #[test] fn bad() { assert!(a::one() == 2); }", "", &[]);
        let all = root().join("target/marks");
        let mine = all.join(format!("{}-{}", it.name, std::process::id()));
        fs::create_dir_all(&mine).unwrap();
        let now = Marked::read(&fs::read(&program).unwrap()).unwrap();
        fs::write(mine.join("bad.ok"), vec![1; (now.all.len() - 1).next_multiple_of(4096)]).unwrap();
        let mut other = Command::new("true").spawn().unwrap();
        let (dead, runs) = (all.join(format!("left-{}", other.id())), all.join("left-1"));
        other.wait().unwrap();
        [&dead, &runs].iter().for_each(|f| fs::create_dir_all(f).unwrap());
        assert_eq!(it.run(&program, ["bad", "good"].map(String::from).into()), [""; 0]);
        assert_eq!(["bad", "good"].map(|t| it.test(t).passed(&now, None).len()), [0, 1]);
        assert_eq!([&mine, &dead, &runs].map(|f| f.exists()), [false, false, true], "only those whose process is gone");
        fs::remove_dir(&runs).unwrap();
        // Also when nobody asks how it ended.
        drop(Run::new(&it.passed, &it.name, &fs::read(&program).unwrap(), BTreeSet::new(), None, true).unwrap());
        assert!(!mine.exists());
        fs::remove_dir_all(&it.dir).unwrap();
    }

    /// `two` needs a file, which is no function and so in no list. A landing has to notice what a check can't.
    #[test]
    fn a_landing_runs_all_and_finds_wrong_marks() {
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
        let checks = |path: &Path, every: bool| check::test(&[of(path)], &it.passed, every, &|| None);
        fs::write(&file, "").unwrap();
        assert!(checks(&one, false) && checks(&two, false));
        fs::remove_file(&file).unwrap();
        assert!(checks(&one, true), "all of it passed as it is");
        assert!(checks(&two, false), "nobody sees the file");
        assert!(!checks(&two, true), "`two` was skipped, and that isn't enough to land");
        assert!(!checks(&two, false), "it isn't believed any more");
        fs::write(&file, "").unwrap();
        assert!(checks(&two, true));
        fs::remove_file(&file).unwrap();
        assert!(checks(&two, true), "now all of it passed");
        // Another one is built while this one runs, so nobody knows which one it was.
        fs::write(&file, "").unwrap();
        let three = build(3);
        fs::hard_link(&three, &path).unwrap();
        fs::hard_link(&two, &next).unwrap();
        assert!(!checks(&path, false) && !next.exists());
        let its = Test::of(&it.passed, name, "one");
        assert!(its.passed(&Marked::read(&fs::read(&three).unwrap()).unwrap(), None).is_empty());
        // And it's said.
        let names = || ["one", "two"].map(String::from).into();
        fs::write(&file, "").unwrap();
        assert_eq!(it.run(&one, names()), [""; 0]);
        // It passed in another checkout too, which has something else on top.
        let its = it.test("two").0;
        let known = fs::read(fs::read_dir(&its).unwrap().next().unwrap().unwrap().path()).unwrap();
        let other = [&known[..20], COMMIT.as_bytes(), &known[60..]].concat();
        fs::write(its.join(hex(&Sha1::digest(&other))), other).unwrap();
        fs::remove_file(&file).unwrap();
        let wrong = it.run(&two, names());
        assert!(wrong.len() == 1 && wrong[0].contains("WRONG about two") && wrong[0].contains("git diff"), "{wrong:?}");
        assert_eq!(it.run(&two, names()), [""; 0], "only once");
        fs::remove_dir_all(&it.dir).unwrap();
    }
}
