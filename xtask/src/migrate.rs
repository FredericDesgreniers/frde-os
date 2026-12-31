use fos_harness::{copy_from_an_older_version, is_from_an_older_version};
use frde_db::{BlockDevice, IoError, BLOCK};
use std::{fs::{self, File}, os::unix::{fs::{FileExt, MetadataExt}, net::UnixStream}, path::Path};

pub struct Image(pub File);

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

fn are_names_of_one_file(a: &Path, b: &Path) -> bool {
    let id = |p: &Path| fs::metadata(p).ok().map(|m| (m.dev(), m.ino()));
    id(a).is_some() && id(a) == id(b)
}

pub fn bring_up_to_date_if_old(path: &Path, size: u64) -> Result<(), String> {
    let Ok(only_for_reading) = File::open(path) else { return Ok(()) };
    let mut from = Image(only_for_reading);
    if !is_from_an_older_version(&mut from) {
        return Ok(());
    }
    if UnixStream::connect(path.with_file_name("qmp")).is_ok() {
        return Err("this computer is running already".into());
    }
    let new = path.with_extension("new");
    let file = File::options().read(true).write(true).create(true).truncate(true).open(&new).map_err(|e| e.to_string())?;
    file.set_len(size.max(from.blocks() * BLOCK as u64)).map_err(|e| e.to_string())?;
    let salt = std::time::UNIX_EPOCH.elapsed().map_or(1, |d| d.as_nanos() as u64 | 1);
    copy_from_an_older_version(from, Image(file), salt)?;
    let backup = path.with_file_name("disk-before-the-database.img");
    let an_earlier_try_was_interrupted = are_names_of_one_file(path, &backup);
    if an_earlier_try_was_interrupted {
        fs::remove_file(&backup).map_err(|e| e.to_string())?;
    }
    // WHY: a second name leaves the old disk in place until the new one is, so a whole one is there whenever this stops.
    fs::hard_link(path, &backup).map_err(|e| format!("the old disk can't be kept as {}: {e}", backup.display()))?;
    fs::rename(&new, path).map_err(|e| e.to_string())?;
    println!("Your disk was copied into the new version's own form. The old one is still there: {}", backup.display());
    Ok(())
}

#[cfg(test)]
#[test]
fn an_old_disk_becomes_a_new_one() {
    becomes_a_new_one("oldest", |snapshot, first, raw| {
        let mut bytes = vec![0; 4 << 20];
        for (at, block) in fos_log::old::write(1024, snapshot, first, raw) {
            bytes[at as usize * BLOCK..][..BLOCK].copy_from_slice(&block);
        }
        bytes
    });
    becomes_a_new_one("with history", |snapshot, first, raw| {
        let mut log = fos_log::Log::format_at(fos_sim::disk::SimDisk::new(2048, 1), 1, snapshot, first).unwrap();
        log.append(raw).unwrap();
        let mut disk = log.into_device();
        (0..disk.blocks()).flat_map(|b| disk.block(b)).collect()
    });
}

#[cfg(test)]
fn becomes_a_new_one(kind: &str, write: impl Fn(&[u8], u64, &[Vec<u8>]) -> Vec<u8>) {
    use fos_harness::{Actor, Body, Event, Moment, State};
    let dir = std::env::temp_dir().join(format!("fos-migrate-{}-{kind}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("disk.img");
    let open = || File::options().read(true).write(true).open(&path).unwrap();
    let mut state = State::default();
    let event = |n: u64| {
        let body = Body::FileWritten { path: format!("f{}", n % 7), content: format!("content {n}"), is_an_answer_that_nobody_asked_to_keep: false, of: vec![] };
        Event { at: 1000 * n, by: Actor::User, cause: None, asker: None, screen: 0, body }
    };
    (1..=50).for_each(|n| state.apply(&event(n)));
    let snapshot_with_files_inside = fos_json::to_vec(&state);
    let events: Vec<_> = (51..=90).map(event).collect();
    events.iter().for_each(|e| state.apply(e));
    let raw: Vec<_> = events.iter().map(fos_json::to_vec).collect();
    let mut bytes = write(&snapshot_with_files_inside, 51, &raw);
    let in_one_of_two_copies = (1 << 20) + 100;
    bytes[in_one_of_two_copies] ^= 1;
    fs::write(&path, &bytes).unwrap();

    let leave_what_an_interrupted_try_leaves = || {
        fs::write(dir.join("disk.new"), "half").unwrap();
        fs::hard_link(&path, dir.join("disk-before-the-database.img")).unwrap();
    };
    leave_what_an_interrupted_try_leaves();
    bring_up_to_date_if_old(&path, 64 << 20).unwrap();
    assert!(fs::read(dir.join("disk-before-the-database.img")).unwrap() == bytes, "the old disk was changed");
    let mut rt = fos_sim::open(Image(open()), 100_000, fos_sim::EXTENSIONS).ok().unwrap().0;
    assert_eq!((rt.state().events, &rt.state().files), (91, &state.files));
    assert_eq!(&*rt.past(Moment::Event(60)).unwrap().files["f4"].content, "content 60");
    drop(rt);
    let before = fs::read(&path).unwrap();
    bring_up_to_date_if_old(&path, 64 << 20).unwrap();
    assert!(fs::read(&path).unwrap() == before, "doing it again changed something");
    let put_the_old_disk_back = || fs::write(&path, &bytes[..]).unwrap();
    put_the_old_disk_back();
    assert!(bring_up_to_date_if_old(&path, 64 << 20).unwrap_err().contains("can't be kept"));
    assert!(fs::read(&path).unwrap() == bytes, "the disk that was put back was changed");
    fs::remove_dir_all(&dir).unwrap();
}
