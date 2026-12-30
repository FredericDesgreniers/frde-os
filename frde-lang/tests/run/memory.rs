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
}
