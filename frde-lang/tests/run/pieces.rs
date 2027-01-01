//! Reading line by line from what comes in pieces, a limit, packets, and who has the lock of a file.
use std::fs::{self, File, TryLockError};
use std::io::{BufRead, BufReader, ErrorKind, Read, Result, Write};
use std::net::UdpSocket;
use std::os::unix::net::UnixDatagram;
use std::time::Duration;
struct Pieces(Vec<&'static [u8]>);
impl Read for Pieces {
    fn read(&mut self, to: &mut [u8]) -> Result<usize> {
        if self.0.is_empty() { return Ok(0) }
        let p = self.0.remove(0);
        to[..p.len()].copy_from_slice(p);
        Ok(p.len())
    }
}
fn lines() {
    let mut r = BufReader::new(Pieces(vec![b"on", b"e\ntwo\r\n\nthr", b"ee", b"\nrest", b" of it"]));
    let mut l = String::from("> ");
    println!("{} {l:?}", r.read_line(&mut l).unwrap());
    println!("{:?} {:?}", r.by_lines(), r.buffer());
    println!("{:?}", BufReader::new(&b"a\xff\nb\n"[..]).lines().map(|l| l.map_err(|e| e.kind())).collect::<Vec<_>>());
    let long = [vec![b'x'; 20000], b"\nend".to_vec()].concat();
    let mut r = BufReader::new(&long[..]);
    let (mut a, mut b) = (vec![], [0; 3]);
    println!("{} {}", r.read_until(b'\n', &mut a).unwrap(), a.len());
    r.read_exact(&mut b).unwrap();
    println!("{:?} {}", std::str::from_utf8(&b), r.read(&mut [0; 3]).unwrap());
    let mut few = (&b"0123456789"[..]).take(4);
    let mut s = String::new();
    println!("{} {s} {}", few.read_to_string(&mut s).unwrap(), few.limit());
    println!("{:?}", BufReader::new((&b"one line\n"[..]).take(3)).lines().next().unwrap().unwrap());
}
trait ByLines { fn by_lines(&mut self) -> Vec<String>; }
impl<R: Read> ByLines for BufReader<R> {
    fn by_lines(&mut self) -> Vec<String> { let mut out = vec![]; loop { let mut l = String::new(); if self.read_line(&mut l).unwrap() == 0 { return out } out.push(l) } }
}
fn packets() {
    let (a, b) = (UdpSocket::bind("127.0.0.1:0").unwrap(), UdpSocket::bind("127.0.0.1:0").unwrap());
    let mut to = [0; 64];
    a.send_to(b"hello", b.local_addr().unwrap()).unwrap();
    let (n, from) = b.recv_from(&mut to).unwrap();
    println!("{:?} {}", std::str::from_utf8(&to[..n]), from == a.local_addr().unwrap());
    b.connect(from).unwrap();
    b.send(b"one").unwrap();
    b.send(b"").unwrap();
    b.send(b"three").unwrap();
    println!("{:?} {}", [a.recv(&mut to).unwrap(), a.recv(&mut to).unwrap(), a.recv(&mut to[..2]).unwrap()], b.peer_addr().unwrap() == from);
    a.set_read_timeout(Some(Duration::from_millis(20))).unwrap();
    println!("{:?}", a.recv(&mut to).unwrap_err().kind());
    let at = std::env::temp_dir().join(format!("frde-packets-{}", std::process::id()));
    let _ = fs::remove_file(&at);
    let (here, there) = (UnixDatagram::bind(&at).unwrap(), UnixDatagram::unbound().unwrap());
    there.connect(&at).unwrap();
    there.send(b"frame").unwrap();
    println!("{}", here.recv(&mut to).unwrap());
    here.set_read_timeout(Some(Duration::from_millis(20))).unwrap();
    println!("{:?}", here.recv(&mut to).unwrap_err().kind() == ErrorKind::WouldBlock);
    fs::remove_file(&at).unwrap();
}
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
fn main() { lines(); packets(); locks(); }
