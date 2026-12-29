//! Which tests a change can't reach. A test program that was compiled with `--marks` says what each of its functions
//! does, as a number, and which of them each test enters. If all of those still have the number that they had when the
//! test passed, it would do exactly the same again. `frde-lang/src/marks.rs` says what is in such a number.
//!
//! In doubt, a test runs: whatever is missing, damaged or not understood here is as if it never passed.
use sha1::{Digest, Sha1};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

type Name = [u8; 8];
/// The functions of a program, in the order of their marks: a hash of what each is called, and the number of what it does.
/// The first is what comes before all of them.
pub struct Marked {
    all: Vec<(Name, String)>,
    at: HashMap<Name, usize>,
}
impl Marked {
    /// Nothing if it wasn't compiled with marks.
    pub fn read(program: &[u8]) -> Option<Marked> {
        let list = program.strip_suffix(b"frde marks")?;
        let (list, size) = list.split_last_chunk::<8>()?;
        let list = &list[list.len().checked_sub(u64::from_le_bytes(*size) as usize)?..];
        let all: Vec<_> = std::str::from_utf8(list).ok()?.lines().map(|l| {
            let (number, name) = l.split_once(' ')?;
            Some((Sha1::digest(name)[..8].try_into().unwrap(), number.to_string()))
        }).collect::<Option<_>>()?;
        let at: HashMap<_, _> = all.iter().enumerate().map(|(i, (name, _))| (*name, i)).collect();
        // Which of two with one name was entered, nobody could say.
        (at.len() == all.len()).then_some(Marked { all, at })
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

/// What a test entered each time when it passed. Each file is for one time: what all of these functions did, and their
/// names. It's called after its content, so that one that is damaged or was only written in part is never believed.
pub struct Test(PathBuf);
impl Test {
    pub fn at(folder: &Path, program: &str, test: &str) -> Test {
        Test(folder.join("tests").join(hex(&Sha1::digest(format!("{program} {test}")))))
    }
    /// The times when it did exactly what it does in this program.
    fn same(&self, now: &Marked) -> Vec<PathBuf> {
        let times = fs::read_dir(&self.0).into_iter().flatten().flatten().map(|e| e.path());
        times.filter(|f| {
            let all = fs::read(f).unwrap_or_default();
            let whole = f.file_name().is_some_and(|n| *n == *hex(&Sha1::digest(&all)));
            whole && all.split_first_chunk::<20>().is_some_and(|(did, names)| !names.is_empty() && now.does(names) == Some(*did))
        }).collect()
    }
    pub fn passed(&self, now: &Marked) -> bool {
        !self.same(now).is_empty()
    }
    /// It runs again, so that it passed says nothing any more.
    pub fn forget(&self, now: &Marked) {
        self.same(now).iter().for_each(|f| drop(fs::remove_file(f)));
    }
    /// It passed, and these are the marks of its process and of the one that started it.
    pub fn add(&self, now: &Marked, marks: [&[u8]; 2]) {
        let functions = now.all.len() - 1;
        if marks.iter().any(|m| m.len() != functions.next_multiple_of(4096)) {
            return;
        }
        let entered = (0..functions).filter(|i| marks.iter().any(|m| m[*i] != 0)).map(|i| i + 1);
        let names: Vec<u8> = [0].into_iter().chain(entered).flat_map(|i| now.all[i].0).collect();
        let all = [&now.does(&names).expect("its own names")[..], &names].concat();
        let new = self.0.join(format!("new-{}", std::process::id()));
        fs::create_dir_all(&self.0).and_then(|()| fs::write(&new, &all)).and_then(|()| fs::rename(&new, self.0.join(hex(&Sha1::digest(&all))))).unwrap_or_else(|e| panic!("{}: {e}", self.0.display()));
        // Branches go back and forth, but nobody goes back far.
        let mut times: Vec<_> = fs::read_dir(&self.0).unwrap().flatten().filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
        times.sort();
        times.iter().rev().skip(KEPT).for_each(|(_, f)| drop(fs::remove_file(f)));
    }
}
const KEPT: usize = 20;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{check::nice, lang, passed::each};
    use std::{
        collections::BTreeSet,
        sync::atomic::{AtomicUsize, Ordering::Relaxed},
    };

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
        #[test] fn like_a() { assert!(a::like_a(1) > 0); }
        #[test] fn like_b() { assert!(a::like_b(1) > 0); }
        #[test] fn same_a() { assert!(a::a::same(9) < 9); }
        #[test] fn same_b() { assert!(a::b::same(9) < 9); }
        #[test] fn doubled() { let mut l = [1, 2]; a::doubled(&mut l); assert!(l[0] > 0); }
        #[test] fn halved() { let mut l = [8, 2]; a::halved(&mut l); assert!(l[0] > 0); }
        #[test] fn checked() { assert!(a::checked(&[1, 2], 1) > 0); }
        #[test] fn who() { assert!(a::who() > 0); }
        #[test] fn broken() { assert!(a::first() == 0); }
        #[test] #[should_panic] fn panics() { a::checked(&[1], 1); }";

    struct Try {
        dir: PathBuf,
    }
    impl Try {
        fn build(&self, lib: &str, tests: &str, file: &str) -> Vec<u8> {
            static N: AtomicUsize = AtomicUsize::new(0);
            let dir = self.dir.join(N.fetch_add(1, Relaxed).to_string());
            fs::create_dir(&dir).unwrap();
            for (f, text) in [("lib.frde", lib), ("t.frde", tests), ("file.txt", file)] {
                fs::write(dir.join(f), text).unwrap();
            }
            let out = lang::compiler().unwrap().current_dir(&dir).args(["a=lib.frde", "t=t.frde:test:a", "--marks", "-o", "program"]).output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            fs::read(dir.join("program")).unwrap()
        }
        /// Runs what is there now, and remembers what passed.
        fn run(&self, now: &Marked) {
            let marks = self.dir.join("marks");
            let _ = fs::remove_dir_all(&marks);
            fs::create_dir(&marks).unwrap();
            nice(self.dir.join("0/program").to_str().unwrap()).env("FRDE_MARKS", &marks).output().unwrap();
            for t in names() {
                if let Ok(its) = fs::read(marks.join(format!("{t}.ok"))) {
                    self.test(t).add(now, [&its, &fs::read(marks.join("the runner")).unwrap()]);
                }
            }
        }
        fn test(&self, name: &str) -> Test {
            Test::at(&self.dir.join("passed"), "t.frde", name)
        }
        /// Those that have to run again.
        fn left(&self, now: &Marked) -> BTreeSet<&'static str> {
            names().filter(|t| !self.test(t).passed(now)).collect()
        }
    }
    fn names() -> impl Iterator<Item = &'static str> {
        TESTS.split("fn ").skip(1).map(|t| t.split('(').next().unwrap())
    }

    #[test]
    fn a_test_runs_again_when_something_that_it_enters_changed() {
        let it = Try { dir: std::env::temp_dir().join(format!("fos-marks-{}", std::process::id())) };
        let _ = fs::remove_dir_all(&it.dir);
        fs::create_dir_all(&it.dir).unwrap();
        // One that failed never counts, and neither does one that has to panic: that can happen anywhere.
        const ALWAYS: &str = "broken panics";
        let set = |names: &str| -> BTreeSet<String> { names.split_whitespace().chain(ALWAYS.split(' ')).map(String::from).collect() };
        let first = Marked::read(&it.build(LIB, TESTS, "one")).unwrap();
        assert_eq!(it.left(&first).len(), names().count(), "nothing ran yet");
        it.run(&first);
        let left = |lib: &str, tests: &str, file: &str| -> BTreeSet<String> {
            let now = Marked::read(&it.build(lib, tests, file)).unwrap();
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
        it.test("new").add(&first, [&[1; 4096], &[0; 100]]);
        assert!(!it.test("new").passed(&first));
        // It runs again and is stopped, so nobody knows how it ended.
        it.test("cube").forget(&first);
        assert_eq!(left(LIB, TESTS, "one"), set("cube"));
        // A program without marks, or with a part of them.
        let whole = it.build(LIB, TESTS, "one");
        assert!(Marked::read(&whole[..whole.len() - 1]).is_none() && Marked::read(b"frde marks").is_none());
        fs::remove_dir_all(&it.dir).unwrap();
    }
}
