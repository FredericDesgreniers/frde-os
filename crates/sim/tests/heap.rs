//! The kernel's own heap, on an ordinary computer.
use fos_sim::Rng;
use std::alloc::{GlobalAlloc, Layout};

mod cpu {
    pub struct Racy<T>(std::cell::UnsafeCell<T>);
    impl<T> Racy<T> {
        pub const fn new(v: T) -> Self {
            Racy(std::cell::UnsafeCell::new(v))
        }
        pub const fn get(&self) -> *mut T {
            self.0.get()
        }
    }
    // SAFETY: each test has a heap of its own.
    unsafe impl<T> Sync for Racy<T> {}
}
#[allow(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks, reason = "it's the kernel's own file")]
#[path = "../../kernel/src/heap.rs"]
mod heap;

const MEMORY: usize = 16 << 20;

/// A heap, and the memory that it gives out.
fn machine() -> (heap::Heap, Vec<u8>) {
    let (heap, mut memory) = (heap::Heap::new(), vec![0u8; MEMORY + (1 << 16)]);
    // SAFETY: the memory is returned too, and nobody else uses it.
    unsafe { heap.init(memory.as_mut_ptr() as usize, memory.len()) };
    (heap, memory)
}

/// Blocks of all sizes come and go, and nobody ever writes into what someone else has.
#[test]
fn blocks_never_overlap() {
    for seed in 0..40 {
        let mut rng = Rng::new(seed);
        let (heap, memory) = machine();
        let all = memory.as_ptr_range();
        let mut have: Vec<(*mut u8, Layout, u8)> = vec![];
        let mut full = 0;
        let whole = |p: *mut u8, size: usize, mark: u8| {
            // SAFETY: it's ours, and was written.
            unsafe { std::slice::from_raw_parts(p, size) }.iter().all(|b| *b == mark)
        };
        for step in 0..3000 {
            let mark = step as u8;
            let up_to = 1 << rng.below(22);
            let size = 1 + rng.below(up_to) as usize;
            let l = Layout::from_size_align(size, 1 << rng.below(13)).unwrap();
            match rng.below(5) {
                0 | 1 => {
                    // SAFETY: the size isn't zero.
                    let p = unsafe { heap.alloc(l) };
                    if p.is_null() {
                        full += 1;
                        continue;
                    }
                    assert!((p as usize).is_multiple_of(l.align()) && all.contains(&p.cast_const()) && all.end as usize - p as usize >= size);
                    // SAFETY: that much is ours now.
                    unsafe { p.write_bytes(mark, size) };
                    have.push((p, l, mark));
                }
                2 if !have.is_empty() => {
                    let i = rng.below(have.len() as u64) as usize;
                    let (p, l, mark) = have[i];
                    // SAFETY: it came from here, and the new size isn't zero.
                    let q = unsafe { heap.realloc(p, l, size) };
                    if !q.is_null() {
                        assert!(whole(q, size.min(l.size()), mark), "seed {seed}: it lost what was in it");
                        // SAFETY: that much is ours now.
                        unsafe { q.write_bytes(mark, size) };
                        have[i] = (q, Layout::from_size_align(size, l.align()).unwrap(), mark);
                    }
                }
                _ if !have.is_empty() => {
                    let (p, l, mark) = have.swap_remove(rng.below(have.len() as u64) as usize);
                    assert!(whole(p, l.size(), mark), "seed {seed}: someone else wrote here");
                    // SAFETY: it came from here.
                    unsafe { heap.dealloc(p, l) };
                }
                _ => {}
            }
        }
        for (p, l, mark) in have {
            assert!(whole(p, l.size(), mark), "seed {seed}: someone else wrote here");
            // SAFETY: it came from here.
            unsafe { heap.dealloc(p, l) };
        }
        assert!(full < 400, "seed {seed}: {full}");
    }
}

/// What had one size can have any other later. Otherwise memory runs out while most of it is free.
#[test]
fn what_is_free_can_have_any_size() {
    let (heap, _memory) = machine();
    let of = |size: usize| Layout::from_size_align(size, 8).unwrap();
    for size in [100_000, 3 << 20, 70_000, 9 << 20, 200_000, 15 << 20, 65_536, 1 << 20] {
        let mut have = vec![];
        loop {
            // SAFETY: the size isn't zero.
            let p = unsafe { heap.alloc(of(size)) };
            if p.is_null() {
                break;
            }
            have.push(p);
        }
        assert!(have.len() * size.next_multiple_of(1 << 16) + size.next_multiple_of(1 << 16) > MEMORY, "{} of {size}", have.len());
        // In another order than they came.
        have.sort_by_key(|p| (*p as usize >> 16) % 7);
        // SAFETY: they came from here.
        have.into_iter().for_each(|p| unsafe { heap.dealloc(p, of(size)) });
    }
}
