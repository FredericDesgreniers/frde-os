//! Other programs, and how this one ends.
use crate::{arch::x86_syscall, fs::File, io::{asked, Error, ErrorKind, Read, Result, Write}};
pub fn exit(code: i32) -> ! { crate::rt::exit(code) }
pub fn abort() -> ! { crate::rt::exit(134) }
pub fn id() -> u32 { unsafe { crate::arch::x86_syscall(39, 0, 0, 0, 0, 0, 0) as u32 } }

/// A program to start.
#[derive(Debug)]
pub struct Command { program: String, args: Vec<String>, env: Vec<(String, Option<String>)>, fresh: bool, dir: Option<String>, ends: [Option<Stdio>; 3] }
/// Where one of its ends goes.
#[derive(Debug)]
pub enum Stdio { Same, Nothing, Pipe, To(File) }
impl Stdio {
    pub fn inherit() -> Stdio { Stdio::Same }
    pub fn null() -> Stdio { Stdio::Nothing }
    pub fn piped() -> Stdio { Stdio::Pipe }
}
impl From<File> for Stdio { fn from(f: File) -> Stdio { Stdio::To(f) } }
impl From<ChildStdout> for Stdio { fn from(c: ChildStdout) -> Stdio { Stdio::To(c.0) } }
impl From<ChildStderr> for Stdio { fn from(c: ChildStderr) -> Stdio { Stdio::To(c.0) } }
pub struct ChildStdin(File);
pub struct ChildStdout(File);
pub struct ChildStderr(File);
impl Write for ChildStdin { fn write(&mut self, b: &[u8]) -> Result<usize> { self.0.write(b) } fn flush(&mut self) -> Result<()> { Ok(()) } }
impl Read for ChildStdout { fn read(&mut self, to: &mut [u8]) -> Result<usize> { self.0.read(to) } }
impl Read for ChildStderr { fn read(&mut self, to: &mut [u8]) -> Result<usize> { self.0.read(to) } }

/// A program that was started. It goes on when nobody has this anymore.
pub struct Child { pub stdin: Option<ChildStdin>, pub stdout: Option<ChildStdout>, pub stderr: Option<ChildStderr>, id: u32, status: Option<ExitStatus> }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ExitStatus(i32);
impl ExitStatus {
    pub fn success(&self) -> bool { self.0 == 0 }
    /// Nothing if a signal ended it.
    pub fn code(&self) -> Option<i32> { if self.0 & 127 == 0 { Some(self.0 >> 8 & 255) } else { None } }
    pub fn signal(&self) -> Option<i32> { if self.0 & 127 == 0 { None } else { Some(self.0 & 127) } }
}
impl crate::fmt::Display for ExitStatus { fn fmt(&self, f: &mut crate::fmt::Formatter) -> crate::fmt::Result { match self.code() { Some(c) => write!(f, "exit status: {c}"), None => { const NAMES: [&str; 16] = ["", "HUP", "INT", "QUIT", "ILL", "TRAP", "ABRT", "BUS", "FPE", "KILL", "USR1", "SEGV", "USR2", "PIPE", "ALRM", "TERM"]; let n = self.0 & 127; write!(f, "signal: {n}")?; match NAMES.get(n as usize) { Some(s) => write!(f, " (SIG{s})"), None => Ok(()) } } } } }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output { pub status: ExitStatus, pub stdout: Vec<u8>, pub stderr: Vec<u8> }

/// The two ends of a pipe: to read from, and to write to.
fn pipe() -> Result<(File, File)> {
    let mut two = [0i32; 2];
    asked(unsafe { x86_syscall(293, two.as_mut_ptr() as usize as u64, 0o2000000, 0, 0, 0, 0) })?;
    Ok((File::of(two[0]), File::of(two[1])))
}
/// Text as C has it.
fn c(s: &str) -> Result<Vec<u8>> {
    if s.as_bytes().contains(&0) { return Err(Error::new(ErrorKind::InvalidInput, "nul byte found in provided data")) }
    Ok([s.as_bytes(), &[0]].concat())
}

impl Command {
    pub fn new<S: AsRef<str>>(program: S) -> Command { Command { program: program.as_ref().into(), args: vec![], env: vec![], fresh: false, dir: None, ends: [None, None, None] } }
    pub fn arg<S: AsRef<str>>(&mut self, a: S) -> &mut Self { self.args.push(a.as_ref().into()); self }
    pub fn args<I: IntoIterator<Item = S>, S: AsRef<str>>(&mut self, all: I) -> &mut Self { for a in all { self.args.push(a.as_ref().into()); } self }
    pub fn env<K: AsRef<str>, V: AsRef<str>>(&mut self, k: K, v: V) -> &mut Self { self.env.push((k.as_ref().into(), Some(v.as_ref().into()))); self }
    pub fn env_remove<K: AsRef<str>>(&mut self, k: K) -> &mut Self { self.env.push((k.as_ref().into(), None)); self }
    pub fn env_clear(&mut self) -> &mut Self { self.env.clear(); self.fresh = true; self }
    pub fn current_dir<P: AsRef<str>>(&mut self, p: P) -> &mut Self { self.dir = Some(p.as_ref().into()); self }
    pub fn stdin<S: Into<Stdio>>(&mut self, s: S) -> &mut Self { self.ends[0] = Some(s.into()); self }
    pub fn stdout<S: Into<Stdio>>(&mut self, s: S) -> &mut Self { self.ends[1] = Some(s.into()); self }
    pub fn stderr<S: Into<Stdio>>(&mut self, s: S) -> &mut Self { self.ends[2] = Some(s.into()); self }
    pub fn spawn(&mut self) -> Result<Child> { self.start([0, 0, 0]) }
    pub fn status(&mut self) -> Result<ExitStatus> { self.spawn()?.wait() }
    pub fn output(&mut self) -> Result<Output> { self.start([1, 2, 2])?.wait_with_output() }

    /// `usual` is what an end does that nobody spoke of: the same as ours, nothing, or a pipe.
    fn start(&mut self, usual: [u8; 3]) -> Result<Child> {
        let mut env: Vec<(String, String)> = if self.fresh { vec![] } else { crate::env::vars().collect() };
        for (k, v) in &self.env {
            env.retain(|e| e.0 != *k);
            if let Some(v) = v { env.push((k.clone(), v.clone())); }
        }
        // Everything that takes memory comes first, because what is between the two calls can only ask the system.
        let paths = match env.iter().find(|e| e.0 == "PATH") {
            _ if self.program.contains('/') => vec![c(&self.program)?],
            path => path.map_or("/usr/bin:/bin", |p| &p.1).split(':').map(|d| c(&format!("{d}/{}", self.program))).collect::<Result<Vec<_>>>()?,
        };
        let args = crate::iter::once(&self.program).chain(&self.args).map(|a| c(a)).collect::<Result<Vec<_>>>()?;
        let env = env.iter().map(|(k, v)| c(&format!("{k}={v}"))).collect::<Result<Vec<_>>>()?;
        let dir = match &self.dir { Some(d) => Some(c(d)?), None => None };
        let list = |of: &[Vec<u8>]| of.iter().map(|a| a.as_ptr() as usize as u64).chain([0]).collect::<Vec<u64>>();
        let (args_at, env_at) = (list(&args), list(&env));
        let (mut ours, mut theirs) = ([None, None, None], [None, None, None]);
        let mut fds = [-1i32; 3];
        for i in 0..3 {
            fds[i] = match (&self.ends[i], usual[i]) {
                (Some(Stdio::To(f)), _) => f.fd(),
                (Some(Stdio::Pipe), _) | (None, 2) => {
                    let (from, to) = pipe()?;
                    let (our, their) = if i == 0 { (to, from) } else { (from, to) };
                    ours[i] = Some(our);
                    theirs[i].insert(their).fd()
                }
                (Some(Stdio::Nothing), _) | (None, 1) => theirs[i].insert(File::options().read(i == 0).write(i > 0).open("/dev/null")?).fd(),
                _ => -1,
            };
        }
        // It closes by itself once the program runs, and otherwise says why it doesn't.
        let (heard, said) = pipe()?;
        let (heard, said_to) = (heard, said.fd());
        let call = |n: u64, a: u64, b: u64, c: u64| unsafe { x86_syscall(n, a, b, c, 0, 0, 0) };
        let id = asked(call(57, 0, 0, 0))?;
        if id == 0 {
            let mut why = 0;
            for i in 0..3 { if why == 0 && fds[i] >= 0 { why = call(33, fds[i] as u64, i as u64, 0).min(0); } }
            if let (0, Some(d)) = (why, &dir) { why = call(80, d.as_ptr() as usize as u64, 0, 0); }
            if why == 0 {
                why = -2;
                for p in &paths {
                    let e = call(59, p.as_ptr() as usize as u64, args_at.as_ptr() as usize as u64, env_at.as_ptr() as usize as u64);
                    // One that may not be started says more than one that isn't there.
                    if e != -2 && e != -20 { why = e; }
                }
            }
            let why = (-why as i32).to_ne_bytes();
            call(1, said_to as u64, why.as_ptr() as usize as u64, 4);
            loop { call(231, 127, 0, 0); }
        }
        drop(said);
        drop(theirs);
        let (mut heard, mut why) = (heard, [0; 4]);
        let mut child = Child { stdin: ours[0].take().map(ChildStdin), stdout: ours[1].take().map(ChildStdout), stderr: ours[2].take().map(ChildStderr), id: id as u32, status: None };
        if heard.read_exact(&mut why).is_ok() {
            child.wait()?;
            asked(-(i32::from_ne_bytes(why) as i64))?;
        }
        Ok(child)
    }
}
impl Child {
    pub fn id(&self) -> u32 { self.id }
    fn ask(&mut self, how: u64) -> Result<Option<ExitStatus>> {
        if self.status.is_none() {
            let mut s = 0i32;
            let got = loop {
                match asked(unsafe { x86_syscall(61, self.id as u64, &raw mut s as usize as u64, how, 0, 0, 0) }) { Err(e) if e.raw_os_error() == Some(4) => {} r => break r? }
            };
            if got > 0 { self.status = Some(ExitStatus(s)); }
        }
        Ok(self.status)
    }
    /// What it reads from us ends first, or it may never.
    pub fn wait(&mut self) -> Result<ExitStatus> { self.stdin = None; Ok(self.ask(0)?.unwrap_or_default()) }
    pub fn try_wait(&mut self) -> Result<Option<ExitStatus>> { self.ask(1) }
    pub fn kill(&mut self) -> Result<()> { if self.status.is_some() { return Ok(()) } asked(unsafe { x86_syscall(62, self.id as u64, 9, 0, 0, 0, 0) }).map(|_| ()) }
    pub fn wait_with_output(mut self) -> Result<Output> {
        self.stdin = None;
        // Both at once, because it waits when one of them is full.
        let (stdout, stderr) = (self.stdout.take(), self.stderr.take());
        let all = |r: Option<File>| -> Result<Vec<u8>> { let mut b = vec![]; if let Some(mut r) = r { r.read_to_end(&mut b)?; } Ok(b) };
        let second = crate::thread::spawn(move || all(stderr.map(|s| s.0)));
        let stdout = all(stdout.map(|s| s.0))?;
        let stderr = second.join().map_err(|_| Error::other("reading what it said failed"))??;
        Ok(Output { status: self.wait()?, stdout, stderr })
    }
}
