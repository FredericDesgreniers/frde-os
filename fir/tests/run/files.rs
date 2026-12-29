// What a program reads and writes, and what goes wrong there.
use std::io::{Read, Write};
fn main() {
    println!("{}", std::env::args().count());
    println!("{:?}", std::env::var("NO_SUCH_THING_HERE"));
    let p = format!("/tmp/fir-run/files-{}", std::process::id());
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
    std::fs::remove_file(&p).unwrap();
    let e = std::fs::read(&p).unwrap_err();
    println!("{e} {:?} {:?}", e.kind(), e.raw_os_error());
    println!("{:?}", std::fs::read("a\0b").unwrap_err().kind());
    let mut line = String::new();
    println!("{:?} {line:?}", std::io::stdin().read_line(&mut line).is_ok());
    for l in std::io::stdin().lines() { println!("{}", l.unwrap().len()); }
    std::process::exit(7);
}
