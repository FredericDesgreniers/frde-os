// What a program reads and writes, and what goes wrong there.
use std::io::{Read, Write};
fn main() {
    println!("{}", std::env::args().count());
    println!("{:?}", std::env::var("NO_SUCH_THING_HERE"));
    let p = format!("/tmp/frde-files-{}", std::process::id());
    let mut f = std::fs::File::create(&p).unwrap();
    for i in 0..20000 { writeln!(f, "line {i}").unwrap(); }
    drop(f);
    let s = std::fs::read_to_string(&p).unwrap();
    println!("{} {:?}", s.len(), s.lines().last());
    let mut f = std::fs::File::open(&p).unwrap();
    let mut b = [0u8; 11];
    f.read_exact(&mut b).unwrap();
    println!("{:?}", std::str::from_utf8(&b));
    std::fs::write(&p, [255u8, 254]).unwrap();
    println!("{:?} {}", std::fs::read(&p).unwrap(), std::fs::read_to_string(&p).unwrap_err());
    let mut f = std::fs::File::open(&p).unwrap();
    println!("{}", f.read_exact(&mut b).unwrap_err());
    use std::os::unix::fs::PermissionsExt;
    #[cfg(unix)]
    println!("{}", std::env::temp_dir().is_dir());
    std::fs::set_permissions(&p, PermissionsExt::from_mode(0o400)).unwrap();
    println!("{:?}", std::fs::write(&p, "no").is_err());
    std::fs::set_permissions(&p, PermissionsExt::from_mode(0o600)).unwrap();
    // At places of its own, also through another handle, and with a hole.
    use std::os::unix::fs::{FileExt, MetadataExt};
    let f = std::fs::File::options().read(true).write(true).create(true).truncate(true).open(&p).unwrap();
    f.set_len(1 << 20).unwrap();
    f.write_all_at(b"far away", 700_000).unwrap();
    let other = f.try_clone().unwrap();
    drop(f);
    other.read_exact_at(&mut b, 699_998).unwrap();
    println!("{b:?}");
    println!("{}", other.read_exact_at(&mut b, (1 << 20) - 4).unwrap_err());
    let m = other.metadata().unwrap();
    println!("{} {}", m.len(), m.blocks() > 0 && m.blocks() < 1000);
    std::fs::remove_file(&p).unwrap();
    // Only for its owner from the start, and not only after it's there.
    use std::os::unix::fs::OpenOptionsExt;
    let f = std::fs::OpenOptions::new().write(true).create(true).mode(0o600).open(&p).unwrap();
    println!("{}", f.metadata().unwrap().permissions().mode() & 0o777 == 0o600);
    std::fs::remove_file(&p).unwrap();
    let e = std::fs::read(&p).unwrap_err();
    println!("{e} {:?} {:?}", e.kind(), e.raw_os_error());
    println!("{:?}", std::fs::read("a\0b").unwrap_err().kind());
    let mut line = String::new();
    println!("{:?} {line:?}", std::io::stdin().read_line(&mut line).is_ok());
    for l in std::io::stdin().lines() { println!("{}", l.unwrap().len()); }
    std::process::exit(7);
}
