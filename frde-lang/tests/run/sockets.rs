//! Connections, on this computer only: who is there, what comes through, and what happens when nobody is or somebody takes too long.
use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::os::unix::net::{UnixListener, UnixStream};
use std::thread;
use std::time::{Duration, Instant};

fn both_ways() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = l.local_addr().unwrap();
    println!("{} {}", at.ip().is_loopback(), at.port() > 0);
    let t = thread::spawn(move || {
        let (mut s, from) = l.accept().unwrap();
        assert!(from.ip().is_loopback() && from == s.peer_addr().unwrap());
        let mut all = vec![];
        s.read_to_end(&mut all).unwrap();
        let sum: u64 = all.iter().map(|b| *b as u64).sum();
        s.write_all(format!("{} bytes, {sum}", all.len()).as_bytes()).unwrap();
    });
    let mut c = TcpStream::connect(at).unwrap();
    c.set_nodelay(true).unwrap();
    let big: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
    c.write_all(&big).unwrap();
    c.shutdown(Shutdown::Write).unwrap();
    let mut said = String::new();
    c.read_to_string(&mut said).unwrap();
    println!("{said}");
    t.join().unwrap();
}
fn six() {
    let Ok(l) = TcpListener::bind("[::1]:0") else { return println!("true") };
    let at = l.local_addr().unwrap();
    let c = TcpStream::connect(at).unwrap();
    println!("{}", c.peer_addr().unwrap() == at && l.accept().unwrap().1 == c.local_addr().unwrap());
}
fn nobody_there() {
    let at = { TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap() };
    println!("{:?}", TcpStream::connect(at).err().unwrap().kind());
    println!("{:?}", TcpStream::connect_timeout(&at, Duration::from_secs(5)).err().unwrap().kind());
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    println!("{:?}", TcpListener::bind(l.local_addr().unwrap()).err().unwrap().kind());
}
fn too_long() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut c = TcpStream::connect(l.local_addr().unwrap()).unwrap();
    c.set_read_timeout(Some(Duration::from_millis(30))).unwrap();
    let from = Instant::now();
    println!("{:?}", c.read(&mut [0; 8]).err().unwrap().kind());
    assert!(from.elapsed() >= Duration::from_millis(25));
    println!("{:?}", c.set_read_timeout(Some(Duration::ZERO)).err().unwrap().kind());
    // Nobody reads, so in the end there is no room left.
    c.set_write_timeout(Some(Duration::from_millis(30))).unwrap();
    let e = loop { if let Err(e) = c.write_all(&[0; 1 << 16]) { break e } };
    println!("{:?}", e.kind());
}
fn gone() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut c = TcpStream::connect(l.local_addr().unwrap()).unwrap();
    drop(l.accept().unwrap());
    let e = loop { if let Err(e) = c.write_all(b"are you there?") { break e } };
    println!("{}", matches!(e.kind(), ErrorKind::BrokenPipe | ErrorKind::ConnectionReset));
}
fn by_file() {
    let at = std::env::temp_dir().join(format!("frde-sockets-{}", std::process::id()));
    let _ = std::fs::remove_file(&at);
    let l = UnixListener::bind(&at).unwrap();
    let t = thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        let mut b = [0; 5];
        s.read_exact(&mut b).unwrap();
        b.reverse();
        s.write_all(&b).unwrap();
    });
    let mut c = UnixStream::connect(&at).unwrap();
    let mut other = c.try_clone().unwrap();
    c.write_all(b"olleh").unwrap();
    let mut said = String::new();
    other.read_to_string(&mut said).unwrap();
    println!("{said}");
    t.join().unwrap();
    std::fs::remove_file(&at).unwrap();
    println!("{:?}", UnixStream::connect(&at).err().unwrap().kind());
    println!("{:?}", UnixListener::bind("x".repeat(200)).err().unwrap().kind());
}
fn main() {
    both_ways();
    six();
    nobody_there();
    too_long();
    gone();
    by_file();
    for a in ["1.2.3.4:80", "[::1]:8080", "[1::2]:65535", "1.2.3.4", "1.2.3.4:", "1.2.3.4:65536", "1.2.3.4:+1", "::1:80", "[::1:80", "[1.2.3.4]:80", ":80"] {
        println!("{a} {}", a.parse::<SocketAddr>().is_ok());
    }
}
