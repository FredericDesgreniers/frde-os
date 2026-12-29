//! Files on Linux.
use crate::{arch::x86_syscall, io::{self, asked, Error, ErrorKind, Read, Result, Write}};
/// An open file, that is closed when nobody has it anymore.
pub struct File(i32);
impl crate::fmt::Debug for File { fn fmt(&self, f: &mut crate::fmt::Formatter) -> crate::fmt::Result { f.debug_struct("File").field("fd", &self.0).finish() } }
/// Calls the system with a path, which has to end with a zero and can't have one inside.
fn with_path(call: u64, p: &str, b: u64, c: u64) -> Result<usize> {
    if p.as_bytes().contains(&0) { return Err(Error::new(ErrorKind::InvalidInput, "file name contained an unexpected NUL byte")) }
    let p = [p.as_bytes(), &[0]].concat();
    asked(unsafe { x86_syscall(call, p.as_ptr() as usize as u64, b, c, 0, 0, 0) })
}
const CLOSED_FOR_OTHERS: u64 = 0o2000000;
/// How to open a file.
#[derive(Clone, Debug, Default)]
pub struct OpenOptions { read: bool, write: bool, append: bool, truncate: bool, create: bool, new: bool }
impl OpenOptions {
    pub fn new() -> Self { Self::default() }
    pub fn read(&mut self, on: bool) -> &mut Self { self.read = on; self }
    pub fn write(&mut self, on: bool) -> &mut Self { self.write = on; self }
    pub fn append(&mut self, on: bool) -> &mut Self { self.append = on; self }
    pub fn truncate(&mut self, on: bool) -> &mut Self { self.truncate = on; self }
    pub fn create(&mut self, on: bool) -> &mut Self { self.create = on; self }
    pub fn create_new(&mut self, on: bool) -> &mut Self { self.new = on; self }
    pub fn open<P: AsRef<str>>(&self, p: P) -> Result<File> {
        let writes = self.write || self.append;
        if !self.read && !writes || !self.write && (self.truncate || self.create && !self.append) || self.truncate && self.append && !self.new { return Err(Error::new(ErrorKind::InvalidInput, "these ways to open a file don't go together")) }
        let how = match (self.read, writes) { (true, true) => 2, (_, true) => 1, _ => 0 };
        let more = [(self.append, 0o2000), (self.truncate, 0o1000), (self.create, 0o100), (self.new, 0o300)];
        Ok(File(with_path(2, p.as_ref(), CLOSED_FOR_OTHERS | how | more.iter().filter(|m| m.0).map(|m| m.1).fold(0, |a, b| a | b), 0o666)? as i32))
    }
}
impl File {
    pub(crate) fn of(fd: i32) -> File { File(fd) }
    pub(crate) fn fd(&self) -> i32 { self.0 }
    pub fn options() -> OpenOptions { OpenOptions::new() }
    pub fn open<P: AsRef<str>>(p: P) -> Result<File> { Ok(File(with_path(2, p.as_ref(), CLOSED_FOR_OTHERS, 0)? as i32)) }
    /// Empties the file, or makes it.
    pub fn create<P: AsRef<str>>(p: P) -> Result<File> { Ok(File(with_path(2, p.as_ref(), CLOSED_FOR_OTHERS | 0o1101, 0o666)? as i32)) }
    /// Waits until it's on the disk.
    pub fn sync_all(&self) -> Result<()> { asked(unsafe { x86_syscall(74, self.0 as u64, 0, 0, 0, 0, 0) }).map(|_| ()) }
}
impl Read for File { fn read(&mut self, to: &mut [u8]) -> Result<usize> { io::read_from(self.0, to) } }
impl Write for File { fn write(&mut self, b: &[u8]) -> Result<usize> { io::write_to(self.0, b) } fn flush(&mut self) -> Result<()> { Ok(()) } }
impl Drop for File { fn drop(&mut self) { unsafe { x86_syscall(3, self.0 as u64, 0, 0, 0, 0, 0); } } }
pub fn read<P: AsRef<str>>(p: P) -> Result<Vec<u8>> { let mut b = vec![]; File::open(p)?.read_to_end(&mut b)?; Ok(b) }
pub fn read_to_string<P: AsRef<str>>(p: P) -> Result<String> { io::words(read(p)?) }
pub fn write<P: AsRef<str>, C: AsRef<[u8]>>(p: P, c: C) -> Result<()> { File::create(p)?.write_all(c.as_ref()) }
pub fn remove_file<P: AsRef<str>>(p: P) -> Result<()> { with_path(87, p.as_ref(), 0, 0).map(|_| ()) }
