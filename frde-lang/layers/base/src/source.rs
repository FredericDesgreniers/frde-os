use super::keep;
use std::{
    fmt,
    sync::{
        atomic::{AtomicU32, Ordering::*},
        RwLock,
    },
};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, PartialOrd, Ord)]
pub struct Span(pub u32);

pub struct File {
    pub path: String,
    pub text: &'static str,
    pub start: u32,
    lines: std::sync::OnceLock<Vec<u32>>,
}
static FILES: RwLock<Vec<&'static File>> = RwLock::new(Vec::new());
static NEXT_START: AtomicU32 = AtomicU32::new(1);

pub fn add_file(path: &str, text: String) -> &'static File {
    let start = NEXT_START.fetch_add(text.len() as u32 + 2, Relaxed);
    let f = keep(File { path: path.into(), text: text.leak(), start, lines: Default::default() });
    FILES.write().unwrap().push(f);
    f
}
pub fn files() -> Vec<&'static File> {
    let mut l = FILES.read().unwrap().clone();
    l.sort_by_key(|f| f.start);
    l
}
pub fn file_of(s: Span) -> Option<&'static File> {
    let files = FILES.read().unwrap();
    files.iter().find(|f| f.start <= s.0 && s.0 <= f.start + f.text.len() as u32 + 1).copied()
}
impl Span {
    pub fn place(self) -> (&'static str, u32, u32) {
        let Some(f) = file_of(self) else { return ("?", 0, 0) };
        let at = self.0 - f.start;
        let lines = f.lines.get_or_init(|| std::iter::once(0).chain(f.text.bytes().enumerate().filter(|(_, b)| *b == b'\n').map(|(i, _)| i as u32 + 1)).collect());
        let l = lines.partition_point(|s| *s <= at) - 1;
        (&f.path, l as u32 + 1, at - lines[l] + 1)
    }
}
pub static LIBRARY: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
pub fn in_library(at: Span) -> bool {
    file_of(at).is_some_and(|f| library_folder().is_some_and(|l| std::path::Path::new(&f.path).starts_with(l)))
}
fn library_folder() -> Option<&'static std::path::Path> {
    LIBRARY.get()?.parent()
}
pub fn short(path: &str) -> &str {
    if let Some((_, rest)) = path.split_once("/registry/src/") {
        return rest.split_once('/').map_or(rest, |r| r.1);
    }
    if let Some(rest) = library_folder().and_then(|p| path.strip_prefix(p.parent()?.to_str()?)) {
        return rest.trim_start_matches('/');
    }
    let own = path.trim_start_matches("../");
    if own.starts_with('/') { own.rsplit('/').next().unwrap_or(own) } else { own }
}
impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let (file, line, column) = self.place();
        write!(f, "{file}:{line}:{column}")
    }
}
impl fmt::Debug for Span {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{self}")
    }
}
