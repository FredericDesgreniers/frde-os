use crate::{fmt, intrinsics};
pub fn type_name<T: ?Sized>() -> &static str { unsafe { crate::intrinsics::type_name::<T>() } }
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct TypeId(u64);
impl TypeId { pub fn of<T: ?Sized + 'static>() -> TypeId { TypeId(unsafe { intrinsics::type_id::<T>() }) } }
/// Something of which only the program knows what it is.
pub trait Any { fn type_id(&self) -> TypeId; }
impl<T: 'static> Any for T { fn type_id(&self) -> TypeId { TypeId::of::<T>() } }
impl fmt::Debug for dyn Any { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("Any { .. }") } }
impl fmt::Debug for dyn Any + Send { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("Any { .. }") } }
impl dyn Any + Send {
    pub fn is<T: 'static>(&self) -> bool { (self as &dyn Any).is::<T>() }
    pub fn downcast_ref<T: 'static>(&self) -> Option<&T> { (self as &dyn Any).downcast_ref::<T>() }
    pub fn downcast_mut<T: 'static>(&mut self) -> Option<&mut T> { (self as &mut dyn Any).downcast_mut::<T>() }
}
impl dyn Any {
    pub fn is<T: 'static>(&self) -> bool { self.type_id() == TypeId::of::<T>() }
    pub fn downcast_ref<T: 'static>(&self) -> Option<&T> { if self.is::<T>() { Some(unsafe { &*(self as *const dyn Any as *const T) }) } else { None } }
    pub fn downcast_mut<T: 'static>(&mut self) -> Option<&mut T> { if self.is::<T>() { Some(unsafe { &mut *(self as *mut dyn Any as *mut T) }) } else { None } }
}
