//! What a program was started with.
/// The words after which it was started, its own name first.
pub fn args() -> Args { Args(0) }
pub struct Args(usize);
impl Iterator for Args { type Item = String; fn next(&mut self) -> Option<String> { let a = crate::rt::arg(self.0)?; self.0 += 1; Some(a.into()) } }
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum VarError { NotPresent, NotUnicode }
impl crate::fmt::Display for VarError { fn fmt(&self, f: &mut crate::fmt::Formatter) -> crate::fmt::Result { f.write_str(match self { VarError::NotPresent => "environment variable not found", VarError::NotUnicode => "environment variable was not valid unicode" }) } }
impl crate::error::Error for VarError {}
/// As they were when the program started.
pub fn vars() -> crate::vec::IntoIter<(String, String)> {
    let all = crate::fs::read("/proc/self/environ").unwrap_or_default();
    let one = |l: &[u8]| { let i = l.iter().position(|b| *b == b'=')?; Some((String::from_utf8(l[..i].to_vec()).ok()?, String::from_utf8(l[i + 1..].to_vec()).ok()?)) };
    all.split(|b| *b == 0).filter_map(one).collect::<Vec<_>>().into_iter()
}
/// As it was when the program started.
pub fn var(name: &str) -> Result<String, VarError> {
    let all = crate::fs::read("/proc/self/environ").map_err(|_| VarError::NotPresent)?;
    for line in all.split(|b| *b == 0) {
        if let Some(v) = line.strip_prefix(name.as_bytes()).and_then(|v| v.strip_prefix(b"=")) {
            return String::from_utf8(v.to_vec()).map_err(|_| VarError::NotUnicode)
        }
    }
    Err(VarError::NotPresent)
}
