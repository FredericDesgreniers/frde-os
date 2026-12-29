//! Files on Linux.
use crate::{arch::x86_syscall, io::{self, asked, Error, ErrorKind, Read, Result, Write}, path::{OsStr, OsString, Path, PathBuf}};
/// An open file, that is closed when nobody has it anymore.
pub struct File(i32);
impl crate::fmt::Debug for File { fn fmt(&self, f: &mut crate::fmt::Formatter) -> crate::fmt::Result { f.debug_struct("File").field("fd", &self.0).finish() } }
/// Calls the system with a path, which has to end with a zero and can't have one inside.
fn with_path(call: u64, p: &Path, b: u64, c: u64) -> Result<usize> {
    let p = p.as_os_str();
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
    pub fn open<P: AsRef<Path>>(&self, p: P) -> Result<File> {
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
    pub fn open<P: AsRef<Path>>(p: P) -> Result<File> { Ok(File(with_path(2, p.as_ref(), CLOSED_FOR_OTHERS, 0)? as i32)) }
    /// Empties the file, or makes it.
    pub fn create<P: AsRef<Path>>(p: P) -> Result<File> { Ok(File(with_path(2, p.as_ref(), CLOSED_FOR_OTHERS | 0o1101, 0o666)? as i32)) }
    /// Waits until it's on the disk.
    pub fn sync_all(&self) -> Result<()> { asked(unsafe { x86_syscall(74, self.0 as u64, 0, 0, 0, 0, 0) }).map(|_| ()) }
}
impl Read for File { fn read(&mut self, to: &mut [u8]) -> Result<usize> { io::read_from(self.0, to) } }
impl Write for File { fn write(&mut self, b: &[u8]) -> Result<usize> { io::write_to(self.0, b) } fn flush(&mut self) -> Result<()> { Ok(()) } }
impl Drop for File { fn drop(&mut self) { unsafe { x86_syscall(3, self.0 as u64, 0, 0, 0, 0, 0); } } }
pub fn read<P: AsRef<Path>>(p: P) -> Result<Vec<u8>> { let mut b = vec![]; File::open(p)?.read_to_end(&mut b)?; Ok(b) }
pub fn read_to_string<P: AsRef<Path>>(p: P) -> Result<String> { io::words(read(p)?) }
pub fn write<P: AsRef<Path>, C: AsRef<[u8]>>(p: P, c: C) -> Result<()> { File::create(p)?.write_all(c.as_ref()) }
pub fn remove_file<P: AsRef<Path>>(p: P) -> Result<()> { with_path(87, p.as_ref(), 0, 0).map(|_| ()) }
/// What the system knows about a file.
#[derive(Clone, Debug)]
pub struct Metadata { mode: u32, len: u64 }
impl Metadata {
    pub fn is_file(&self) -> bool { self.mode & 0o170000 == 0o100000 }
    pub fn is_dir(&self) -> bool { self.mode & 0o170000 == 0o40000 }
    pub fn len(&self) -> u64 { self.len }
}
pub fn metadata<P: AsRef<Path>>(p: P) -> Result<Metadata> {
    let mut b = [0u64; 18];
    with_path(4, p.as_ref(), b.as_mut_ptr() as usize as u64, 0)?;
    Ok(Metadata { mode: b[3] as u32, len: b[6] })
}
pub fn rename<P: AsRef<Path>, Q: AsRef<Path>>(from: P, to: Q) -> Result<()> { let to = [to.as_ref().as_os_str().as_bytes(), &[0]].concat(); with_path(82, from.as_ref(), to.as_ptr() as usize as u64, 0).map(|_| ()) }
pub fn create_dir<P: AsRef<Path>>(p: P) -> Result<()> { with_path(83, p.as_ref(), 0o777, 0).map(|_| ()) }
/// Also those that it's in.
pub fn create_dir_all<P: AsRef<Path>>(p: P) -> Result<()> {
    let p = p.as_ref();
    if p.as_os_str().is_empty() || p.is_dir() { return Ok(()) }
    if let Some(up) = p.parent() { create_dir_all(up)?; }
    // Someone else can be as quick.
    create_dir(p).or_else(|e| if p.is_dir() { Ok(()) } else { Err(e) })
}
/// What is in a folder, in no order.
pub fn read_dir<P: AsRef<Path>>(p: P) -> Result<ReadDir> {
    let folder = p.as_ref().to_path_buf();
    Ok(ReadDir { file: File(with_path(2, &folder, CLOSED_FOR_OTHERS | 0o200000, 0)? as i32), folder, have: vec![0; 32768], at: 0, end: 0 })
}
pub struct ReadDir { file: File, folder: PathBuf, have: Vec<u8>, at: usize, end: usize }
pub struct DirEntry { path: PathBuf }
impl DirEntry {
    pub fn path(&self) -> PathBuf { self.path.clone() }
    pub fn file_name(&self) -> OsString { self.path.file_name().map(OsStr::to_os_string).unwrap_or_default() }
    pub fn metadata(&self) -> Result<Metadata> { metadata(&self.path) }
}
impl Iterator for ReadDir {
    type Item = Result<DirEntry>;
    fn next(&mut self) -> Option<Result<DirEntry>> {
        loop {
            if self.at >= self.end {
                self.at = 0;
                self.end = match asked(unsafe { x86_syscall(217, self.file.0 as u64, self.have.as_mut_ptr() as usize as u64, self.have.len() as u64, 0, 0, 0) }) { Ok(0) => return None, Ok(n) => n, Err(e) => return Some(Err(e)) };
            }
            // Its number, where the next one is, how long this is, of which kind it is, and its name up to a zero.
            let it = &self.have[self.at..self.end];
            self.at += u16::from_le_bytes([it[16], it[17]]) as usize;
            let name = it[19..].split(|b| *b == 0).next().unwrap_or(&[]);
            if name != b"." && name != b".." { return Some(Ok(DirEntry { path: self.folder.join(OsStr::from_bytes(name)) })) }
        }
    }
}
