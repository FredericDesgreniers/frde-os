//! Moves a disk from before there was history to today's layout. The old one is
//! kept next to it, and only replaced once the new one is known to be right.
use crate::old_log;
use fos_harness::{read_state, Event, State};
use fos_log::{BlockDevice, IoError, Log, BLOCK};
use std::{fs::{self, File}, os::unix::{fs::FileExt, net::UnixStream}, path::Path};

/// A disk image. Reads and writes go to the file as they are.
struct Image(File);

impl BlockDevice for Image {
    fn blocks(&self) -> u64 {
        self.0.metadata().map_or(0, |m| m.len() / BLOCK as u64)
    }
    fn read(&mut self, block: u64, buf: &mut [u8]) -> Result<(), IoError> {
        self.0.read_exact_at(buf, block * BLOCK as u64).map_err(|_| IoError)
    }
    fn write(&mut self, block: u64, buf: &[u8]) -> Result<(), IoError> {
        self.0.write_all_at(buf, block * BLOCK as u64).map_err(|_| IoError)
    }
    fn flush(&mut self) -> Result<(), IoError> {
        self.0.sync_data().map_err(|_| IoError)
    }
}

/// The old disk is read into memory, so nothing can change it.
pub struct Copy(pub Vec<u8>);

impl BlockDevice for Copy {
    fn blocks(&self) -> u64 {
        (self.0.len() / BLOCK) as u64
    }
    fn read(&mut self, block: u64, buf: &mut [u8]) -> Result<(), IoError> {
        let at = block as usize * BLOCK;
        buf.copy_from_slice(self.0.get(at..at + buf.len()).ok_or(IoError)?);
        Ok(())
    }
    fn write(&mut self, block: u64, buf: &[u8]) -> Result<(), IoError> {
        let at = block as usize * BLOCK;
        self.0.get_mut(at..at + buf.len()).ok_or(IoError)?.copy_from_slice(buf);
        Ok(())
    }
    fn flush(&mut self) -> Result<(), IoError> {
        Ok(())
    }
}

fn is_old(path: &Path) -> bool {
    let Ok(f) = File::open(path) else { return false };
    let half = f.metadata().map_or(0, |m| m.len() / 2);
    // Every area of either copy starts with its name.
    [0, half / 2, half, half + half / 2].iter().any(|at| {
        let mut b = [0; 8];
        f.read_exact_at(&mut b, *at).is_ok() && &b == b"FRDELOG1"
    })
}

fn replay(snapshot: &[u8], events: &[Vec<u8>]) -> Option<State> {
    let mut s = read_state(snapshot)?;
    for raw in events {
        s.apply(&serde_json::from_slice::<Event>(raw).ok()?);
    }
    Some(s)
}

/// Bring the disk up to date if it's an old one.
pub fn migrate(path: &Path, size: u64) -> Result<(), String> {
    if !is_old(path) {
        return Ok(());
    }
    if UnixStream::connect(path.with_file_name("qmp")).is_ok() {
        return Err("this computer is running already".into());
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let old = old_log::read(&mut Copy(bytes)).map_err(|e| format!("the old disk can't be read: {e:?}"))?;
    let state = replay(&old.snapshot, &old.events).ok_or("the old disk holds something unknown")?;
    let first = state.events + 1 - old.events.len() as u64;

    let new = path.with_extension("new");
    let file = File::options().read(true).write(true).create(true).truncate(true).open(&new).map_err(|e| e.to_string())?;
    file.set_len(size).map_err(|e| e.to_string())?;
    let salt = std::time::UNIX_EPOCH.elapsed().map_or(1, |d| d.as_nanos() as u64 | 1);
    let failed = |e| format!("the new disk can't be written: {e:?}");
    let mut log = Log::format_at(Image(file), salt, &old.snapshot, first).map_err(failed)?;
    // The events that are still there become the start of its history.
    for batch in old.events.chunks(200) {
        log.append(batch).map_err(failed)?;
    }
    let again = Log::open(log.into_device()).map_err(|(e, _)| format!("the new disk can't be read: {e:?}"))?;
    let same = replay(&again.snapshot, &again.events).is_some_and(|s| s == state);
    if !same || again.log.next_seq() != state.events + 1 {
        return Err("the new disk isn't the same as the old one".into());
    }
    drop(again);
    let backup = path.with_file_name("disk-before-history.img");
    fs::rename(path, &backup).and_then(|()| fs::rename(&new, path)).map_err(|e| e.to_string())?;
    println!("Your disk now keeps history. The old one is still there: {}", backup.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use fos_harness::{Actor, Body, Moment, Runtime};

    #[test]
    fn an_old_disk_becomes_a_new_one() {
        let dir = std::env::temp_dir().join(format!("fos-migrate-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("disk.img");
        // As the old version left it: a snapshot without files kept apart, and some events.
        let mut state = State::default();
        let event = |n: u64| {
            let body = Body::FileWritten { path: format!("f{}", n % 7), content: format!("content {n}") };
            Event { at: 1000 * n, by: Actor::User, body }
        };
        (1..=50).for_each(|n| state.apply(&event(n)));
        let snapshot = serde_json::to_vec(&state).unwrap();
        let events: Vec<_> = (51..=90).map(event).collect();
        events.iter().for_each(|e| state.apply(e));
        let raw: Vec<_> = events.iter().map(|e| serde_json::to_vec(e).unwrap()).collect();
        let mut old = Copy(vec![0; 4 << 20]);
        old_log::write(&mut old, &snapshot, 51, &raw);
        let mut old = old.0;
        // One copy is damaged, which must not matter.
        old[(1 << 20) + 100] ^= 1;
        fs::write(&path, &old).unwrap();

        migrate(&path, 64 << 20).unwrap();
        assert!(fs::read(dir.join("disk-before-history.img")).unwrap() == old, "the old disk was changed");
        let open = || File::options().read(true).write(true).open(&path).unwrap();
        let mut rt = Runtime::open(Image(open()), 100_000).ok().unwrap().0;
        assert_eq!((rt.state().events, &rt.state().files), (91, &state.files));
        assert_eq!(&*rt.past(Moment::Event(60)).unwrap().files["f4"].content, "content 60");
        // Doing it again changes nothing.
        drop(rt);
        let before = fs::read(&path).unwrap();
        migrate(&path, 64 << 20).unwrap();
        assert!(fs::read(&path).unwrap() == before);
        fs::remove_dir_all(&dir).unwrap();
    }
}
