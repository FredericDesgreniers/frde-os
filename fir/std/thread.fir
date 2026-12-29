//! Threads on Linux, and what each of them has for itself.
use crate::{any::Any, arch::{x86_clone, x86_fs, x86_syscall}, cell::UnsafeCell, intrinsics, marker::PhantomData, mem, rc::Rc, sync::{Arc, atomic::{AtomicU32, AtomicUsize, Ordering::*}}, time::Duration};

/// Its own address comes first, because that is all that the processor knows how to find.
#[repr(C)]
struct Own { me: *const Own, values: Vec<(*mut u8, unsafe fn(*mut u8))>, ending: bool }
static mut FIRST: Own = Own { me: 0 as *const Own, values: Vec::new(), ending: false };
pub(crate) unsafe fn first() {
    FIRST.me = &raw const FIRST;
    x86_syscall(158, 0x1002, &raw const FIRST as usize as u64, 0, 0, 0, 0);
}
fn own() -> *mut Own { unsafe { x86_fs() as usize as *mut Own } }

/// A value of which each thread has its own.
pub struct LocalKey<T> { make: fn() -> T, id: AtomicUsize }
unsafe impl<T> Sync for LocalKey<T> {}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccessError;
static KEYS: AtomicUsize = AtomicUsize::new(0);
unsafe fn done<T>(p: *mut u8) { mem::drop(Box::from_raw(p as *mut T)); }
unsafe fn nothing(_: *mut u8) {}
impl<T> LocalKey<T> {
    pub const fn new(make: fn() -> T) -> Self { LocalKey { make, id: AtomicUsize::new(0) } }
    fn get_ref(&self) -> Option<*const T> {
        let mut id = self.id.load(Acquire);
        if id == 0 {
            let new = KEYS.fetch_add(1, SeqCst) + 1;
            id = match self.id.compare_exchange(0, new, SeqCst, SeqCst) { Ok(_) => new, Err(other) => other };
        }
        unsafe {
            let me = own();
            if (*me).values.get(id - 1).is_none_or(|v| v.0.is_null()) {
                if (*me).ending { return None }
                // Making it can ask for others.
                let v = Box::into_raw(Box::new((self.make)())) as *mut u8;
                let all = &mut (*me).values;
                while all.len() < id { all.push((0 as *mut u8, nothing)); }
                all[id - 1] = (v, done::<T>);
            }
            Some((&(*me).values)[id - 1].0 as *const T)
        }
    }
    pub fn try_with<R>(&self, f: impl FnOnce(&T) -> R) -> crate::result::Result<R, AccessError> { match self.get_ref() { Some(p) => Ok(f(unsafe { &*p })), None => Err(AccessError) } }
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R { match self.try_with(f) { Ok(r) => r, Err(_) => panic!("this belonged to a thread that is ending") } }
}
impl<T> LocalKey<crate::cell::Cell<T>> {
    pub fn set(&self, v: T) { self.with(|c| c.set(v)) }
    pub fn get(&self) -> T where T: Copy { self.with(|c| c.get()) }
    pub fn take(&self) -> T where T: Default { self.with(|c| c.take()) }
    pub fn replace(&self, v: T) -> T { self.with(|c| c.replace(v)) }
}
impl<T> LocalKey<crate::cell::RefCell<T>> {
    pub fn with_borrow<R>(&self, f: impl FnOnce(&T) -> R) -> R { self.with(|c| f(&*c.borrow())) }
    pub fn with_borrow_mut<R>(&self, f: impl FnOnce(&mut T) -> R) -> R { self.with(|c| f(&mut *c.borrow_mut())) }
    pub fn take(&self) -> T where T: Default { self.with(|c| c.take()) }
    pub fn replace(&self, v: T) -> T { self.with(|c| c.replace(v)) }
}

struct Shared<T> { alive: AtomicU32, result: UnsafeCell<Option<T>> }
unsafe impl<T: Send> Sync for Shared<T> {}
unsafe impl<T: Send> Send for Shared<T> {}
struct Start { run: Option<Box<dyn FnOnce()>>, own: Own, alive: *const AtomicU32, stack: (usize, usize) }
unsafe fn enter(s: *mut Start) {
    let run = (*s).run.take().unwrap();
    run();
    (*s).own.ending = true;
    let mut i = 0;
    while i < (*s).own.values.len() { let (v, done) = (*s).own.values[i]; if !v.is_null() { (*s).own.values[i].0 = 0 as *mut u8; done(v); } i += 1; }
    (*s).own.values = Vec::new();
    x86_syscall(60, 0, 0, 0, 0, 0, 0);
}
/// Its stack, with what it starts with at the top. That's given back once the thread has ended.
struct Running { start: *mut Start, alive: *const AtomicU32 }
unsafe impl Send for Running {}
unsafe impl Sync for Running {}
impl Running {
    /// `run` can hold on to what only lives until `wait` is over.
    unsafe fn start(run: Box<dyn FnOnce()>, alive: *const AtomicU32, size: usize) -> Running {
        let n = size.next_multiple_of(4096) + 8192;
        let stack = x86_syscall(9, 0, n as u64, 3, 0x20022, !0, 0);
        if stack < 0 { panic!("there is no memory for a thread") }
        // Whoever goes on below its end stops there.
        x86_syscall(10, stack as u64, 4096, 0, 0, 0, 0);
        let top = stack as usize + n - mem::size_of::<Start>().next_multiple_of(64);
        let s = top as *mut Start;
        s.write(Start { run: Some(run), own: Own { me: 0 as *const Own, values: Vec::new(), ending: false }, alive, stack: (stack as usize, n) });
        (*s).own.me = &raw const (*s).own;
        let first = (top - 64) as *mut usize;
        first.write(s as usize);
        first.add(1).write(enter as unsafe fn(*mut Start) as usize);
        (*alive).store(1, SeqCst);
        let word = alive as *mut u32;
        if x86_clone(56, 0x3d0f00, first as usize as u64, word, word, &raw const (*s).own as usize as u64) < 0 { panic!("there can be no more threads") }
        Running { start: s, alive }
    }
    fn wait(&mut self) {
        if self.start.is_null() { return }
        unsafe {
            // Linux sets it to 0 at the very end, and wakes who waits.
            loop { let v = (*self.alive).load(SeqCst); if v == 0 { break } x86_syscall(202, self.alive as usize as u64, 0, v as u64, 0, 0, 0); }
            let (at, n) = (*self.start).stack;
            x86_syscall(11, at as u64, n as u64, 0, 0, 0, 0);
        }
        self.start = 0 as *mut Start;
    }
}

pub type Result<T> = crate::result::Result<T, Box<dyn Any + Send>>;
pub struct JoinHandle<T> { r: Running, s: Arc<Shared<T>> }
impl<T> JoinHandle<T> {
    pub fn join(mut self) -> Result<T> { self.r.wait(); Ok(unsafe { (*self.s.result.get()).take().unwrap() }) }
    pub fn is_finished(&self) -> bool { self.s.alive.load(SeqCst) == 0 }
}
unsafe fn launch<T: Send>(f: impl FnOnce() -> T + Send, size: usize) -> (Running, Arc<Shared<T>>) {
    let s = Arc::new(Shared { alive: AtomicU32::new(0), result: UnsafeCell::new(None) });
    let t = s.clone();
    let run: Box<dyn FnOnce()> = Box::new(move || { let v = f(); unsafe { *t.result.get() = Some(v); } });
    // The one that is told about the end has to be there until then.
    let alive = &raw const s.alive;
    mem::forget(s.clone());
    (Running::start(run, alive, size), s)
}
pub fn spawn<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> JoinHandle<T> { Builder::new().spawn(f).unwrap() }
#[derive(Default)]
pub struct Builder { size: Option<usize> }
impl Builder {
    pub fn new() -> Builder { Builder { size: None } }
    pub fn stack_size(self, n: usize) -> Builder { Builder { size: Some(n) } }
    pub fn name(self, _: String) -> Builder { self }
    pub fn spawn<T: Send + 'static>(self, f: impl FnOnce() -> T + Send + 'static) -> crate::result::Result<JoinHandle<T>, AccessError> { let (r, s) = unsafe { launch(f, self.size.unwrap_or(8 << 20)) }; Ok(JoinHandle { r, s }) }
}
/// Within it, threads can use what is outside of it, because it only ends after them.
pub struct Scope { all: UnsafeCell<Vec<Rc<UnsafeCell<Running>>>> }
pub struct ScopedJoinHandle<T> { r: Rc<UnsafeCell<Running>>, s: Arc<Shared<T>> }
impl<T> ScopedJoinHandle<T> { pub fn join(self) -> Result<T> { unsafe { (*self.r.get()).wait(); Ok((*self.s.result.get()).take().unwrap()) } } }
impl Scope { pub fn spawn<T: Send>(&self, f: impl FnOnce() -> T + Send) -> ScopedJoinHandle<T> { unsafe { let (r, s) = launch(f, 8 << 20); let r = Rc::new(UnsafeCell::new(r)); (*self.all.get()).push(r.clone()); ScopedJoinHandle { r, s } } } }
pub fn scope<R>(f: impl FnOnce(&Scope) -> R) -> R {
    let s = Scope { all: UnsafeCell::new(Vec::new()) };
    let r = f(&s);
    unsafe { for t in (*s.all.get()).iter() { (*t.get()).wait(); } }
    r
}
pub fn sleep(d: Duration) { let t = [d.as_secs(), d.subsec_nanos() as u64]; unsafe { x86_syscall(35, &raw const t as usize as u64, 0, 0, 0, 0, 0); } }
pub fn yield_now() { unsafe { x86_syscall(24, 0, 0, 0, 0, 0, 0); } }
pub fn available_parallelism() -> crate::result::Result<crate::num::NonZeroUsize, AccessError> { let mut set = [0u64; 16]; unsafe { x86_syscall(204, 0, 128, &raw mut set as usize as u64, 0, 0, 0); } crate::num::NonZeroUsize::new(set.iter().map(|w| w.count_ones() as usize).sum::<usize>()).ok_or(AccessError) }
