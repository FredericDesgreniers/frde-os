//! The compiler's own memory: what the threads of one step gave back is used again by those of the next.
//! `base` starts them with `thread::scope`, which a web page doesn't have.
#[path = "../../layers/base/src/lib.rs"]
#[allow(dead_code)]
mod base;
use std::{collections::BTreeSet, sync::{Condvar, Mutex}};

#[global_allocator]
static HEAP: base::Bump = base::Bump;

/// Everyone waits here until all have come, again and again.
struct Gate(Mutex<usize>, Condvar, usize);
impl Gate {
    fn wait(&self) {
        let mut come = self.0.lock().unwrap();
        *come += 1;
        let round = (*come - 1) / self.2;
        self.1.notify_all();
        while *come < (round + 1) * self.2 {
            come = self.1.wait(come).unwrap();
        }
    }
}
/// Takes 3 MB in pieces of many sizes, all at the same time as the others, and gives it back. Says which pieces it had.
fn use_some(me: usize, all: &Gate) -> Vec<usize> {
    let pieces: Vec<Vec<u8>> = (0..300).map(|i| vec![me as u8; 100 + i * 67]).collect();
    all.wait();
    assert!(pieces.iter().flatten().all(|b| *b == me as u8), "two threads have the same memory");
    pieces.iter().map(|p| p.as_ptr() as usize).collect()
}
fn main() {
    // Everyone waits for the others, so each thread does exactly one of these.
    let n = base::threads();
    let (ids, all) = ((0..n).collect::<Vec<_>>(), Gate(Mutex::new(0), Condvar::new(), n));
    let mut seen = BTreeSet::new();
    let mut step = |name: &str, had: Vec<usize>| {
        assert_eq!(had.len(), n * 300);
        let new = had.into_iter().filter(|p| seen.insert(*p)).count();
        // The lists of what they had go to the main thread, and that can take a few pieces along.
        println!("{name}: {}", if new * 10 < n * 300 { "the same memory" } else { "new memory" });
        eprintln!("{new} of {}", n * 300);
    };
    // `each` and `spread` share what is left, whichever of them comes first.
    for _ in 0..3 {
        step("each", base::each(&ids, |i| use_some(*i, &all)).concat());
        let had = Mutex::new(vec![]);
        base::spread(ids.clone(), |i, _| {
            let mine = use_some(i, &all);
            had.lock().unwrap().extend(mine);
        });
        step("spread", had.into_inner().unwrap());
    }
    // What was given back in large pieces is there for small ones too, wherever it was, and none of them is in two places.
    let from: Vec<Vec<Vec<u8>>> = base::each(&ids, |_| {
        let large = (0..40).map(|_| vec![1; 200_000]).collect();
        all.wait();
        large
    });
    let mut large: Vec<(usize, usize)> = from.iter().flatten().map(|p| (p.as_ptr() as usize, p.len())).collect();
    large.sort();
    drop(from);
    let small = base::each(&ids, |me| {
        let small: Vec<Vec<u8>> = (0..20_000).map(|i| vec![*me as u8; 100 + i % 50 * 4]).collect();
        all.wait();
        assert!(small.iter().flatten().all(|b| *b == *me as u8), "two small pieces are in the same place");
        small
    });
    let inside = small.iter().flatten().filter(|p| large[..large.partition_point(|l| l.0 <= p.as_ptr() as usize)].last().is_some_and(|l| (p.as_ptr() as usize) < l.0 + l.1)).count();
    eprintln!("{inside} of {}", n * 20_000);
    // What is put in one room by all of them stays what it is until the room is gone, and then its memory is free.
    let places = || {
        let room = base::Nodes::new();
        let had = base::each(&ids, |me| {
            let one: Vec<(&u8, &[u64])> = (0..5_000).map(|i| (room.keep(*me as u8), room.all(&vec![(me * 5_000 + i) as u64; i % 9]))).collect();
            all.wait();
            assert!(one.iter().enumerate().all(|(i, (a, l))| **a == *me as u8 && l.len() == i % 9 && l.iter().all(|x| *x == (me * 5_000 + i) as u64)), "two things in a room are in the same place");
            assert_eq!(room.all(&vec![7u8; 1_000_000]).iter().map(|b| *b as usize).sum::<usize>(), 7_000_000);
            one.iter().map(|x| x.0 as *const u8 as usize >> 12).collect::<BTreeSet<_>>()
        });
        had.into_iter().flatten().collect::<BTreeSet<usize>>()
    };
    // With ten rooms, one after the other, there are not ten times as many places.
    let all_of: Vec<BTreeSet<usize>> = (0..10).map(|_| places()).collect();
    let (sum, places) = (all_of.iter().map(|p| p.len()).sum::<usize>(), all_of.into_iter().flatten().collect::<BTreeSet<usize>>().len());
    eprintln!("{places} of {sum}");
    println!("rooms: {}", if places * 2 < sum { "the same memory" } else { "new memory" });
    // And what shrinks gives back the rest.
    let mut one = Vec::with_capacity(200_000);
    one.push(1u8);
    let was = one.as_ptr() as usize;
    one.shrink_to_fit();
    let next = Vec::<u8>::with_capacity(200_000);
    println!("what shrank: {}", if next.as_ptr() as usize == was && one == [1] { "its place is free" } else { "its place is lost" });
    println!("small ones: {}", if inside * 2 > n * 20_000 { "in what was large" } else { "in new memory" });
}
