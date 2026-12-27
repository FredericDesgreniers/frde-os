//! What has passed, so that the same thing isn't tried again, and whose turn it is
//! when many agents want to use the whole computer.
use crate::{land::git, vm::root};
use sha1::{Digest, Sha1};
use std::{
    fs::{self, File, TryLockError},
    path::{Path, PathBuf},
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
    all.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// For each thing that passed, the hash of all that decides whether it does.
/// Only the last one, so a change that is taken back needs nothing new.
pub struct Passed(PathBuf);
impl Passed {
    pub fn at(folder: PathBuf) -> Passed {
        Passed(folder)
    }
    pub fn has(&self, name: &str, hash: &str) -> bool {
        fs::read_to_string(self.0.join(name)).is_ok_and(|h| h == hash)
    }
    pub fn add(&self, name: &str, hash: &str) {
        fs::create_dir_all(&self.0).unwrap();
        fs::write(self.0.join(name), hash).unwrap();
    }
    /// It runs again. If it fails now, an earlier pass of the same thing says nothing either.
    pub fn remove(&self, name: &str) {
        let _ = fs::remove_file(self.0.join(name));
    }
}

/// Wait until no other checkout on this computer does the same. It's over when
/// the result is dropped, or this program ends in any way.
#[must_use]
pub fn turn(what: &str) -> File {
    let shared = git(&root(), &["rev-parse", "--path-format=absolute", "--git-common-dir"]).expect("a git repo");
    turn_at(&Path::new(&shared).join(format!("frde-os-{what}.lock")), what)
}

fn turn_at(path: &Path, what: &str) -> File {
    let file = File::create(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    match file.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            println!("waiting for another checkout to finish: {what}");
            file.lock().unwrap();
        }
        Err(TryLockError::Error(e)) => panic!("{}: {e}", path.display()),
    }
    file
}

#[cfg(test)]
mod tests {
    use super::*;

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
        passed.remove("t");
        passed.remove("u");
        assert!(!passed.has("t", &first), "it failed later");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn one_at_a_time() {
        let path = std::env::temp_dir().join(format!("fos-turn-{}", std::process::id()));
        let first = turn_at(&path, "test");
        let (send, came) = std::sync::mpsc::channel();
        let at = path.clone();
        let second = std::thread::spawn(move || {
            let _turn = turn_at(&at, "test");
            send.send(()).unwrap();
        });
        assert!(came.recv_timeout(std::time::Duration::from_millis(100)).is_err(), "both had the turn");
        drop(first);
        second.join().unwrap();
        came.recv().unwrap();
        fs::remove_file(&path).unwrap();
    }
}
