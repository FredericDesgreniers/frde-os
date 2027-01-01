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
        let mut last = Err("nobody knows where that is".into());
        for at in places {
            let left = until.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
            last = TcpStream::connect_timeout(at, TIME_TO_CONNECT.min(left)).map_err(|e| e.to_string());
            if last.is_ok() {
                break;
            }
        }
        let tcp = last?;
        tcp.set_nodelay(true).map_err(|e| e.to_string())?;
        let secure = encrypted_for.map(|host| Tls::new(config(), host)).transpose()?;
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
            return Err(Error::new(ErrorKind::TimedOut, "it took too long"));
        }
        self.tcp.set_read_timeout(Some(left))?;
        self.tcp.set_write_timeout(Some(left))
    }
}

impl Pipe {
    fn step(&mut self, came: &[u8]) -> std::io::Result<()> {
        let Some(tls) = &mut self.secure else { return Ok(()) };
        let mut out = vec![];
        let fine = tls.advance(came, &mut out, &mut self.not_yet_read);
        // WHY: also when it isn't fine, because then it tells the other end why.
        let sent = self.tcp.write_all(&out);
        if let Err(why) = fine {
            self.why_it_is_not_secure = Some(why);
            return Err(Error::new(ErrorKind::InvalidData, "the connection isn't secure"));
        }
        sent
    }

    fn hear(&mut self) -> std::io::Result<bool> {
        self.look_at_the_clock()?;
        let mut part = [0; 1 << 14];
        let n = loop {
            match self.tcp.read(&mut part) {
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
            self.look_at_the_clock()?;
            return self.tcp.read(to);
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
        self.look_at_the_clock()?;
        let Some(tls) = &mut self.secure else { return self.tcp.write(bytes) };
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
