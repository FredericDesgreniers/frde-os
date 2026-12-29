use crate::{alloc::{self, Layout}, cell::Cell, ptr::{self, NonNull}, mem, fmt, ops::Deref, cmp::Ordering, hash::{Hash, Hasher}, marker::PhantomData, borrow::Cow};
struct Counts { strong: Cell<usize>, weak: Cell<usize> }
impl Counts {
    const fn new() -> Self { Counts { strong: Cell::new(1), weak: Cell::new(1) } }
    #[inline] fn up(&self) { let n = self.strong.get(); if n == usize::MAX { unsafe { crate::intrinsics::abort() } } self.strong.set(n + 1) }
    #[inline] fn down(&self) -> bool { let n = self.strong.get() - 1; self.strong.set(n); n == 0 }
    #[inline] fn weak_up(&self) { let n = self.weak.get(); if n == usize::MAX { unsafe { crate::intrinsics::abort() } } self.weak.set(n + 1) }
    #[inline] fn weak_down(&self) -> bool { let n = self.weak.get() - 1; self.weak.set(n); n == 0 }
    fn upgrade(&self) -> bool { if self.strong.get() == 0 { return false } self.up(); true }
    fn strong(&self) -> usize { self.strong.get() }
    fn weak(&self) -> usize { self.weak.get() }
}
/// Makes a pointer that is shared and counted: `Rc` here, and `Arc` in `sync` with counts that threads can share.
macro_rules! counted {
    ($lang:literal $Rc:ident $Weak:ident $Inner:ident $Counts:ident) => {
        // The counts come first, so that they are found without knowing how large the value is.
        #[repr(C)]
        struct $Inner<T: ?Sized> { n: $Counts, v: T }
        #[lang = $lang]
        pub struct $Rc<T: ?Sized> { p: NonNull<$Inner<T>>, of: PhantomData<T> }
        pub struct $Weak<T: ?Sized> { p: NonNull<$Inner<T>> }
        impl<T> $Rc<T> {
            pub fn new(v: T) -> $Rc<T> { unsafe { let p = alloc::must(Layout::new::<$Inner<T>>()) as *mut $Inner<T>; p.write($Inner { n: $Counts::new(), v }); $Rc { p: NonNull::new_unchecked(p), of: PhantomData } } }
            pub fn new_cyclic(f: impl FnOnce(&$Weak<T>) -> T) -> $Rc<T> {
                unsafe {
                    let p = alloc::must(Layout::new::<$Inner<T>>()) as *mut $Inner<T>;
                    (&raw mut (*p).n).write($Counts { strong: Default::default(), weak: From::from(1) });
                    let w = $Weak { p: NonNull::new_unchecked(p) };
                    let v = f(&w);
                    (&raw mut (*p).v).write(v);
                    (*p).n.up();
                    mem::forget(w);
                    $Rc { p: NonNull::new_unchecked(p), of: PhantomData }
                }
            }
            pub fn try_unwrap(me: $Rc<T>) -> Result<T, $Rc<T>> { unsafe { let p = me.p.as_ptr(); if (*p).n.strong() != 1 { return Err(me) } let v = (&raw const (*p).v).read(); (*p).n.down(); if (*p).n.weak_down() { alloc::free(p as *mut u8, Layout::new::<$Inner<T>>()) } mem::forget(me); Ok(v) } }
            pub fn into_inner(me: $Rc<T>) -> Option<T> { $Rc::try_unwrap(me).ok() }
            pub fn unwrap_or_clone(me: $Rc<T>) -> T where T: Clone { $Rc::try_unwrap(me).unwrap_or_else(|me| (*me).clone()) }
        }
        impl<T: ?Sized> $Rc<T> {
            #[inline] fn inner(&self) -> &$Inner<T> { unsafe { &*self.p.as_ptr() } }
            #[inline] pub fn strong_count(me: &$Rc<T>) -> usize { me.inner().n.strong() }
            #[inline] pub fn weak_count(me: &$Rc<T>) -> usize { me.inner().n.weak() - 1 }
            #[inline] pub fn ptr_eq(a: &$Rc<T>, b: &$Rc<T>) -> bool { ptr::eq(a.p.as_ptr() as *const $Inner<T>, b.p.as_ptr() as *const $Inner<T>) }
            #[inline] pub fn as_ptr(me: &$Rc<T>) -> *const T { &me.inner().v }
            /// It's never given back then.
            pub fn into_raw(me: $Rc<T>) -> *const T { let p = $Rc::as_ptr(&me); mem::forget(me); p }
            pub fn downgrade(me: &$Rc<T>) -> $Weak<T> { me.inner().n.weak_up(); $Weak { p: me.p } }
            pub fn get_mut(me: &mut $Rc<T>) -> Option<&mut T> { let n = &me.inner().n; if n.strong() == 1 && n.weak() == 1 { Some(unsafe { &mut (*me.p.as_ptr()).v }) } else { None } }
        }
        impl<T: Clone> $Rc<T> { pub fn make_mut(me: &mut $Rc<T>) -> &mut T { if $Rc::get_mut(me).is_none() { let v = (**me).clone(); *me = $Rc::new(v); } unsafe { &mut (*me.p.as_ptr()).v } } }
        impl<T: Clone> $Rc<[T]> { pub fn make_mut(me: &mut $Rc<[T]>) -> &mut [T] { if $Rc::get_mut(me).is_none() { *me = $Rc::from(&me[..]); } unsafe { &mut (*me.p.as_ptr()).v } } }
        #[may_dangle]
        unsafe impl<T: ?Sized> Drop for $Rc<T> {
            #[inline]
            fn drop(&mut self) { unsafe { let p = self.p.as_ptr(); if (*p).n.down() { let l = Layout::for_value(&*p); (&raw mut (*p).v).drop_in_place(); if (*p).n.weak_down() { alloc::dealloc(p as *mut u8, l) } } } }
        }
        unsafe impl<T: ?Sized> Drop for $Weak<T> { fn drop(&mut self) { unsafe { let p = self.p.as_ptr(); if self.dangles() { return } if (*p).n.weak_down() { alloc::dealloc(p as *mut u8, Layout::for_value(&*p)) } } } }
        impl<T> $Weak<T> { pub const fn new() -> $Weak<T> { $Weak { p: unsafe { NonNull::new_unchecked(!0usize as *mut $Inner<T>) } } } }
        impl<T: ?Sized> $Weak<T> {
            /// Made by `new`, so there was never anything there.
            fn dangles(&self) -> bool { self.p.as_ptr() as *const u8 as usize == !0 }
            pub fn upgrade(&self) -> Option<$Rc<T>> { if !self.dangles() && unsafe { (*self.p.as_ptr()).n.upgrade() } { Some($Rc { p: self.p, of: PhantomData }) } else { None } }
            pub fn strong_count(&self) -> usize { if self.dangles() { 0 } else { unsafe { (*self.p.as_ptr()).n.strong() } } }
            pub fn ptr_eq(&self, o: &$Weak<T>) -> bool { ptr::eq(self.p.as_ptr() as *const $Inner<T>, o.p.as_ptr() as *const $Inner<T>) }
        }
        impl<T> Default for $Weak<T> { fn default() -> Self { $Weak::new() } }
        impl<T: ?Sized> Clone for $Weak<T> { fn clone(&self) -> Self { if !self.dangles() { unsafe { (*self.p.as_ptr()).n.weak_up() } } $Weak { p: self.p } } }
        impl<T: ?Sized> fmt::Debug for $Weak<T> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("(Weak)") } }
        impl<T: ?Sized> Clone for $Rc<T> { #[inline] fn clone(&self) -> Self { self.inner().n.up(); $Rc { p: self.p, of: PhantomData } } }
        impl<T: ?Sized> Deref for $Rc<T> { type Target = T; #[inline] fn deref(&self) -> &T { &self.inner().v } }
        impl<T: ?Sized> AsRef<T> for $Rc<T> { fn as_ref(&self) -> &T { &**self } }
        impl<T: Default> Default for $Rc<T> { fn default() -> Self { $Rc::new(T::default()) } }
        impl Default for $Rc<str> { fn default() -> Self { $Rc::from("") } }
        impl<T> Default for $Rc<[T]> { fn default() -> Self { $Rc::from(Vec::new()) } }
        impl<T: PartialEq + ?Sized> PartialEq for $Rc<T> { #[inline] fn eq(&self, o: &Self) -> bool { **self == **o } }
        impl<T: Eq + ?Sized> Eq for $Rc<T> {}
        impl<T: PartialOrd + ?Sized> PartialOrd for $Rc<T> { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { (**self).partial_cmp(&**o) } }
        impl<T: Ord + ?Sized> Ord for $Rc<T> { fn cmp(&self, o: &Self) -> Ordering { (**self).cmp(&**o) } }
        impl<T: Hash + ?Sized> Hash for $Rc<T> { fn hash<H: Hasher>(&self, h: &mut H) { (**self).hash(h) } }
        impl<T: fmt::Debug + ?Sized> fmt::Debug for $Rc<T> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { (**self).fmt(f) } }
        impl<T: fmt::Display + ?Sized> fmt::Display for $Rc<T> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { (**self).fmt(f) } }
        impl<T> From<T> for $Rc<T> { fn from(v: T) -> Self { $Rc::new(v) } }
        impl<T> $Rc<[T]> {
            /// Moves this many values from there.
            unsafe fn take(from: *const T, n: usize) -> $Rc<[T]> {
                let l = Layout::new::<$Inner<[T; 0]>>();
                let l = match mem::size_of::<T>().checked_mul(n) { Some(s) if s < isize::MAX as usize - 64 => Layout::from_size_align_unchecked((l.size() + s).next_multiple_of(l.align()), l.align()), _ => panic!("capacity overflow") };
                let p = alloc::must(l);
                let q = ptr::slice_from_raw_parts_mut(p as *mut T, n) as *mut $Inner<[T]>;
                (&raw mut (*q).n).write($Counts::new());
                ptr::copy_nonoverlapping(from, &raw mut (*q).v as *mut T, n);
                $Rc { p: NonNull::new_unchecked(q), of: PhantomData }
            }
        }
        impl<T> From<Vec<T>> for $Rc<[T]> { fn from(mut v: Vec<T>) -> Self { unsafe { let r = $Rc::take(v.as_ptr(), v.len()); v.set_len(0); r } } }
        impl<T: Clone> From<&[T]> for $Rc<[T]> { fn from(s: &[T]) -> Self { $Rc::from(s.to_vec()) } }
        impl<T, const N: usize> From<[T; N]> for $Rc<[T]> { fn from(s: [T; N]) -> Self { let s = mem::ManuallyDrop::new(s); unsafe { $Rc::take(&*s as *const [T; N] as *const T, N) } } }
        impl From<&str> for $Rc<str> { fn from(s: &str) -> Self { unsafe { let r = $Rc::take(s.as_ptr(), s.len()); let p = r.p.as_ptr() as *mut $Inner<str>; mem::forget(r); $Rc { p: NonNull::new_unchecked(p), of: PhantomData } } } }
        impl From<String> for $Rc<str> { fn from(s: String) -> Self { $Rc::from(s.as_str()) } }
        impl From<Box<str>> for $Rc<str> { fn from(s: Box<str>) -> Self { $Rc::from(&*s) } }
        impl From<Cow<str>> for $Rc<str> { fn from(s: Cow<str>) -> Self { $Rc::from(&*s) } }
        impl<T> From<Box<T>> for $Rc<T> { fn from(b: Box<T>) -> Self { $Rc::new(*b) } }
        impl<T> FromIterator<T> for $Rc<[T]> { fn from_iter<I: IntoIterator<Item = T>>(i: I) -> Self { $Rc::from(i.into_iter().collect::<Vec<T>>()) } }
    };
}
pub(crate) use counted;
counted!("rc" Rc Weak Inner Counts);
