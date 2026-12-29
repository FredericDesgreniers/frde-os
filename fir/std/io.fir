//! What comes in and goes out, on Linux.
use crate::{fmt, arch::x86_syscall};

/// What the system said about why something didn't work, or a word of our own.
pub struct Error { code: i32, what: &static str }
pub type Result<T> = crate::result::Result<T, Error>;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ErrorKind { NotFound, PermissionDenied, AlreadyExists, InvalidInput, InvalidData, UnexpectedEof, WriteZero, BrokenPipe, Other }
impl Error {
    pub fn new(kind: ErrorKind, what: &static str) -> Error { Error { code: -(kind as i32) - 1, what } }
    pub fn other(what: &static str) -> Error { Error::new(ErrorKind::Other, what) }
    pub fn raw_os_error(&self) -> Option<i32> { if self.code > 0 { Some(self.code) } else { None } }
    pub fn kind(&self) -> ErrorKind {
        use ErrorKind::*;
        match self.code {
            2 | -1 => NotFound,
            1 | 13 | -2 => PermissionDenied,
            17 | -3 => AlreadyExists,
            22 | -4 => InvalidInput,
            -5 => InvalidData,
            -6 => UnexpectedEof,
            -7 => WriteZero,
            32 | -8 => BrokenPipe,
            _ => Other,
        }
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if !self.what.is_empty() { return f.write_str(self.what) }
        let what = match self.code { 1 => "Operation not permitted", 2 => "No such file or directory", 5 => "Input/output error", 13 => "Permission denied", 17 => "File exists", 20 => "Not a directory", 21 => "Is a directory", 22 => "Invalid argument", 28 => "No space left on device", 32 => "Broken pipe", _ => "The system said no" };
        write!(f, "{what} (os error {})", self.code)
    }
}
impl fmt::Debug for Error { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { fmt::Display::fmt(self, f) } }
impl crate::error::Error for Error {}
/// What a call to the system gave, where less than nothing is an error.
pub(crate) fn asked(n: i64) -> Result<usize> { if n < 0 { Err(Error { code: (-n) as i32, what: "" }) } else { Ok(n as usize) } }

pub trait Read {
    /// Puts what there is in `to`, and says how much. Nothing means the end.
    fn read(&mut self, to: &mut [u8]) -> Result<usize>;
    fn read_to_end(&mut self, to: &mut Vec<u8>) -> Result<usize> {
        let before = to.len();
        let mut part = vec![0u8; 1 << 16];
        loop {
            let n = again(|| self.read(&mut part))?;
            if n == 0 { return Ok(to.len() - before) }
            to.extend_from_slice(&part[..n]);
        }
    }
    fn read_to_string(&mut self, to: &mut String) -> Result<usize> {
        let mut b = vec![];
        let n = self.read_to_end(&mut b)?;
        to.push_str(&words(b)?);
        Ok(n)
    }
    fn read_exact(&mut self, mut to: &mut [u8]) -> Result<()> {
        while !to.is_empty() {
            let n = again(|| self.read(to))?;
            if n == 0 { return Err(Error::new(ErrorKind::UnexpectedEof, "failed to fill whole buffer")) }
            to = &mut to[n..];
        }
        Ok(())
    }
}
pub trait Write {
    fn write(&mut self, b: &[u8]) -> Result<usize>;
    fn flush(&mut self) -> Result<()>;
    fn write_all(&mut self, mut b: &[u8]) -> Result<()> {
        while !b.is_empty() {
            let n = again(|| self.write(b))?;
            if n == 0 { return Err(Error::new(ErrorKind::WriteZero, "failed to write whole buffer")) }
            b = &b[n..];
        }
        Ok(())
    }
    fn write_fmt(&mut self, a: fmt::Arguments) -> Result<()> { self.write_all(fmt::format(a).as_bytes()) }
}
/// A signal in between isn't an error: ask again.
fn again(mut f: impl FnMut() -> Result<usize>) -> Result<usize> { loop { match f() { Err(e) if e.code == 4 => {} r => return r } } }
pub(crate) fn words(b: Vec<u8>) -> Result<String> { String::from_utf8(b).map_err(|_| Error::new(ErrorKind::InvalidData, "stream did not contain valid UTF-8")) }
impl Write for Vec<u8> { fn write(&mut self, b: &[u8]) -> Result<usize> { self.extend_from_slice(b); Ok(b.len()) } fn flush(&mut self) -> Result<()> { Ok(()) } }
impl Read for &[u8] { fn read(&mut self, to: &mut [u8]) -> Result<usize> { let n = self.len().min(to.len()); to[..n].copy_from_slice(&self[..n]); *self = &self[n..]; Ok(n) } }

pub(crate) fn read_from(fd: i32, to: &mut [u8]) -> Result<usize> { asked(unsafe { x86_syscall(0, fd as u64, to.as_mut_ptr() as usize as u64, to.len() as u64, 0, 0, 0) }) }
pub(crate) fn write_to(fd: i32, b: &[u8]) -> Result<usize> { asked(unsafe { x86_syscall(1, fd as u64, b.as_ptr() as usize as u64, b.len() as u64, 0, 0, 0) }) }

pub struct Stdin;
pub struct Stdout { fd: i32 }
pub fn stdin() -> Stdin { Stdin }
pub fn stdout() -> Stdout { Stdout { fd: 1 } }
pub fn stderr() -> Stdout { Stdout { fd: 2 } }
impl Read for Stdin { fn read(&mut self, to: &mut [u8]) -> Result<usize> { let mut ahead = AHEAD.lock().unwrap(); if ahead.1 == ahead.0.len() { return read_from(0, to) } let n = (ahead.0.len() - ahead.1).min(to.len()); let at = ahead.1; to[..n].copy_from_slice(&ahead.0[at..at + n]); ahead.1 += n; Ok(n) } }
impl Write for Stdout { fn write(&mut self, b: &[u8]) -> Result<usize> { write_to(self.fd, b) } fn flush(&mut self) -> Result<()> { Ok(()) } }
/// What was read past the end of a line, and where the next one starts in it.
static AHEAD: crate::sync::Mutex<(Vec<u8>, usize)> = crate::sync::Mutex::new((Vec::new(), 0));
impl Stdin {
    /// Adds a line with its end to `to`, and says how long it is. Nothing means the end.
    pub fn read_line(&self, to: &mut String) -> Result<usize> {
        let mut line = vec![];
        let mut ahead = AHEAD.lock().unwrap();
        loop {
            let (b, at) = &mut *ahead;
            let rest = &b[*at..];
            let n = rest.iter().position(|c| *c == b'\n').map_or(rest.len(), |i| i + 1);
            line.extend_from_slice(&rest[..n]);
            *at += n;
            if line.last() == Some(&b'\n') { break }
            b.resize(1 << 16, 0);
            *at = 0;
            let got = again(|| read_from(0, b));
            b.truncate(*got.as_ref().unwrap_or(&0));
            if got? == 0 { break }
        }
        let n = line.len();
        to.push_str(&words(line)?);
        Ok(n)
    }
    pub fn lines(self) -> Lines { Lines }
}
pub struct Lines;
impl Iterator for Lines {
    type Item = Result<String>;
    fn next(&mut self) -> Option<Result<String>> {
        let mut s = String::new();
        match Stdin.read_line(&mut s) {
            Ok(0) => None,
            Ok(_) => { if s.ends_with('\n') { s.pop(); if s.ends_with('\r') { s.pop(); } } Some(Ok(s)) }
            Err(e) => Some(Err(e)),
        }
    }
}
pub fn read_to_string(mut r: impl Read) -> Result<String> { let mut s = String::new(); r.read_to_string(&mut s)?; Ok(s) }

/// Written at once, so that lines of several threads don't mix.
pub fn print_args(a: fmt::Arguments) { stdout().write_fmt(a).ok(); }
/// What `dbg!` says.
pub fn say_value(file: &str, line: u32, what: &str, v: &impl fmt::Debug) { eprintln!("[{file}:{line}] {what} = {v:#?}"); }
pub fn eprint_args(a: fmt::Arguments) { stderr().write_fmt(a).ok(); }
