//! Files on Linux.
use crate::{arch::x86_syscall, io::{self, asked, Error, ErrorKind, Read, Result, Write}};
/// An open file, that is closed when nobody has it anymore.
pub struct File(i32);
/// Calls the system with a path, which has to end with a zero and can't have one inside.
fn with_path(call: u64, p: &str, b: u64, c: u64) -> Result<usize> {
    if p.as_bytes().contains(&0) { return Err(Error::new(ErrorKind::InvalidInput, "file name contained an unexpected NUL byte")) }
    let p = [p.as_bytes(), &[0]].concat();
    asked(unsafe { x86_syscall(call, p.as_ptr() as usize as u64, b, c, 0, 0, 0) })
}
const CLOSED_FOR_OTHERS: u64 = 0o2000000;
impl File {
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
