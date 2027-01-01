use crate::{land::{git, Res}, marks::apart, steps, vm::root};
use sha1::{Digest, Sha1};
use std::{
    fs::{self, File, TryLockError},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
        Arc,
    },
    thread,
    time::Instant,
};

pub fn hash(files: &[&Path]) -> String {
    hash_with(files, "")
}

pub fn hash_with(files: &[&Path], text: &str) -> String {
    let mut all = Sha1::new();
    for f in files {
        let fixed_length_so_nothing_moves_to_the_next = Sha1::digest(fs::read(f).unwrap_or_else(|e| panic!("{}: {e}", f.display())));
        all.update(fixed_length_so_nothing_moves_to_the_next);
    }
    all.update(text);
    hex(&all.finalize())
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

type HashOfAll = String;
type HashOfWhatItDoes = String;

pub fn built(program: &Path) -> (HashOfAll, HashOfWhatItDoes) {
    static N: AtomicUsize = AtomicUsize::new(0);
    let to = std::env::temp_dir().join(format!("fos-code-{}-{}", std::process::id(), N.fetch_add(1, Relaxed)));
    // WHY: someone can build another one meanwhile, and `/proc/self` is someone else to `objcopy`.
    fs::copy(program, &to).unwrap_or_else(|e| panic!("{}: {e}", program.display()));
    let whole = hash(&[&to]);
    // WHY: the build id is a hash of everything, also of what is left out here.
    let strip = Command::new("objcopy").args(["--strip-all", "--remove-section=.note.gnu.build-id"]).arg(&to).output();
    let without_the_list_of_functions_that_frde_lang_adds = || hex(&Sha1::digest(apart(&fs::read(&to).unwrap()).0));
    let code = if strip.expect("run objcopy, from binutils").status.success() { hash(&[&to]) } else { without_the_list_of_functions_that_frde_lang_adds() };
    fs::remove_file(&to).unwrap();
    (whole, code)
}

pub fn hash_of_what_this_program_does() -> HashOfWhatItDoes {
    const ALSO_AFTER_SOMEONE_REPLACED_IT: &str = "/proc/self/exe";
    built(ALSO_AFTER_SOMEONE_REPLACED_IT.as_ref()).1
}

pub static TRY_ALL_AGAIN: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, PartialEq)]
pub enum HowMuch {
    ATenthOfTheRounds,
    WhatCouldDoSomethingElse,
    Everything,
}
impl HowMuch {
    pub fn of(landing: bool) -> HowMuch {
        match (TRY_ALL_AGAIN.load(Relaxed), landing) {
            (true, _) => HowMuch::Everything,
            (_, true) => HowMuch::WhatCouldDoSomethingElse,
            _ => HowMuch::ATenthOfTheRounds,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Results {
    Tests,
    Rules,
    Boots,
}
type NameAndText = (&'static str, &'static str);
const DECIDE_ABOUT_TESTS: [NameAndText; 4] = [("check", include_str!("check.rs")), ("lang", include_str!("lang.rs")), ("marks", include_str!("marks.rs")), ("passed", include_str!("passed.rs"))];
const DECIDES_ABOUT_RULES_TOO: NameAndText = ("rules", include_str!("rules.rs"));
const DECIDE_ABOUT_BOOTS_TOO: [NameAndText; 2] = [("e2e", include_str!("e2e.rs")), ("vm", include_str!("vm.rs"))];
impl Results {
    fn decided_by(self) -> Vec<NameAndText> {
        let more: &[NameAndText] = match self {
            Results::Tests => &[],
            Results::Rules => &[DECIDES_ABOUT_RULES_TOO],
            Results::Boots => &DECIDE_ABOUT_BOOTS_TOO,
        };
        [&DECIDE_ABOUT_TESTS, more].concat()
    }
}
fn name_for_all_that_decide_the_same(files: &[NameAndText]) -> String {
    hex(&Sha1::digest(files.iter().flat_map(|(name, text)| [Sha1::digest(name), Sha1::digest(text)]).flatten().collect::<Vec<u8>>()))
}

pub struct Passed(pub PathBuf);

impl Passed {
    #[cfg(test)]
    pub fn at(folder: PathBuf) -> Passed {
        Passed(folder)
    }
    pub fn shared_by_checkouts_that_decide_the_same_about(results: Results) -> Passed {
        Passed(folder_of_all_checkouts().join("frde-os-passed").join(name_for_all_that_decide_the_same(&results.decided_by())))
    }
    pub fn has(&self, name: &str, hash_of_all_that_decides: &str) -> bool {
        !TRY_ALL_AGAIN.load(Relaxed) && self.file(name, hash_of_all_that_decides).is_file()
    }
    pub fn add(&self, name: &str, hash: &str) {
        fs::create_dir_all(&self.0).unwrap();
        fs::write(self.file(name, hash), "").unwrap();
    }
    pub fn forget_as_it_runs_again(&self, name: &str, hash: &str) {
        let _ = fs::remove_file(self.file(name, hash));
    }
    pub fn run_unless_it_passed(&self, name: &str, hash: &str, run: impl FnOnce() -> Res<()>) -> Res<()> {
        if self.has(name, hash) {
            return Ok(());
        }
        self.run_anyway(name, hash, run)
    }
    fn run_anyway(&self, name: &str, hash: &str, run: impl FnOnce() -> Res<()>) -> Res<()> {
        self.forget_as_it_runs_again(name, hash);
        run()?;
        self.add(name, hash);
        Ok(())
    }
    fn file(&self, name: &str, hash: &str) -> PathBuf {
        self.0.join(format!("{name}-{hash}"))
    }
}

pub fn folder_of_all_checkouts() -> PathBuf {
    git(&root(), &["rev-parse", "--path-format=absolute", "--git-common-dir"]).expect("a git repo").into()
}

pub struct Turn {
    locked_until_dropped_or_exit: File,
    locked_while_a_landing_waits: File,
    to_do: String,
    landing: bool,
}

#[must_use]
pub fn turn(what: &str, landing: bool) -> Turn {
    turn_at(&folder_of_all_checkouts().join(format!("frde-os-{what}.lock")), what, landing)
}

pub fn hash_of_all_files_of_this_checkout() -> String {
    let list = git(&root(), &["ls-files", "-z", "--cached", "--others", "--exclude-standard"]).expect("a git repo");
    let files: Vec<PathBuf> = list.split_terminator('\0').map(|f| root().join(f)).filter(|f| f.is_file()).collect();
    hash_with(&files.iter().map(PathBuf::as_path).collect::<Vec<_>>(), &list)
}

pub fn remember_that_all_is_fine_with(files: &str) {
    fs::write(fine_next_to_what_was_built(), files).unwrap();
}
fn fine_next_to_what_was_built() -> PathBuf {
    root().join("target/fine")
}

// WHY: whoever has a turn that others wait for while they have this one, such as the one for tests, would wait here forever.
#[must_use]
pub fn turn_to_build_unless_all_is_fine(landing: bool) -> Option<Arc<Turn>> {
    to_build_at(&fine_next_to_what_was_built(), &hash_of_all_files_of_this_checkout(), &folder_of_all_checkouts().join("frde-os-build.lock"), landing)
}

fn to_build_at(fine: &Path, here: &str, lock: &Path, landing: bool) -> Option<Arc<Turn>> {
    if fs::read_to_string(fine).is_ok_and(|f| f == here) {
        return None;
    }
    let _ = fs::remove_file(fine);
    Some(Arc::new(turn_at(lock, "build", landing)))
}

fn turn_at(path: &Path, what: &str, landing: bool) -> Turn {
    let open = |path: &Path| File::create(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let turn = Turn { locked_until_dropped_or_exit: open(path), locked_while_a_landing_waits: open(&path.with_extension("first.lock")), to_do: what.into(), landing };
    turn.take();
    turn
}

impl Turn {
    fn take(&self) {
        if !self.a_landing_waits() && free(self.locked_until_dropped_or_exit.try_lock()) {
            return;
        }
        println!("waiting for another checkout to finish: {}", self.to_do);
        let step = format!("waiting for another checkout: {}", self.to_do);
        steps::begins(&step);
        let since = Instant::now();
        self.wait();
        steps::ends(&step, true, "");
        println!("our turn after {} s: {}", since.elapsed().as_secs(), self.to_do);
    }

    fn wait(&self) {
        if self.landing {
            self.locked_while_a_landing_waits.lock().unwrap();
            self.locked_until_dropped_or_exit.lock().unwrap();
            self.locked_while_a_landing_waits.unlock().unwrap();
            return;
        }
        loop {
            let until_no_landing_waits = self.locked_while_a_landing_waits.lock_shared();
            until_no_landing_waits.unwrap();
            self.locked_while_a_landing_waits.unlock().unwrap();
            self.locked_until_dropped_or_exit.lock().unwrap();
            if !self.a_landing_waits() {
                return;
            }
            self.locked_until_dropped_or_exit.unlock().unwrap();
        }
    }

    fn a_landing_waits(&self) -> bool {
        if self.landing {
            return false;
        }
        // WHY: shared, so that two who look at once don't take each other for a landing.
        let nobody_waits = free(self.locked_while_a_landing_waits.try_lock_shared());
        if nobody_waits {
            self.locked_while_a_landing_waits.unlock().unwrap();
        }
        !nobody_waits
    }

    fn give_way_to_a_landing(&self) {
        if self.a_landing_waits() {
            self.locked_until_dropped_or_exit.unlock().unwrap();
            self.take();
        }
    }
}

fn free(tried: Result<(), TryLockError>) -> bool {
    match tried {
        Ok(()) => true,
        Err(TryLockError::WouldBlock) => false,
        Err(TryLockError::Error(e)) => panic!("a lock: {e}"),
    }
}

pub fn each<T: Sync, R: Send>(all: &[T], at_a_time: usize, turn: Option<&Turn>, work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let mut done = vec![];
    while next.load(Relaxed) < all.len() {
        turn.inspect(|t| t.give_way_to_a_landing());
        let some = || {
            let mut some = vec![];
            // WHY: one at least, or landings that keep coming would stop us forever.
            while some.is_empty() || !turn.is_some_and(Turn::a_landing_waits) {
                let n = next.fetch_add(1, Relaxed);
                let Some(one) = all.get(n) else { break };
                some.push((n, work(one)));
            }
            some
        };
        thread::scope(|s| {
            let workers: Vec<_> = (0..at_a_time).map(|_| s.spawn(some)).collect();
            done.extend(workers.into_iter().flat_map(|w| w.join().unwrap()));
        });
    }
    done.sort_by_key(|(n, _)| *n);
    done.into_iter().map(|(_, r)| r).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::Mutex, time::Duration};

    #[test]
    fn only_the_very_same_thing_has_passed() {
        let dir = std::env::temp_dir().join(format!("fos-passed-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a"), dir.join("b"));
        let of = |x: &str, y: &str| {
            fs::write(&a, x).unwrap();
            fs::write(&b, y).unwrap();
            hash(&[&a, &b])
        };
        let passed = Passed::at(dir.join("passed"));
        let first = of("12", "3");
        assert!(!passed.has("t", &first));
        passed.add("t", &first);
        assert!(passed.has("t", &of("12", "3")) && !passed.has("u", &first));
        for other in [of("12", "4"), of("1", "23"), of("3", "12"), of("", "")] {
            assert!(!passed.has("t", &other));
        }
        assert_ne!(hash_with(&[&a], "x"), hash_with(&[&a], "y"));
        let of_another_checkout = "other";
        passed.add("t", of_another_checkout);
        passed.forget_as_it_runs_again("t", &first);
        passed.forget_as_it_runs_again("u", &first);
        assert!(!passed.has("t", &first), "it failed later");
        assert!(passed.has("t", of_another_checkout));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_fails_when_all_is_tried_again_has_not_passed_any_more() {
        let passed = Passed::at(std::env::temp_dir().join(format!("fos-again-{}", std::process::id())));
        let ran = AtomicUsize::new(0);
        let run = |result: Res<()>| {
            let before = ran.load(Relaxed);
            let ok = passed.run_unless_it_passed("t", "1", || {
                ran.fetch_add(1, Relaxed);
                assert!(!passed.file("t", "1").exists(), "whoever is stopped now would have passed");
                result
            });
            (ok.is_ok(), ran.load(Relaxed) - before)
        };
        assert_eq!([run(Err("bad".into())), run(Ok(())), run(Err("isn't asked".into()))], [(false, 1), (true, 1), (true, 0)]);
        assert!(passed.run_anyway("t", "1", || Err("bad".into())).is_err());
        assert_eq!(run(Ok(())), (true, 1), "it failed since");
        fs::remove_dir_all(&passed.0).unwrap();
    }

    #[test]
    fn only_what_decides_about_results_makes_them_forgotten() {
        let forgets = |results: Results, changed: &str| {
            let now = results.decided_by();
            let then: Vec<NameAndText> = now.iter().map(|(name, text)| (*name, if *name == changed { "other" } else { text })).collect();
            name_for_all_that_decide_the_same(&now) != name_for_all_that_decide_the_same(&then)
        };
        let who_forgets = |changed: &str| [Results::Tests, Results::Rules, Results::Boots].map(|r| forgets(r, changed));
        for shared in ["check", "lang", "marks", "passed"] {
            assert_eq!(who_forgets(shared), [true; 3], "{shared}");
        }
        assert_eq!([who_forgets("rules"), who_forgets("e2e"), who_forgets("vm")], [[false, true, false], [false, false, true], [false, false, true]]);
    }

    #[test]
    fn the_same_code_is_the_same_wherever_it_was_built() {
        let dir = std::env::temp_dir().join(format!("fos-same-{}", std::process::id()));
        let build = |folder: &str, text: &str| {
            let at = dir.join(folder);
            fs::create_dir_all(&at).unwrap();
            fs::write(at.join("a.rs"), text).unwrap();
            let rustc = std::env::var("RUSTC").unwrap_or("rustc".into());
            assert!(Command::new(rustc).current_dir(&at).args(["-g", "--crate-name=a", "a.rs"]).status().unwrap().success());
            at.join("a")
        };
        let one = build("one", "fn main() { println!(\"{}\", 1) }");
        let same = build("two/deeper", "fn main() { println!(\"{}\", 1) }");
        let other = build("three", "fn main() { println!(\"{}\", 2) }");
        assert_ne!(hash(&[&one]), hash(&[&same]), "then this test shows nothing");
        let code = |program: &Path| built(program).1;
        assert_eq!(code(&one), code(&same));
        assert_ne!(code(&one), code(&other));
        assert_eq!(hash_of_what_this_program_does(), code(&std::env::current_exe().unwrap()), "and not of whoever looks at it");
        assert_ne!(code(&dir.join("one/a.rs")), code(&dir.join("three/a.rs")), "what isn't a program is compared as it is");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_one_at_a_time_has_the_turn() {
        let path = std::env::temp_dir().join(format!("fos-turn-{}", std::process::id()));
        for landing in [false, true] {
            let first = turn_at(&path, "test", !landing);
            let (send, came) = std::sync::mpsc::channel();
            let at = path.clone();
            let second = thread::spawn(move || {
                let _turn = turn_at(&at, "test", landing);
                send.send(()).unwrap();
            });
            assert!(came.recv_timeout(Duration::from_millis(100)).is_err(), "both had the turn");
            drop(first);
            second.join().unwrap();
            came.recv().unwrap();
        }
        fs::remove_file(&path).unwrap();
        fs::remove_file(path.with_extension("first.lock")).unwrap();
    }

    struct TurnsOfScripts {
        dir: PathBuf,
        path: PathBuf,
    }

    impl TurnsOfScripts {
        fn new(name: &str) -> TurnsOfScripts {
            let dir = std::env::temp_dir().join(format!("fos-script-{name}-{}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            git(&dir, &["init", "--quiet"]).unwrap();
            TurnsOfScripts { path: dir.join(".git/frde-os-test.lock"), dir }
        }
        fn script(&self, then: &str) -> Command {
            let mut c = Command::new("sh");
            c.current_dir(&self.dir).env_remove("TURN").stderr(std::process::Stdio::null());
            c.arg("-c").arg(format!(". {}; turn test; {then}", root().join("frde-lang/turn.sh").display()));
            c
        }
        fn there(&self, name: &str) -> bool {
            self.dir.join(name).exists()
        }
    }

    fn until(done: &dyn Fn() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(start.elapsed() < crate::vm::STUCK, "stuck");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn scripts_take_turns_too_and_let_a_landing_go_first() {
        let turns = TurnsOfScripts::new("first");
        let mine = turn_at(&turns.path, "test", false);
        assert!(turns.script("true").env("TURN", "taken").status().unwrap().success(), "whoever started it has the turn");
        let mut waits = turns.script("touch ran").stderr(std::process::Stdio::piped()).spawn().unwrap();
        let mut says = [0; 7];
        std::io::Read::read_exact(waits.stderr.as_mut().unwrap(), &mut says).unwrap();
        assert_eq!(&says, b"waiting", "it has to be in line before the landing");
        thread::sleep(Duration::from_millis(100));
        assert!(!turns.there("ran"), "both had the turn");
        thread::scope(|s| {
            s.spawn(|| {
                let _turn = turn_at(&turns.path, "test", true);
                thread::sleep(Duration::from_millis(100));
                assert!(!turns.there("ran"), "a landing goes first");
            });
            until(&|| mine.a_landing_waits());
            drop(mine);
        });
        assert!(waits.wait().unwrap().success() && turns.there("ran"));
        fs::remove_dir_all(&turns.dir).unwrap();
    }

    #[test]
    fn the_turn_of_a_script_ends_when_it_says_so_and_not_with_what_it_started() {
        let turns = TurnsOfScripts::new("over");
        let mut has = turns.script("(until [ -e end ]; do sleep 0.01; done) & touch has; until [ -e go ]; do sleep 0.01; done; turn_over; wait").spawn().unwrap();
        until(&|| turns.there("has"));
        assert!(!free(File::open(&turns.path).unwrap().try_lock()), "it has the turn");
        fs::write(turns.dir.join("go"), "").unwrap();
        until(&|| free(File::open(&turns.path).unwrap().try_lock()));
        assert!(has.try_wait().unwrap().is_none());
        fs::write(turns.dir.join("end"), "").unwrap();
        assert!(has.wait().unwrap().success());
        fs::remove_dir_all(&turns.dir).unwrap();
    }

    #[test]
    fn what_builds_side_by_side_in_one_checkout_has_one_turn_together() {
        let dir = std::env::temp_dir().join(format!("fos-build-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (fine, lock) = (dir.join("fine"), dir.join("lock"));
        let mine = to_build_at(&fine, "new", &lock, false);
        let parts = [mine.clone(), mine.clone()];
        drop(mine);
        let (send, came) = std::sync::mpsc::channel();
        thread::scope(|s| {
            s.spawn(|| {
                let _turn = to_build_at(&dir.join("other"), "new", &lock, false).unwrap();
                send.send(()).unwrap();
            });
            for part in parts {
                assert!(came.recv_timeout(Duration::from_millis(100)).is_err(), "both had the turn");
                drop(part);
            }
            came.recv().unwrap();
        });
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn who_builds_nothing_new_waits_for_nobody() {
        let dir = std::env::temp_dir().join(format!("fos-fine-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (fine, lock) = (dir.join("fine"), dir.join("lock"));
        let who_has_the_turn = turn_at(&lock, "build", true);
        fs::write(&fine, "same").unwrap();
        assert!(to_build_at(&fine, "same", &lock, false).is_none());
        drop(who_has_the_turn);
        assert!(to_build_at(&fine, "changed", &lock, false).is_some());
        assert!(to_build_at(&fine, "same", &lock, false).is_some(), "something else was built there since");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_landing_goes_first_and_between_two_things_of_who_has_the_turn() {
        let path = std::env::temp_dir().join(format!("fos-first-{}", std::process::id()));
        let said = Mutex::new(vec![]);
        let say = |what: String| said.lock().unwrap().push(what);
        let until = |done: &dyn Fn() -> bool| {
            let start = std::time::Instant::now();
            while !done() {
                assert!(start.elapsed() < crate::vm::STUCK, "stuck after {:?}", said.lock().unwrap());
                thread::sleep(Duration::from_millis(5));
            }
        };
        let running = AtomicUsize::new(0);
        let mine = turn_at(&path, "test", false);
        thread::scope(|s| {
            s.spawn(|| {
                let _turn = turn_at(&path, "test", false);
                say("other".into());
            });
            thread::sleep(Duration::from_millis(100));
            let all = each(&[0, 1, 2, 3, 4, 5], 2, Some(&mine), |n| {
                running.fetch_add(1, Relaxed);
                if *n == 1 {
                    s.spawn(|| {
                        let _turn = turn_at(&path, "test", true);
                        assert_eq!(running.load(Relaxed), 0, "what had started isn't over");
                        say("landing".into());
                        thread::sleep(Duration::from_millis(50));
                        assert_eq!(running.load(Relaxed), 0, "something new started");
                    });
                }
                if *n < 2 {
                    until(&|| mine.a_landing_waits());
                }
                say(n.to_string());
                running.fetch_sub(1, Relaxed);
                n * 10
            });
            assert_eq!(all, [0, 10, 20, 30, 40, 50], "each once, in order");
            drop(mine);
        });
        let said = said.into_inner().unwrap();
        let at = |what: &str| said.iter().position(|s| s == what).unwrap();
        assert_eq!(said.len(), 8, "{said:?}");
        assert!(at("1") < at("landing") && at("landing") < at("5") && at("landing") < at("other"), "{said:?}");
        fs::remove_file(&path).unwrap();
        fs::remove_file(path.with_extension("first.lock")).unwrap();
    }
}
