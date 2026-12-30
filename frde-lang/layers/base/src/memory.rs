use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    sync::{
        atomic::{AtomicUsize, Ordering::*},
        Mutex,
    },
};

pub struct Bump;
const CHUNK: usize = 1 << 20;
const LARGEST_PIECE: usize = CHUNK / 4;
const SMALLEST_PIECE: usize = 16;
const EVEN_CLASSES: usize = 64;
const LARGEST_EVEN: usize = EVEN_CLASSES * SMALLEST_PIECE;
const CLASSES_PER_DOUBLING: usize = 4;
const LARGEST_EVEN_LOG2: usize = 10;
const LARGEST_PIECE_LOG2: usize = 18;
const _: () = assert!(LARGEST_EVEN == 1 << LARGEST_EVEN_LOG2 && LARGEST_PIECE == 1 << LARGEST_PIECE_LOG2);
const CLASSES: usize = EVEN_CLASSES + CLASSES_PER_DOUBLING * (LARGEST_PIECE_LOG2 - LARGEST_EVEN_LOG2);
const SMALLEST_WORTH_CUTTING_UP: usize = 128 / SMALLEST_PIECE - 1;
const BYTES_PER_LIST: usize = 1 << 13;

#[repr(C)]
struct FreePiece {
    next_piece: usize,
    next_list_if_first: usize,
}
const _: () = assert!(size_of::<FreePiece>() <= SMALLEST_PIECE);

struct Heap {
    at: Cell<usize>,
    end: Cell<usize>,
    free: [Cell<usize>; CLASSES],
    about_free_bytes: [Cell<usize>; CLASSES],
    // WHY: with only one list, a thread could go back and forth between giving it to others and taking it.
    spare_list: [Cell<usize>; CLASSES],
    thread_ended: Cell<bool>,
}
thread_local! {
    static HEAP: Heap = const { Heap { at: Cell::new(0), end: Cell::new(0), free: [const { Cell::new(0) }; CLASSES], about_free_bytes: [const { Cell::new(0) }; CLASSES], spare_list: [const { Cell::new(0) }; CLASSES], thread_ended: Cell::new(false) } };
}

struct SharedLists {
    first: AtomicUsize,
    changing: Mutex<()>,
}
static SHARED: [SharedLists; CLASSES] = [const { SharedLists::new() }; CLASSES];
impl SharedLists {
    const fn new() -> SharedLists {
        SharedLists { first: AtomicUsize::new(0), changing: Mutex::new(()) }
    }
    // SAFETY: only for a `list` of pieces that nobody else has.
    unsafe fn give(&self, list: usize) {
        let _one = self.changing.lock().unwrap();
        (*(list as *mut FreePiece)).next_list_if_first = self.first.load(Relaxed);
        self.first.store(list, Relaxed);
    }
    fn seem_empty(&self) -> bool {
        self.first.load(Relaxed) == 0
    }
    fn take(&self) -> usize {
        if self.seem_empty() {
            return 0;
        }
        let _one = self.changing.lock().unwrap();
        let list = self.first.load(Relaxed);
        if list != 0 {
            // SAFETY: `give` wrote it there, and only the one who has the lock takes it out.
            self.first.store(unsafe { (*(list as *const FreePiece)).next_list_if_first }, Relaxed);
        }
        list
    }
}
impl Heap {
    fn another_list(&self, class: usize) -> usize {
        let mine = self.spare_list[class].replace(0);
        let list = if mine != 0 { mine } else { SHARED[class].take() };
        self.about_free_bytes[class].set(if list != 0 { BYTES_PER_LIST } else { 0 });
        list
    }
    fn cut_up_a_larger_one(&self, class: usize) -> bool {
        for i in (class + 1).max(SMALLEST_WORTH_CUTTING_UP)..CLASSES {
            let largest_first = CLASSES + class.max(SMALLEST_WORTH_CUTTING_UP - 1) - i;
            let mut p = self.free[largest_first].get();
            if p == 0 {
                p = self.another_list(largest_first);
            }
            if p != 0 {
                // SAFETY: it's ours, because it's in our list.
                self.free[largest_first].set(unsafe { (*(p as *const FreePiece)).next_piece });
                self.about_free_bytes[largest_first].set(self.about_free_bytes[largest_first].get().saturating_sub(bytes_of(largest_first)));
                self.at.set(p);
                self.end.set(p + bytes_of(largest_first));
                return true;
            }
        }
        false
    }
    fn free_what_is_uncut(&self) {
        let (mut at, end) = (self.at.replace(0), self.end.replace(0));
        while end - at >= SMALLEST_PIECE {
            let (class, bytes) = class_for((end - at).min(LARGEST_PIECE));
            let class = if bytes > end - at { class - 1 } else { class };
            // SAFETY: nothing was cut from this yet.
            unsafe { (*(at as *mut FreePiece)).next_piece = self.free[class].replace(at) }
            at += bytes_of(class);
        }
    }
    fn give_all_to_others(&self) {
        self.free_what_is_uncut();
        for (class, to) in SHARED.iter().enumerate() {
            self.about_free_bytes[class].set(0);
            for list in [self.free[class].replace(0), self.spare_list[class].replace(0)] {
                if list != 0 {
                    // SAFETY: it was only ours.
                    unsafe { to.give(list) }
                }
            }
        }
    }
}
pub(crate) struct GivesMemoryBackAtItsEnd;
impl Drop for GivesMemoryBackAtItsEnd {
    fn drop(&mut self) {
        HEAP.with(|h| {
            h.give_all_to_others();
            h.thread_ended.set(true);
        });
    }
}
pub(crate) fn give_unused_memory_to_others() {
    HEAP.with(|h| h.give_all_to_others());
}
fn bytes_of(class: usize) -> usize {
    if class < EVEN_CLASSES {
        return (class + 1) * SMALLEST_PIECE;
    }
    let (doubling, step) = ((class - EVEN_CLASSES) / CLASSES_PER_DOUBLING, (class - EVEN_CLASSES) % CLASSES_PER_DOUBLING);
    ((CLASSES_PER_DOUBLING + step + 1) * (LARGEST_EVEN / CLASSES_PER_DOUBLING)) << doubling
}
#[inline]
fn class_for(n: usize) -> (usize, usize) {
    if n <= LARGEST_EVEN {
        let pieces = n.div_ceil(SMALLEST_PIECE).max(1);
        return (pieces - 1, pieces * SMALLEST_PIECE);
    }
    let doubling = (n - 1).ilog2() as usize;
    let step = (1 << doubling) / CLASSES_PER_DOUBLING;
    let steps = (n - 1 - (1 << doubling)) / step;
    (EVEN_CLASSES + (doubling - LARGEST_EVEN_LOG2) * CLASSES_PER_DOUBLING + steps, (1 << doubling) + (steps + 1) * step)
}
// SAFETY: each thread cuts pieces from chunks of its own, and gives one out again only after it came back.
// A piece is at least as large as what it was asked for, because `class_for` rounds up.
unsafe impl GlobalAlloc for Bump {
    #[inline]
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if l.size() > LARGEST_PIECE {
            return System.alloc(l);
        }
        let (class, bytes) = class_for(l.size());
        HEAP.with(|h| {
            let mut piece = h.free[class].get();
            if piece == 0 {
                piece = h.another_list(class);
                h.free[class].set(piece);
            }
            if piece != 0 && l.align() <= SMALLEST_PIECE {
                h.about_free_bytes[class].set(h.about_free_bytes[class].get().saturating_sub(bytes));
                h.free[class].set((*(piece as *const FreePiece)).next_piece);
                return piece as *mut u8;
            }
            let align = l.align().max(SMALLEST_PIECE);
            loop {
                let p = (h.at.get() + align - 1) & !(align - 1);
                if p + bytes <= h.end.get() {
                    h.at.set(p + bytes);
                    return p as *mut u8;
                }
                h.free_what_is_uncut();
                if align > SMALLEST_PIECE || !h.cut_up_a_larger_one(class) {
                    let base = System.alloc(Layout::from_size_align_unchecked(CHUNK, 4096)) as usize;
                    if base == 0 {
                        return std::ptr::null_mut();
                    }
                    h.at.set(base);
                    h.end.set(base + CHUNK);
                }
            }
        })
    }
    #[inline]
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        if l.size() > LARGEST_PIECE {
            return System.dealloc(p, l);
        }
        let (class, bytes) = class_for(l.size());
        let _lost_if_the_heap_is_gone = HEAP.try_with(|h| {
            let piece = p as *mut FreePiece;
            let too_large_for_every_thread_to_hoard = bytes > BYTES_PER_LIST;
            if too_large_for_every_thread_to_hoard || h.thread_ended.get() {
                (*piece).next_piece = 0;
                return SHARED[class].give(piece as usize);
            }
            if h.about_free_bytes[class].get() >= BYTES_PER_LIST {
                let list = h.spare_list[class].replace(h.free[class].replace(0));
                h.about_free_bytes[class].set(0);
                if list != 0 {
                    SHARED[class].give(list);
                }
            }
            (*piece).next_piece = h.free[class].get();
            h.free[class].set(piece as usize);
            h.about_free_bytes[class].set(h.about_free_bytes[class].get() + bytes);
        });
    }
    #[inline]
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        if l.size() > LARGEST_PIECE && new > LARGEST_PIECE {
            return System.realloc(p, l, new);
        }
        if l.size() <= LARGEST_PIECE && new <= LARGEST_PIECE {
            let (has, needs) = (class_for(l.size()).1, class_for(new).1);
            let grow_in_place = || HEAP.with(|h| {
                let fits = p as usize + has == h.at.get() && p as usize + needs <= h.end.get();
                if fits {
                    h.at.set(p as usize + needs);
                }
                fits
            });
            if needs == has || needs > has && grow_in_place() {
                return p;
            }
        }
        let q = self.alloc(Layout::from_size_align_unchecked(new, l.align()));
        if !q.is_null() {
            std::ptr::copy_nonoverlapping(p, q, l.size().min(new));
            self.dealloc(p, l);
        }
        q
    }
}

pub fn keep<T>(v: T) -> &'static T {
    Box::leak(Box::new(v))
}
pub fn keep_all<T>(v: Vec<T>) -> &'static [T] {
    if v.is_empty() { &[] } else { Box::leak(v.into_boxed_slice()) }
}

pub struct Nodes([Mutex<Room>; PLACES]);
const PLACES: usize = 32;
struct Room {
    at: usize,
    end: usize,
    chunks: Vec<Box<[u128]>>,
}
const FIRST_CHUNK: usize = 1024;
const MOST_DOUBLINGS: usize = 7;
impl Nodes {
    pub fn new() -> Nodes {
        Nodes([const { Mutex::new(Room { at: 0, end: 0, chunks: vec![] }) }; PLACES])
    }
    fn unused(&self, bytes: usize) -> *mut u8 {
        thread_local! {
            static MINE: usize = {
                static NEXT: AtomicUsize = AtomicUsize::new(0);
                NEXT.fetch_add(1, Relaxed) % PLACES
            };
        }
        let mut r = self.0[MINE.with(|m| *m)].lock().unwrap();
        let n = bytes.div_ceil(align_of::<u128>()) * align_of::<u128>();
        if n > r.end - r.at {
            // WHY: they start small, because many `Nodes` only ever have a few things.
            let size = n.max(FIRST_CHUNK << r.chunks.len().min(MOST_DOUBLINGS));
            let mut new: Box<[u128]> = vec![0; size / size_of::<u128>()].into_boxed_slice();
            r.at = new.as_mut_ptr() as usize;
            r.end = r.at + size_of_val(&*new);
            r.chunks.push(new);
        }
        r.at += n;
        (r.at - n) as *mut u8
    }
    pub fn keep<T: Copy>(&self, v: T) -> &T {
        &self.all(&[v])[0]
    }
    pub fn all<T: Copy>(&self, l: &[T]) -> &[T] {
        const { assert!(align_of::<T>() <= align_of::<u128>() && size_of::<T>() > 0) }
        if l.is_empty() {
            return &[];
        }
        let to = self.unused(size_of_val(l)) as *mut T;
        // SAFETY: this room is only for these, and stays as long as `self`. Nothing that is `Copy` has to be dropped.
        unsafe {
            std::ptr::copy_nonoverlapping(l.as_ptr(), to, l.len());
            std::slice::from_raw_parts(to, l.len())
        }
    }
}
