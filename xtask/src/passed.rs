//! What has passed, so that the same thing isn't tried again, and whose turn it is
//! when many agents want to use the whole computer.
use crate::{land::git, marks::apart, vm::root};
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

/// The exact content of these files, as one name.
pub fn hash(files: &[&Path]) -> String {
    hash_with(files, "")
}

/// The same, with something that isn't in a file.
pub fn hash_with(files: &[&Path], text: &str) -> String {
    let mut all = Sha1::new();
    for f in files {
        // Each by itself first, so that nothing can move from one to the next.
        all.update(Sha1::digest(fs::read(f).unwrap_or_else(|e| panic!("{}: {e}", f.display()))));
    }
    all.update(text);
    hex(&all.finalize())
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The hash of this whole program, and one of only what it does: without the information for
/// debuggers. That also says in which folder it was built, so it's never the same in two checkouts.
pub fn built(program: &Path) -> (String, String) {
    static N: AtomicUsize = AtomicUsize::new(0);
    let to = std::env::temp_dir().join(format!("fos-code-{}-{}", std::process::id(), N.fetch_add(1, Relaxed)));
    // A copy, because someone can build another one meanwhile. And `/proc/self` is someone else to `objcopy`.
    fs::copy(program, &to).unwrap_or_else(|e| panic!("{}: {e}", program.display()));
    let whole = hash(&[&to]);
    // The build id is a hash of everything, also of what is left out here.
    let strip = Command::new("objcopy").args(["--strip-all", "--remove-section=.note.gnu.build-id"]).arg(&to).output();
    // What frde-lang made has nothing to strip but its list of functions. What isn't a program has only itself.
    let code = if strip.expect("run objcopy, from binutils").status.success() { hash(&[&to]) } else { hex(&Sha1::digest(apart(&fs::read(&to).unwrap()).0)) };
    fs::remove_file(&to).unwrap();
    (whole, code)
}

/// What this program does. It's still itself when someone has built another one in its place.
pub fn ours() -> String {
    built("/proc/self/exe".as_ref()).1
}

/// Whether everything is tried again, whatever has passed, to see that nothing is skipped that fails.
pub static ALL: AtomicBool = AtomicBool::new(false);

/// What passed, each with the hash of all that decides whether it does.
pub struct Passed(pub PathBuf);
impl Passed {
    #[cfg(test)]
    pub fn at(folder: PathBuf) -> Passed {
        Passed(folder)
    }
    /// For all checkouts on this computer whose checks are exactly the same. A branch that
    /// changes how things are checked can't say for the others that something passed.
    pub fn shared() -> Passed {
        let checks = [include_str!("check.rs"), include_str!("e2e.rs"), include_str!("lang.rs"), include_str!("marks.rs"), include_str!("passed.rs"), include_str!("rules.rs"), include_str!("vm.rs")];
        let all: Vec<u8> = checks.iter().flat_map(Sha1::digest).collect();
        Passed(shared().join("frde-os-passed").join(hex(&Sha1::digest(all))))
    }
    pub fn has(&self, name: &str, hash: &str) -> bool {
        !ALL.load(Relaxed) && self.file(name, hash).is_file()
    }
    pub fn add(&self, name: &str, hash: &str) {
        fs::create_dir_all(&self.0).unwrap();
        fs::write(self.file(name, hash), "").unwrap();
    }
    /// It runs again. If it fails now, an earlier pass of the same thing says nothing either.
    pub fn remove(&self, name: &str, hash: &str) {
        let _ = fs::remove_file(self.file(name, hash));
    }
    fn file(&self, name: &str, hash: &str) -> PathBuf {
        self.0.join(format!("{name}-{hash}"))
    }
}

/// The folder that all checkouts on this computer have together.
fn shared() -> PathBuf {
    git(&root(), &["rev-parse", "--path-format=absolute", "--git-common-dir"]).expect("a git repo").into()
}

/// The right to use the whole computer for something. It's over when this is dropped,
/// or this program ends in any way.
pub struct Turn {
    file: File,
    /// Locked by a landing while it waits, so that whoever has the turn can see that.
    first: File,
    what: String,
    landing: bool,
}

/// Wait until no other checkout on this computer does the same. A landing goes before
/// what doesn't land, because everything else that lands waits for it.
#[must_use]
pub fn turn(what: &str, landing: bool) -> Turn {
    turn_at(&shared().join(format!("frde-os-{what}.lock")), what, landing)
}

/// All files of this checkout, as one name. Not what is made from them.
pub fn here() -> String {
    let list = git(&root(), &["ls-files", "-z", "--cached", "--others", "--exclude-standard"]).expect("a git repo");
    let files: Vec<PathBuf> = list.split_terminator('\0').map(|f| root().join(f)).filter(|f| f.is_file()).collect();
    hash_with(&files.iter().map(PathBuf::as_path).collect::<Vec<_>>(), &list)
}

/// Remember that with these files, everything was built and fine. It's next to what was built, so that both go away together.
pub fn is_fine(here: &str) {
    fs::write(fine(), here).unwrap();
}
fn fine() -> PathBuf {
    root().join("target/fine")
}

/// The right to use the whole computer for building. What builds side by side in one checkout has it together, until the
/// last of it is done. There is none, and nothing to wait for, if nothing changed since all was fine: then only the
/// system and the test programs are compiled again, to see that they're the same.
///
/// Nobody may ask for this who has a turn that others wait for while they have this one, such as the one for tests.
#[must_use]
pub fn to_build(landing: bool) -> Option<Arc<Turn>> {
    to_build_at(&fine(), &here(), &shared().join("frde-os-build.lock"), landing)
}

fn to_build_at(fine: &Path, here: &str, lock: &Path, landing: bool) -> Option<Arc<Turn>> {
    if fs::read_to_string(fine).is_ok_and(|f| f == here) {
        return None;
    }
    // What is there won't be from those files any more.
    let _ = fs::remove_file(fine);
    Some(Arc::new(turn_at(lock, "build", landing)))
}

fn turn_at(path: &Path, what: &str, landing: bool) -> Turn {
    let open = |path: &Path| File::create(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let turn = Turn { file: open(path), first: open(&path.with_extension("first.lock")), what: what.into(), landing };
    turn.take();
    turn
}

impl Turn {
    fn take(&self) {
        if !self.wanted() && free(self.file.try_lock()) {
            return;
        }
        println!("waiting for another checkout to finish: {}", self.what);
        let since = Instant::now();
        self.wait();
        println!("our turn after {} s: {}", since.elapsed().as_secs(), self.what);
    }

    fn wait(&self) {
        if self.landing {
            self.first.lock().unwrap();
            self.file.lock().unwrap();
            self.first.unlock().unwrap();
            return;
        }
        loop {
            // Until no landing waits.
            self.first.lock_shared().unwrap();
            self.first.unlock().unwrap();
            self.file.lock().unwrap();
            if !self.wanted() {
                return;
            }
            self.file.unlock().unwrap();
        }
    }

    /// Whether a landing waits for this, and we aren't one.
    fn wanted(&self) -> bool {
        // Shared, so that two who look at once don't take each other for a landing.
        let wanted = !self.landing && !free(self.first.try_lock_shared());
        if !wanted && !self.landing {
            self.first.unlock().unwrap();
        }
        wanted
    }

    /// Let a landing that waits go first, and then go on.
    fn give_way(&self) {
        if self.wanted() {
            self.file.unlock().unwrap();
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

/// Do all of these, `many` at a time, and give what came of each, in the same order.
/// Nothing new starts while a landing waits for our turn: it goes first.
pub fn each<T: Sync, R: Send>(all: &[T], many: usize, turn: Option<&Turn>, work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let mut done = vec![];
    while next.load(Relaxed) < all.len() {
        turn.inspect(|t| t.give_way());
        let some = || {
            let mut some = vec![];
            // One at least, or landings that keep coming would stop us forever.
            while some.is_empty() || !turn.is_some_and(Turn::wanted) {
                let n = next.fetch_add(1, Relaxed);
                let Some(one) = all.get(n) else { break };
                some.push((n, work(one)));
            }
            some
        };
        thread::scope(|s| {
            let workers: Vec<_> = (0..many).map(|_| s.spawn(some)).collect();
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
        // Another checkout is at something else meanwhile.
        passed.add("t", "other");
        passed.remove("t", &first);
        passed.remove("u", &first);
        assert!(!passed.has("t", &first), "it failed later");
        assert!(passed.has("t", "other"));
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Only what a program does counts, and not where it was built or what a debugger is told.
    #[test]
    fn the_same_code_is_the_same() {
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
        assert_eq!(ours(), code(&std::env::current_exe().unwrap()), "and not of whoever looks at it");
        // Something else than a program is compared as it is.
        assert_ne!(code(&dir.join("one/a.rs")), code(&dir.join("three/a.rs")));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn one_at_a_time() {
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

    /// The scripts that people and agents start by hand wait for the same turns, and also let a landing go first.
    #[test]
    fn scripts_take_turns_too() {
        let dir = std::env::temp_dir().join(format!("fos-script-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "--quiet"]).unwrap();
        let path = dir.join(".git/frde-os-test.lock");
        let script = |then: &str| {
            let mut c = Command::new("sh");
            c.current_dir(&dir).env_remove("TURN").stderr(std::process::Stdio::null());
            c.arg("-c").arg(format!(". {}; turn test; {then}", root().join("frde-lang/turn.sh").display()));
            c
        };
        let there = |name: &str| dir.join(name).exists();
        let until = |done: &dyn Fn() -> bool| {
            let start = Instant::now();
            while !done() {
                assert!(start.elapsed() < crate::vm::STUCK, "stuck");
                thread::sleep(Duration::from_millis(5));
            }
        };
        let mine = turn_at(&path, "test", false);
        assert!(script("true").env("TURN", "taken").status().unwrap().success(), "whoever started it has the turn");
        let mut waits = script("touch ran").stderr(std::process::Stdio::piped()).spawn().unwrap();
        // It's in line before the landing.
        let mut says = [0; 7];
        std::io::Read::read_exact(waits.stderr.as_mut().unwrap(), &mut says).unwrap();
        assert_eq!(&says, b"waiting");
        thread::sleep(Duration::from_millis(100));
        assert!(!there("ran"), "both had the turn");
        thread::scope(|s| {
            s.spawn(|| {
                let _turn = turn_at(&path, "test", true);
                thread::sleep(Duration::from_millis(100));
                assert!(!there("ran"), "a landing goes first");
            });
            until(&|| mine.wanted());
            drop(mine);
        });
        assert!(waits.wait().unwrap().success() && there("ran"));
        // The other way round, until it says that it's over, also if something that it started goes on.
        let mut has = script("(until [ -e end ]; do sleep 0.01; done) & touch has; until [ -e go ]; do sleep 0.01; done; turn_over; wait").spawn().unwrap();
        until(&|| there("has"));
        assert!(!free(File::open(&path).unwrap().try_lock()), "it has the turn");
        fs::write(dir.join("go"), "").unwrap();
        until(&|| free(File::open(&path).unwrap().try_lock()));
        assert!(has.try_wait().unwrap().is_none());
        fs::write(dir.join("end"), "").unwrap();
        assert!(has.wait().unwrap().success());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// The parts of one check build side by side. They have one turn together, so none of them waits for another.
    #[test]
    fn building_is_one_turn_for_all_parts() {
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
        // Where nothing changed since all was fine, nobody waits, also not for one who has the turn.
        let other = turn_at(&lock, "build", true);
        fs::write(&fine, "same").unwrap();
        assert!(to_build_at(&fine, "same", &lock, false).is_none());
        // After anything else was built there, it isn't the same any more.
        drop(other);
        assert!(to_build_at(&fine, "changed", &lock, false).is_some());
        assert!(to_build_at(&fine, "same", &lock, false).is_some());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// It goes before those who waited longer, and between two things of whoever has the turn.
    #[test]
    fn a_landing_goes_first() {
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
                        // What had started is over, and nothing new starts.
                        assert_eq!(running.load(Relaxed), 0);
                        say("landing".into());
                        thread::sleep(Duration::from_millis(50));
                        assert_eq!(running.load(Relaxed), 0);
                    });
                }
                if *n < 2 {
                    until(&|| mine.wanted());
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
