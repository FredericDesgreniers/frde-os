pub use self::Layout_ as Layout;
pub use crate::rt::System;
/// Where memory comes from. A program says which one with `#[global_allocator]`.
#[lang = "global_alloc"]
pub unsafe trait GlobalAlloc {
    unsafe fn alloc(&self, l: Layout) -> *mut u8;
    unsafe fn dealloc(&self, p: *mut u8, l: Layout);
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 { let p = self.alloc(l); if !p.is_null() { p.write_bytes(0, l.size()); } p }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 { let q = self.alloc(Layout::from_size_align_unchecked(n, l.align())); if !q.is_null() { crate::ptr::copy_nonoverlapping(p as *const u8, q, l.size().min(n)); self.dealloc(p, l); } q }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Layout_ { size: usize, align: usize }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LayoutError;
impl Layout_ {
    #[inline] pub const fn new<T>() -> Layout { Layout_ { size: crate::mem::size_of::<T>(), align: crate::mem::align_of::<T>() } }
    #[inline] pub fn for_value<T: ?Sized>(v: &T) -> Layout { Layout_ { size: crate::mem::size_of_val(v), align: crate::mem::align_of_val(v) } }
    pub const fn from_size_align(size: usize, align: usize) -> Result<Layout, LayoutError> { if align.is_power_of_two() && size <= isize::MAX as usize - (align - 1) { Ok(Layout_ { size, align }) } else { Err(LayoutError) } }
    #[inline] pub const unsafe fn from_size_align_unchecked(size: usize, align: usize) -> Layout { Layout_ { size, align } }
    pub fn array<T>(n: usize) -> Result<Layout, LayoutError> { match crate::mem::size_of::<T>().checked_mul(n) { Some(s) => Layout::from_size_align(s, crate::mem::align_of::<T>()), None => Err(LayoutError) } }
    #[inline] /// Never more than half of all addresses: whoever made it had to see to that.
    #[inline] pub const fn size(&self) -> usize { crate::rt::assume(|| self.size <= isize::MAX as usize); self.size }
    #[inline] pub const fn align(&self) -> usize { self.align }
}
extern "fir" {
    // The compiler sends these to the allocator that the program chose.
    fn the_alloc(size: usize, align: usize) -> *mut u8;
    fn the_alloc_zeroed(size: usize, align: usize) -> *mut u8;
    fn the_dealloc(p: *mut u8, size: usize, align: usize);
    fn the_realloc(p: *mut u8, size: usize, align: usize, new: usize) -> *mut u8;
}
#[inline] pub unsafe fn alloc(l: Layout) -> *mut u8 { the_alloc(l.size, l.align) }
#[inline] pub unsafe fn alloc_zeroed(l: Layout) -> *mut u8 { the_alloc_zeroed(l.size, l.align) }
#[inline] pub unsafe fn dealloc(p: *mut u8, l: Layout) { the_dealloc(p, l.size, l.align) }
#[inline] pub unsafe fn realloc(p: *mut u8, l: Layout, n: usize) -> *mut u8 { the_realloc(p, l.size, l.align, n) }
#[cold]
#[lang = "no_memory"]
#[cold]
#[inline(never)]
pub fn handle_alloc_error(l: Layout) -> ! { panic!("memory allocation of {} bytes failed", l.size) }
/// More was asked for than there can ever be.
#[cold]
#[lang = "no_room"]
#[inline(never)]
pub(crate) fn no_room() -> ! { panic!("capacity overflow") }
/// Memory for this, or an end to the program. Nothing takes no memory.
#[inline]
pub(crate) unsafe fn must(l: Layout) -> *mut u8 { if l.size == 0 { return l.align as *mut u8 } let p = alloc(l); if p.is_null() { handle_alloc_error(l) } p }
#[inline]
pub(crate) unsafe fn free(p: *mut u8, l: Layout) { if l.size != 0 { dealloc(p, l) } }
