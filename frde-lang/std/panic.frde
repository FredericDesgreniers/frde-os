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
impl crate::fmt::Display for PanicInfo {
    fn fmt(&self, f: &mut crate::fmt::Formatter<'_>) -> crate::fmt::Result { write!(f, "panicked at {}:{}:\n{}", self.file, self.line, self.message) }
}
pub type PanicHookInfo = PanicInfo;
type Hook = Box<dyn Fn(&PanicInfo) + Send + Sync>;
static HOOK: crate::sync::Mutex<Option<Hook>> = crate::sync::Mutex::new(None);
/// Is told about the panic before the program ends.
pub fn set_hook(f: Hook) { *HOOK.lock().unwrap() = Some(f); }
/// Whether someone wanted to know. Only once, so that a panic in there ends the program too.
pub(crate) fn hooked(i: &PanicInfo) -> bool {
    let f = HOOK.lock().unwrap().take();
    match f { Some(f) => { f(i); true } None => false }
}
