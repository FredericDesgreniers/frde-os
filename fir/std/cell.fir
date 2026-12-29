use crate::{fmt, mem, ops::{Deref, DerefMut}, cmp::Ordering};
/// The only place from which something can be changed through a reference that is shared.
#[lang = "unsafe_cell"]
pub struct UnsafeCell<T: ?Sized> { v: T }
impl<T: ?Sized> !Sync for UnsafeCell<T> {}
impl<T: ?Sized> UnsafeCell<T> { #[inline] pub const fn get(&self) -> *mut T { &self.v as *const T as *mut T } #[inline] pub fn get_mut(&mut self) -> &mut T { &mut self.v } }
impl<T> UnsafeCell<T> { #[inline] pub const fn new(v: T) -> Self { UnsafeCell { v } } #[inline] pub fn into_inner(self) -> T { self.v } }

pub struct Cell<T: ?Sized> { v: UnsafeCell<T> }
impl<T: ?Sized> Cell<T> { #[inline] pub fn from_mut(v: &mut T) -> &Cell<T> { unsafe { &*(v as *mut T as *const Cell<T>) } } #[inline] pub fn as_ptr(&self) -> *mut T { self.v.get() } }
impl<T> Cell<[T]> { #[inline] pub fn as_slice_of_cells(&self) -> &[Cell<T>] { unsafe { &*(self as *const Cell<[T]> as *const [Cell<T>]) } } }
impl<T> Cell<T> {
    #[inline] pub const fn new(v: T) -> Self { Cell { v: UnsafeCell::new(v) } }
    #[inline] pub fn set(&self, v: T) { self.replace(v); }
    #[inline] pub fn replace(&self, v: T) -> T { unsafe { mem::replace(&mut *self.v.get(), v) } }
    #[inline] pub fn get(&self) -> T where T: Copy { unsafe { *self.v.get() } }
    #[inline] pub fn take(&self) -> T where T: Default { self.replace(T::default()) }
    #[inline] pub fn into_inner(self) -> T { self.v.into_inner() }
    #[inline] pub fn get_mut(&mut self) -> &mut T { self.v.get_mut() }
    #[inline] pub fn update(&self, f: impl FnOnce(T) -> T) where T: Copy { self.set(f(self.get())) }
}
impl<T: Copy> Clone for Cell<T> { fn clone(&self) -> Self { Cell::new(self.get()) } }
impl<T: Default> Default for Cell<T> { fn default() -> Self { Cell::new(T::default()) } }
impl<T: Copy + PartialEq> PartialEq for Cell<T> { fn eq(&self, o: &Self) -> bool { self.get() == o.get() } }
impl<T: Copy + fmt::Debug> fmt::Debug for Cell<T> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.debug_struct("Cell").field("value", &self.get()).finish() } }

/// Checks while it runs that nobody else looks at what is being changed.
pub struct RefCell<T: ?Sized> { out: Cell<isize>, v: UnsafeCell<T> }
impl<T> RefCell<T> {
    #[inline] pub const fn new(v: T) -> Self { RefCell { out: Cell::new(0), v: UnsafeCell::new(v) } }
    #[inline] pub fn into_inner(self) -> T { self.v.into_inner() }
    pub fn replace(&self, v: T) -> T { mem::replace(&mut *self.borrow_mut(), v) }
    pub fn take(&self) -> T where T: Default { self.replace(T::default()) }
}
impl<T: ?Sized> RefCell<T> {
    #[inline] pub fn borrow(&self) -> Ref<T> { match self.try_borrow() { Ok(r) => r, Err(_) => panic!("already mutably borrowed") } }
    #[inline] pub fn borrow_mut(&self) -> RefMut<T> { match self.try_borrow_mut() { Ok(r) => r, Err(_) => panic!("already borrowed") } }
    #[inline] pub fn try_borrow(&self) -> Result<Ref<T>, BorrowError> { let n = self.out.get(); if n < 0 { return Err(BorrowError) } self.out.set(n + 1); Ok(Ref { v: unsafe { &*self.v.get() }, out: &self.out }) }
    #[inline] pub fn try_borrow_mut(&self) -> Result<RefMut<T>, BorrowError> { if self.out.get() != 0 { return Err(BorrowError) } self.out.set(-1); Ok(RefMut { v: unsafe { &mut *self.v.get() }, out: &self.out }) }
    #[inline] pub fn get_mut(&mut self) -> &mut T { self.v.get_mut() }
}
#[derive(Debug, Clone, Copy)]
pub struct BorrowError;
pub type BorrowMutError = BorrowError;
pub struct Ref<T: ?Sized> { v: &T, out: &Cell<isize> }
pub struct RefMut<T: ?Sized> { v: &mut T, out: &Cell<isize> }
impl<T: ?Sized> Drop for Ref<T> { #[inline] fn drop(&mut self) { self.out.set(self.out.get() - 1) } }
impl<T: ?Sized> Drop for RefMut<T> { #[inline] fn drop(&mut self) { self.out.set(0) } }
impl<T: ?Sized> Deref for Ref<T> { type Target = T; #[inline] fn deref(&self) -> &T { self.v } }
impl<T: ?Sized> Deref for RefMut<T> { type Target = T; #[inline] fn deref(&self) -> &T { self.v } }
impl<T: ?Sized> DerefMut for RefMut<T> { #[inline] fn deref_mut(&mut self) -> &mut T { self.v } }
impl<T: ?Sized> Ref<T> {
    pub fn map<U: ?Sized>(me: Ref<T>, f: impl FnOnce(&T) -> &U) -> Ref<U> { let (v, out) = (me.v, me.out); mem::forget(me); Ref { v: f(v), out } }
    pub fn clone(me: &Ref<T>) -> Ref<T> { me.out.set(me.out.get() + 1); Ref { v: me.v, out: me.out } }
}
impl<T: Clone> Clone for RefCell<T> { fn clone(&self) -> Self { RefCell::new(self.borrow().clone()) } }
impl<T: Default> Default for RefCell<T> { fn default() -> Self { RefCell::new(T::default()) } }
impl<T: PartialEq + ?Sized> PartialEq for RefCell<T> { fn eq(&self, o: &Self) -> bool { *self.borrow() == *o.borrow() } }
impl<T: fmt::Debug + ?Sized> fmt::Debug for RefCell<T> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("RefCell { value: ")?; match self.try_borrow() { Ok(v) => (*v).fmt(f)?, Err(_) => f.write_str("<borrowed>")? } f.write_str(" }") } }
impl<T: fmt::Debug + ?Sized> fmt::Debug for Ref<T> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { (**self).fmt(f) } }
impl<T: fmt::Display + ?Sized> fmt::Display for Ref<T> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { (**self).fmt(f) } }
impl<T: fmt::Debug + ?Sized> fmt::Debug for RefMut<T> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { (**self).fmt(f) } }

pub struct OnceCell<T> { v: UnsafeCell<Option<T>> }
impl<T> OnceCell<T> {
    #[inline] pub const fn new() -> Self { OnceCell { v: UnsafeCell::new(None) } }
    #[inline] pub fn get(&self) -> Option<&T> { unsafe { (*self.v.get()).as_ref() } }
    #[inline] pub fn get_mut(&mut self) -> Option<&mut T> { self.v.get_mut().as_mut() }
    pub fn set(&self, v: T) -> Result<(), T> { if self.get().is_some() { return Err(v) } unsafe { *self.v.get() = Some(v) }; Ok(()) }
    pub fn get_or_init(&self, f: impl FnOnce() -> T) -> &T {
        if let Some(v) = self.get() { return v }
        let v = f();
        if self.set(v).is_err() { panic!("this was filled while it was being filled") }
        self.get().unwrap()
    }
    pub fn into_inner(self) -> Option<T> { self.v.into_inner() }
    pub fn take(&mut self) -> Option<T> { self.v.get_mut().take() }
}
impl<T> Default for OnceCell<T> { fn default() -> Self { OnceCell::new() } }
impl<T: Clone> Clone for OnceCell<T> { fn clone(&self) -> Self { OnceCell { v: UnsafeCell::new(self.get().cloned()) } } }
impl<T: PartialEq> PartialEq for OnceCell<T> { fn eq(&self, o: &Self) -> bool { self.get() == o.get() } }
impl<T: fmt::Debug> fmt::Debug for OnceCell<T> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.debug_tuple("OnceCell").field(&self.get()).finish() } }
impl<T> From<T> for OnceCell<T> { fn from(v: T) -> Self { OnceCell { v: UnsafeCell::new(Some(v)) } } }
impl<T> From<T> for RefCell<T> { fn from(v: T) -> Self { RefCell::new(v) } }
impl<T> From<T> for Cell<T> { fn from(v: T) -> Self { Cell::new(v) } }
