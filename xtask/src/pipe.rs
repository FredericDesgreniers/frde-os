//! A connection to another computer, encrypted by the same vault that the machine has, or not at all.
use fos_vault::{ClientConfig, Clock, Tls};
use std::{
    io::{Error, ErrorKind, Read, Write},
    net::{SocketAddr, TcpStream},
    sync::{Arc, OnceLock},
    time::{Duration, Instant, SystemTime},
};

pub const TIME_TO_CONNECT: Duration = Duration::from_secs(10);

pub struct Pipe {
    tcp: TcpStream,
    secure: Option<Tls>,
    not_yet_read: Vec<u8>,
    until: Option<Instant>,
    pub why_it_is_not_secure: Option<String>,
}

fn config() -> &'static Arc<ClientConfig> {
    static ONE: OnceLock<(Clock, Arc<ClientConfig>)> = OnceLock::new();
    let (clock, config) = ONE.get_or_init(|| {
        let clock = Clock::default();
        let config = fos_vault::config(&clock, &[]);
        (clock, config)
    });
    clock.set(SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64));
    config
}

impl Pipe {
    pub fn open(places: &[SocketAddr], encrypted_for: Option<&str>, until: Instant) -> Result<Pipe, String> {
        Pipe::open_trusting(config(), places, encrypted_for, until)
    }

    fn open_trusting(config: &Arc<ClientConfig>, places: &[SocketAddr], encrypted_for: Option<&str>, until: Instant) -> Result<Pipe, String> {
        let mut last = Err("nobody knows where that is".into());
        for (n, at) in places.iter().enumerate() {
            let still_to_try = (places.len() - n) as u32;
            let fair_part = until.saturating_duration_since(Instant::now()) / still_to_try;
            last = TcpStream::connect_timeout(at, fair_part.clamp(Duration::from_millis(1), TIME_TO_CONNECT)).map_err(|e| e.to_string());
            if last.is_ok() {
                break;
            }
        }
        let tcp = last?;
        tcp.set_nodelay(true).map_err(|e| e.to_string())?;
        let secure = encrypted_for.map(|host| Tls::new(config, host)).transpose()?;
        Ok(Pipe { tcp, secure, not_yet_read: vec![], until: Some(until), why_it_is_not_secure: None })
    }

    pub fn wait_at_most(&mut self, time: Duration) -> std::io::Result<()> {
        self.until = None;
        self.tcp.set_read_timeout(Some(time))?;
        self.tcp.set_write_timeout(Some(TIME_TO_CONNECT))
    }

    fn look_at_the_clock(&self) -> std::io::Result<()> {
        let Some(until) = self.until else { return Ok(()) };
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(too_late());
        }
        self.tcp.set_read_timeout(Some(left))?;
        self.tcp.set_write_timeout(Some(left))
    }
}

fn too_late() -> Error {
    Error::new(ErrorKind::TimedOut, "it took too long")
}

impl Pipe {
    fn read_some(&self, to: &mut [u8]) -> std::io::Result<usize> {
        self.look_at_the_clock()?;
        let may_try_again = self.until.is_none();
        (&self.tcp).read(to).map_err(|e| if e.kind() == ErrorKind::WouldBlock && !may_try_again { too_late() } else { e })
    }

    fn write_some(&self, bytes: &[u8]) -> std::io::Result<usize> {
        self.look_at_the_clock()?;
        // WHY: whoever reads next may try again after a timeout, and part of a message is already on its way.
        (&self.tcp).write(bytes).map_err(|e| if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) { Error::new(ErrorKind::WriteZero, "the other end takes nothing more") } else { e })
    }

    fn write_everything(&self, mut bytes: &[u8]) -> std::io::Result<()> {
        while !bytes.is_empty() {
            match self.write_some(bytes) {
                Ok(0) => return Err(ErrorKind::WriteZero.into()),
                Ok(n) => bytes = &bytes[n..],
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn step(&mut self, came: &[u8]) -> std::io::Result<()> {
        let Some(tls) = &mut self.secure else { return Ok(()) };
        let mut out = vec![];
        let fine = tls.advance(came, &mut out, &mut self.not_yet_read);
        // WHY: also when it isn't fine, because then it tells the other end why.
        let sent = self.write_everything(&out);
        if let Err(why) = fine {
            self.why_it_is_not_secure = Some(why);
            return Err(Error::new(ErrorKind::InvalidData, "the connection isn't secure"));
        }
        sent
    }

    fn hear(&mut self) -> std::io::Result<bool> {
        let mut part = [0; 1 << 14];
        let n = loop {
            match self.read_some(&mut part) {
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                r => break r?,
            }
        };
        self.step(&part[..n])?;
        Ok(n > 0)
    }
}

impl Read for Pipe {
    fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
        if self.secure.is_none() {
            return self.read_some(to);
        }
        while self.not_yet_read.is_empty() {
            if self.secure.as_ref().is_some_and(|t| t.said_goodbye) {
                return Ok(0);
            }
            if !self.hear()? {
                return Err(Error::new(ErrorKind::UnexpectedEof, "the connection was cut off"));
            }
        }
        let n = to.len().min(self.not_yet_read.len());
        to[..n].copy_from_slice(&self.not_yet_read[..n]);
        self.not_yet_read.drain(..n);
        Ok(n)
    }
}

impl Write for Pipe {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let Some(tls) = &mut self.secure else { return self.write_some(bytes) };
        tls.send_after_handshake(bytes);
        self.step(&[])?;
        while self.secure.as_ref().is_some_and(|t| !t.all_encrypted()) {
            if !self.hear()? {
                return Err(Error::new(ErrorKind::UnexpectedEof, "the connection was cut off"));
            }
        }
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.tcp.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::{BufRead, BufReader}, net::TcpListener, process::{Child, Command, Stdio}, thread};

    const SOON: Duration = Duration::from_secs(20);

    struct Server {
        it: Child,
        at: SocketAddr,
        certificate: Vec<u8>,
    }
    impl Server {
        fn start(ways: &[&str]) -> Server {
            let file = |kind: &str| std::env::temp_dir().join(format!("fos-pipe-{}-{:?}.{kind}", std::process::id(), thread::current().id()));
            let (key, pem, der) = (file("key"), file("pem"), file("der"));
            let openssl = |args: &str| Command::new("openssl").args(args.split(' ')).output().expect("run openssl");
            openssl(&format!("req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -days 2 -subj /CN=here -addext subjectAltName=DNS:localhost -addext basicConstraints=critical,CA:FALSE -keyout {} -out {}", key.display(), pem.display()));
            openssl(&format!("x509 -in {} -outform DER -out {}", pem.display(), der.display()));
            let mut it = Command::new("openssl").args(["s_server", "-accept", "127.0.0.1:0", "-cert"]).arg(&pem).arg("-key").arg(&key).args(ways).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
            let says = BufReader::new(it.stdout.take().unwrap());
            let mut lines = says.lines().map_while(Result::ok);
            let at = lines.find_map(|l| l.strip_prefix("ACCEPT ").map(|at| at.parse().unwrap())).expect("openssl listens");
            thread::spawn(move || lines.for_each(drop));
            let certificate = std::fs::read(&der).unwrap();
            for f in [key, pem, der] {
                std::fs::remove_file(f).unwrap();
            }
            Server { it, at, certificate }
        }
        fn says(&mut self, text: &str) {
            self.it.stdin.as_mut().unwrap().write_all(text.as_bytes()).unwrap();
        }
    }
    impl Drop for Server {
        fn drop(&mut self) {
            let _ = self.it.kill();
            let _ = self.it.wait();
        }
    }

    fn who_trusts(server: &Server) -> Pipe {
        let clock = Clock::default();
        let config = fos_vault::config(&clock, std::slice::from_ref(&server.certificate));
        clock.set(SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_millis() as u64);
        Pipe::open_trusting(&config, &[server.at], Some("localhost"), Instant::now() + SOON).unwrap()
    }

    #[test]
    fn only_a_goodbye_is_the_end() {
        let mut server = Server::start(&[]);
        let mut pipe = who_trusts(&server);
        pipe.step(&[]).unwrap();
        server.says("half");
        let mut came = [0; 4];
        pipe.read_exact(&mut came).unwrap();
        assert_eq!(&came, b"half");
        server.it.kill().unwrap();
        assert_eq!(pipe.read(&mut came).unwrap_err().kind(), ErrorKind::UnexpectedEof);

        let polite = Server::start(&["-www"]);
        let mut pipe = who_trusts(&polite);
        pipe.write_all(b"GET / HTTP/1.0\r\n\r\n").unwrap();
        let mut all = vec![];
        pipe.read_to_end(&mut all).unwrap();
        assert!(all.starts_with(b"HTTP/1.0 200"));
    }

    #[test]
    fn a_certificate_that_nobody_vouches_for_ends_it_at_once() {
        let server = Server::start(&[]);
        let began = Instant::now();
        let ask = fos_net::Request::get(&format!("https://localhost:{}/secret", server.at.port()));
        let said = crate::fetch::fetch(&ask, SOON).unwrap_err();
        assert!(said.contains("authority I trust") && began.elapsed() < SOON / 2, "{said}");
    }

    #[test]
    fn an_address_that_stays_silent_leaves_time_for_the_next() {
        let full = TcpListener::bind("127.0.0.1:0").unwrap();
        let silent = full.local_addr().unwrap();
        let mut waiting = vec![];
        while let Ok(one_more) = TcpStream::connect_timeout(&silent, Duration::from_millis(200)) {
            waiting.push(one_more);
        }
        let fine = TcpListener::bind("127.0.0.1:0").unwrap();
        let pipe = Pipe::open(&[silent, fine.local_addr().unwrap()], None, Instant::now() + Duration::from_secs(4)).unwrap();
        pipe.look_at_the_clock().unwrap();
        assert_eq!(pipe.tcp.peer_addr().unwrap(), fine.local_addr().unwrap());
    }

    #[test]
    fn who_takes_a_little_at_a_time_does_not_get_more_time() {
        let slow = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = slow.local_addr().unwrap();
        thread::spawn(move || {
            let mut s = slow.accept().unwrap().0;
            let mut part = [0; 1 << 16];
            while s.read(&mut part).is_ok_and(|n| n > 0) {
                thread::sleep(Duration::from_millis(20));
            }
        });
        let began = Instant::now();
        let pipe = Pipe::open(&[at], None, began + Duration::from_millis(500)).unwrap();
        assert!(pipe.write_everything(&vec![0; 200 << 20]).is_err());
        assert!(began.elapsed() < Duration::from_secs(5));
    }
}
