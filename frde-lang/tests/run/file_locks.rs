//! Who has the lock of a file.
use std::{fs::{self, File, TryLockError}, io::Write};
fn locks() {
    let at = std::env::temp_dir().join(format!("frde-lock-{}", std::process::id()));
    File::create(&at).unwrap().write_all(b"x").unwrap();
    let (a, b) = (File::open(&at).unwrap(), File::open(&at).unwrap());
    let busy = |r: std::result::Result<(), TryLockError>| matches!(r, Err(TryLockError::WouldBlock));
    a.lock().unwrap();
    println!("{} {}", busy(b.try_lock()), busy(b.try_lock_shared()));
    a.unlock().unwrap();
    a.lock_shared().unwrap();
    println!("{} {}", busy(b.try_lock_shared()), busy(b.try_lock()));
    drop(a);
    println!("{}", busy(b.try_lock()));
    fs::remove_file(&at).unwrap();
}

fn main() { locks(); }
