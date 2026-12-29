use crate::{cell::UnsafeCell, ops::*, fmt};
pub mod atomic {
    use crate::{intrinsics as i, cell::UnsafeCell, fmt};
    /// All of them are as strong as `SeqCst` here. On x86 that costs a store something, and a load nothing.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum Ordering { Relaxed, Release, Acquire, AcqRel, SeqCst }
    macro_rules! atomics { ($($n:ident $t:ty)*) => { $(
        pub struct $n { v: UnsafeCell<$t> }
        unsafe impl Sync for $n {}
        impl $n {
            #[inline] pub const fn new(v: $t) -> Self { $n { v: UnsafeCell::new(v) } }
            #[inline] pub fn load(&self, _: Ordering) -> $t { unsafe { i::atomic_load(self.v.get() as *const $t) } }
            #[inline] pub fn store(&self, v: $t, o: Ordering) { unsafe { if let Ordering::SeqCst = o { i::atomic_swap(self.v.get(), v); } else { i::atomic_store(self.v.get(), v) } } }
            #[inline] pub fn swap(&self, v: $t, _: Ordering) -> $t { unsafe { i::atomic_swap(self.v.get(), v) } }
            #[inline] pub fn compare_exchange(&self, old: $t, new: $t, _: Ordering, _: Ordering) -> Result<$t, $t> { let was = unsafe { i::atomic_cas(self.v.get(), old, new) }; if was == old { Ok(was) } else { Err(was) } }
            #[inline] pub fn compare_exchange_weak(&self, old: $t, new: $t, a: Ordering, b: Ordering) -> Result<$t, $t> { self.compare_exchange(old, new, a, b) }
            pub fn fetch_update(&self, _: Ordering, _: Ordering, mut f: impl FnMut($t) -> Option<$t>) -> Result<$t, $t> { let mut v = self.load(Ordering::SeqCst); while let Some(n) = f(v) { match self.compare_exchange(v, n, Ordering::SeqCst, Ordering::SeqCst) { Ok(v) => return Ok(v), Err(now) => v = now } } Err(v) }
            #[inline] pub fn get_mut(&mut self) -> &mut $t { self.v.get_mut() }
            #[inline] pub fn into_inner(self) -> $t { self.v.into_inner() }
            #[inline] pub fn as_ptr(&self) -> *mut $t { self.v.get() }
        }
        impl fmt::Debug for $n { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { self.load(Ordering::SeqCst).fmt(f) } }
    )* } }
    atomics!(AtomicU8 u8 AtomicU16 u16 AtomicU32 u32 AtomicU64 u64 AtomicUsize usize AtomicI8 i8 AtomicI16 i16 AtomicI32 i32 AtomicI64 i64 AtomicIsize isize AtomicBool bool);
    macro_rules! numbers { ($($n:ident $t:ty)*) => { $(
        impl $n {
            #[inline] pub fn fetch_add(&self, v: $t, _: Ordering) -> $t { unsafe { i::atomic_add(self.v.get(), v) } }
            #[inline] pub fn fetch_sub(&self, v: $t, _: Ordering) -> $t { unsafe { i::atomic_add(self.v.get(), i::sub_wrap(0, v)) } }
            #[inline] pub fn fetch_max(&self, v: $t, o: Ordering) -> $t { self.fetch_update(o, o, |x| Some(x.max(v))).unwrap() }
            #[inline] pub fn fetch_min(&self, v: $t, o: Ordering) -> $t { self.fetch_update(o, o, |x| Some(x.min(v))).unwrap() }
            #[inline] pub fn fetch_or(&self, v: $t, o: Ordering) -> $t { self.fetch_update(o, o, |x| Some(x | v)).unwrap() }
            #[inline] pub fn fetch_and(&self, v: $t, o: Ordering) -> $t { self.fetch_update(o, o, |x| Some(x & v)).unwrap() }
        }
        impl Default for $n { fn default() -> Self { $n::new(0) } }
        impl From<$t> for $n { fn from(v: $t) -> Self { $n::new(v) } }
    )* } }
    numbers!(AtomicU8 u8 AtomicU16 u16 AtomicU32 u32 AtomicU64 u64 AtomicUsize usize AtomicI8 i8 AtomicI16 i16 AtomicI32 i32 AtomicI64 i64 AtomicIsize isize);
    impl Default for AtomicBool { fn default() -> Self { AtomicBool::new(false) } }
    impl AtomicBool { pub fn fetch_or(&self, v: bool, o: Ordering) -> bool { self.fetch_update(o, o, |x| Some(x | v)).unwrap() } pub fn fetch_and(&self, v: bool, o: Ordering) -> bool { self.fetch_update(o, o, |x| Some(x & v)).unwrap() } }
    pub struct AtomicPtr<T> { v: UnsafeCell<*mut T> }
    unsafe impl<T> Sync for AtomicPtr<T> {}
    unsafe impl<T> Send for AtomicPtr<T> {}
    impl<T> AtomicPtr<T> {
        pub const fn new(p: *mut T) -> Self { AtomicPtr { v: UnsafeCell::new(p) } }
        pub fn load(&self, _: Ordering) -> *mut T { unsafe { i::atomic_load(self.v.get() as *const *mut T) } }
        pub fn store(&self, p: *mut T, _: Ordering) { unsafe { i::atomic_swap(self.v.get(), p); } }
        pub fn swap(&self, p: *mut T, _: Ordering) -> *mut T { unsafe { i::atomic_swap(self.v.get(), p) } }
    }
    pub fn fence(_: Ordering) { unsafe { i::atomic_fence() } }
    pub fn compiler_fence(_: Ordering) { unsafe { i::compiler_fence() } }
}
use atomic::{AtomicBool, AtomicUsize, Ordering::{SeqCst, Relaxed}};
use crate::{alloc::{self, Layout}, ptr::{self, NonNull}, mem, cmp::Ordering, hash::{Hash, Hasher}, marker::PhantomData, borrow::Cow};
struct Shared { strong: AtomicUsize, weak: AtomicUsize }
impl Shared {
    const fn new() -> Self { Shared { strong: AtomicUsize::new(1), weak: AtomicUsize::new(1) } }
    // So many can only be there if they are forgotten in a loop. Stopping is the only safe way out.
    #[inline] fn up(&self) { if self.strong.fetch_add(1, Relaxed) > isize::MAX as usize { unsafe { crate::intrinsics::abort() } } }
    #[inline] fn down(&self) -> bool { self.strong.fetch_sub(1, SeqCst) == 1 }
    #[inline] fn weak_up(&self) { if self.weak.fetch_add(1, Relaxed) > isize::MAX as usize { unsafe { crate::intrinsics::abort() } } }
    #[inline] fn weak_down(&self) -> bool { self.weak.fetch_sub(1, SeqCst) == 1 }
    fn upgrade(&self) -> bool { self.strong.fetch_update(SeqCst, SeqCst, |n| if n == 0 { None } else { Some(n + 1) }).is_ok() }
    fn strong(&self) -> usize { self.strong.load(SeqCst) }
    fn weak(&self) -> usize { self.weak.load(SeqCst) }
}
crate::rc::counted!("arc" Arc Weak SharedInner Shared);
unsafe impl<T: Send + Sync + ?Sized> Send for Arc<T> {}
unsafe impl<T: Send + Sync + ?Sized> Sync for Arc<T> {}

/// Lets one at a time in. Whoever has to wait spins.
pub struct Mutex<T: ?Sized> { taken: AtomicBool, v: UnsafeCell<T> }
unsafe impl<T: Send + ?Sized> Sync for Mutex<T> {}
unsafe impl<T: Send + ?Sized> Send for Mutex<T> {}
pub struct MutexGuard<T: ?Sized> { m: &Mutex<T>, of: PhantomData<*const u8> }
/// Never happens, because a panic with the lock held ends the program.
pub struct PoisonError<G> { of: G }
impl<G> PoisonError<G> { pub fn into_inner(self) -> G { self.of } }
impl<G> fmt::Debug for PoisonError<G> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("PoisonError") } }
#[derive(Debug)]
pub enum TryLockError { WouldBlock }
impl<T> Mutex<T> { pub const fn new(v: T) -> Self { Mutex { taken: AtomicBool::new(false), v: UnsafeCell::new(v) } } pub fn into_inner(self) -> Result<T, PoisonError<T>> { Ok(self.v.into_inner()) } }
impl<T: ?Sized> Mutex<T> {
    pub fn lock(&self) -> Result<MutexGuard<T>, PoisonError<MutexGuard<T>>> { while self.taken.swap(true, SeqCst) { while self.taken.load(Relaxed) { crate::hint::spin_loop() } } Ok(MutexGuard { m: self, of: PhantomData }) }
    pub fn try_lock(&self) -> Result<MutexGuard<T>, TryLockError> { if self.taken.swap(true, SeqCst) { Err(TryLockError::WouldBlock) } else { Ok(MutexGuard { m: self, of: PhantomData }) } }
}
impl<T: ?Sized> Drop for MutexGuard<T> { fn drop(&mut self) { self.m.taken.store(false, SeqCst) } }
impl<T: ?Sized> Deref for MutexGuard<T> { type Target = T; fn deref(&self) -> &T { unsafe { &*self.m.v.get() } } }
impl<T: ?Sized> DerefMut for MutexGuard<T> { fn deref_mut(&mut self) -> &mut T { unsafe { &mut *self.m.v.get() } } }
/// Is filled once, by whoever comes first.
pub struct OnceLock<T> { state: Mutex<()>, full: AtomicBool, v: UnsafeCell<Option<T>> }
unsafe impl<T: Send + Sync> Sync for OnceLock<T> {}
unsafe impl<T: Send> Send for OnceLock<T> {}
impl<T> OnceLock<T> {
    pub const fn new() -> Self { OnceLock { state: Mutex::new(()), full: AtomicBool::new(false), v: UnsafeCell::new(None) } }
    pub fn get(&self) -> Option<&T> { if self.full.load(SeqCst) { unsafe { (*self.v.get()).as_ref() } } else { None } }
    pub fn set(&self, v: T) -> Result<(), T> { let _one = self.state.lock(); if self.get().is_some() { return Err(v) } unsafe { *self.v.get() = Some(v); } self.full.store(true, SeqCst); Ok(()) }
    pub fn get_or_init(&self, f: impl FnOnce() -> T) -> &T { if let Some(v) = self.get() { return v } { let _one = self.state.lock(); if self.get().is_none() { let v = f(); unsafe { *self.v.get() = Some(v); } self.full.store(true, SeqCst); } } self.get().unwrap() }
}

impl<T: fmt::Display + ?Sized> fmt::Display for MutexGuard<T> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { (**self).fmt(f) } }
impl<T: fmt::Debug + ?Sized> fmt::Debug for MutexGuard<T> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { (**self).fmt(f) } }
impl<T: Default> Default for Mutex<T> { fn default() -> Self { Mutex::new(T::default()) } }
