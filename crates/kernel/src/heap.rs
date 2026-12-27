//! Kernel heap: one free list per power of two, refilled from a bump pointer.
//! Constant time, and it can't fragment across sizes.
use crate::cpu::Racy;
use core::{
    alloc::{GlobalAlloc, Layout},
    ptr,
};

const CLASSES: usize = 32;

struct State {
    free: [*mut u8; CLASSES],
    next: usize,
    end: usize,
}

/// There is one core, and interrupt handlers never allocate, so no lock is needed.
pub struct Heap(Racy<State>);

#[global_allocator]
pub static HEAP: Heap = Heap(Racy::new(State { free: [ptr::null_mut(); CLASSES], next: 0, end: 0 }));

impl Heap {
    /// # Safety
    /// The range must be unused, mapped memory.
    pub unsafe fn init(&self, start: usize, len: usize) {
        let s = &mut *self.0.get();
        s.next = start;
        s.end = start + len;
    }
}

fn class(l: &Layout) -> usize {
    l.size().max(l.align()).max(16).next_power_of_two().trailing_zeros() as usize
}

unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let s = &mut *self.0.get();
        let c = class(&l);
        if c >= CLASSES {
            return ptr::null_mut();
        }
        let head = s.free[c];
        if !head.is_null() {
            s.free[c] = head.cast::<*mut u8>().read();
            return head;
        }
        let size = 1usize << c;
        let start = s.next.next_multiple_of(size.min(4096).max(l.align()));
        if start + size > s.end {
            return ptr::null_mut();
        }
        s.next = start + size;
        start as *mut u8
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        let s = &mut *self.0.get();
        let c = class(&l);
        p.cast::<*mut u8>().write(s.free[c]);
        s.free[c] = p;
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        let to = Layout::from_size_align_unchecked(new, l.align());
        if class(&to) == class(&l) {
            return p;
        }
        let q = self.alloc(to);
        if !q.is_null() {
            ptr::copy_nonoverlapping(p, q, l.size().min(new));
            self.dealloc(p, l);
        }
        q
    }
}
