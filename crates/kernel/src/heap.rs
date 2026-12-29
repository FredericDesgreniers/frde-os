//! Kernel heap. Small blocks have a power of two as their size, and one free list for each.
//! Large ones are pieces of what is left, and join up again when they're free. Otherwise what
//! had one size would never be of use for another, and memory would run out while most is free.
//!
//! `crates/sim/tests/heap.rs` and `worst.rs` run this file on an ordinary computer.
use crate::cpu::Racy;
use core::{
    alloc::{GlobalAlloc, Layout},
    ptr,
};

/// Large blocks begin and end at a multiple of this. Small ones are cut from one piece of this size.
const PIECE: usize = 1 << 16;
const CLASSES: usize = PIECE.trailing_zeros() as usize;

/// A range that nobody uses. It's written at its own start.
struct Span {
    len: usize,
    next: *mut Span,
}

struct State {
    free: [*mut u8; CLASSES],
    /// By address, and never two that touch.
    spans: *mut Span,
}

/// There is one core, and interrupt handlers never allocate, so no lock is needed.
pub struct Heap(Racy<State>);

impl Heap {
    pub const fn new() -> Heap {
        Heap(Racy::new(State { free: [ptr::null_mut(); CLASSES], spans: ptr::null_mut() }))
    }

    /// # Safety
    /// The range must be unused, mapped memory.
    pub unsafe fn init(&self, start: usize, len: usize) {
        let from = start.next_multiple_of(PIECE);
        let len = (start + len).saturating_sub(from) / PIECE * PIECE;
        if len > 0 {
            (*self.0.get()).give(from as *mut u8, len);
        }
    }
}

/// Which free list it belongs to, unless it's large.
fn class(l: &Layout) -> Option<usize> {
    let size = l.size().max(l.align()).max(16);
    (size <= PIECE / 2).then(|| size.next_power_of_two().trailing_zeros() as usize)
}

impl State {
    /// The first range that has room for this.
    unsafe fn take(&mut self, len: usize) -> *mut u8 {
        let mut link: *mut *mut Span = &mut self.spans;
        while !(*link).is_null() {
            let span = *link;
            let (has, next) = ((*span).len, (*span).next);
            if has >= len {
                *link = if has == len { next } else {
                    let rest = span.cast::<u8>().add(len).cast::<Span>();
                    rest.write(Span { len: has - len, next });
                    rest
                };
                return span.cast();
            }
            link = &mut (*span).next;
        }
        ptr::null_mut()
    }

    /// This range is free again. It joins those that it touches. Both are memory that is there, so
    /// their lengths together are never too much.
    unsafe fn give(&mut self, p: *mut u8, len: usize) {
        let span = p.cast::<Span>();
        let (mut before, mut next) = (ptr::null_mut::<Span>(), self.spans);
        while !next.is_null() && next < span {
            (before, next) = (next, (*next).next);
        }
        span.write(Span { len, next });
        if !next.is_null() && p.add(len) == next.cast() {
            span.write(Span { len: len.wrapping_add((*next).len), next: (*next).next });
        }
        if before.is_null() {
            self.spans = span;
        } else if before.cast::<u8>().add((*before).len) == p {
            before.write(Span { len: (*before).len.wrapping_add((*span).len), next: (*span).next });
        } else {
            (*before).next = span;
        }
    }
}

unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let s = &mut *self.0.get();
        let Some(c) = class(&l) else {
            let len = l.size().checked_next_multiple_of(PIECE).filter(|_| l.align() <= PIECE);
            return len.map_or(ptr::null_mut(), |len| s.take(len.max(PIECE)));
        };
        if s.free[c].is_null() {
            let piece = s.take(PIECE);
            if piece.is_null() {
                return piece;
            }
            // From its end, so that they're given out from its start.
            for i in (0..PIECE >> c).rev() {
                let block = piece.add(i << c);
                block.cast::<*mut u8>().write(s.free[c]);
                s.free[c] = block;
            }
        }
        let head = s.free[c];
        s.free[c] = head.cast::<*mut u8>().read();
        head
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        let s = &mut *self.0.get();
        let Some(c) = class(&l) else { return s.give(p, l.size().next_multiple_of(PIECE).max(PIECE)) };
        p.cast::<*mut u8>().write(s.free[c]);
        s.free[c] = p;
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        let to = Layout::from_size_align_unchecked(new, l.align());
        let same = match (class(&l), class(&to)) {
            (None, None) => l.size().div_ceil(PIECE) == new.div_ceil(PIECE),
            (a, b) => a == b,
        };
        if same {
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
