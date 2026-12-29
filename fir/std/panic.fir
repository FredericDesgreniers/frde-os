/// Goes on with what stopped another thread. Here a thread that panics ends the whole program, so there is never anything.
pub fn resume_unwind(_: Box<dyn crate::any::Any + Send>) -> ! { panic!("another thread stopped") }
/// What went wrong, and where.
pub struct PanicInfo { pub message: crate::fmt::Arguments, pub file: &static str, pub line: u32 }
impl PanicInfo {
    pub fn message(&self) -> &crate::fmt::Arguments { &self.message }
    pub fn location(&self) -> Option<Location> { Some(Location { file: self.file, line: self.line }) }
}
#[derive(Clone, Copy, Debug)]
pub struct Location { file: &static str, line: u32 }
impl Location { pub fn file(&self) -> &static str { self.file } pub fn line(&self) -> u32 { self.line } }
