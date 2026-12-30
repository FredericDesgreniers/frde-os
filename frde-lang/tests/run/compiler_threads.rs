//! What the compiler's layer `base` promises about work that its threads share.
#[path = "../../layers/base/src/lib.rs"]
#[allow(dead_code)]
mod base;
use std::{
    cell::Cell,
    sync::{
        atomic::{AtomicUsize, Ordering::*},
        Condvar, Mutex,
    },
    thread,
};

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
fn results_of_each_are_in_order() {
    thread_local!(static PARTS: Cell<usize> = const { Cell::new(0) });
    let threads = base::threads();
    let all: Vec<usize> = (0..threads * 1000).collect();
    let items_in_a_part = all.len() / (threads * 16);
    let everyone_has_one = Gate(Mutex::new(0), Condvar::new(), threads);
    let twice = base::each(&all, |n| {
        if n % items_in_a_part == 0 && PARTS.replace(PARTS.get() + 1) < 2 {
            everyone_has_one.wait();
        }
        n * 2
    });
    assert!(twice.iter().enumerate().all(|(i, n)| *n == i * 2));
}
fn spread_also_does_what_comes_up_on_the_way() {
    let done = AtomicUsize::new(0);
    base::spread(vec![12], |n, more| {
        done.fetch_add(1, Relaxed);
        more.extend((n > 0).then_some([n - 1; 2]).into_iter().flatten());
    });
    assert_eq!(done.into_inner(), (1 << 13) - 1);
}
fn the_first_value_put_in_a_memo_stays() {
    let memo = base::Memo::new();
    assert_eq!((memo.put(1, "first"), memo.put(1, "second"), memo.get(&1)), ("first", "first", Some("first")));
}
fn a_memo_makes_a_value_only_once_however_many_want_it() {
    let (memo, made) = (base::Memo::new(), AtomicUsize::new(0));
    let want = || {
        memo.get_or_make(1, || {
            thread::sleep(std::time::Duration::from_millis(20));
            made.fetch_add(1, Relaxed)
        })
    };
    thread::scope(|s| (0..8).for_each(|_| drop(s.spawn(|| assert_eq!(want(), 0)))));
    assert_eq!(made.into_inner(), 1);
}
fn a_program_says_nothing_of_the_folders_of_this_computer() {
    let _ = base::LIBRARY.set("/home/someone/frde/std/lib.frde".into());
    assert_eq!(base::short("/home/someone/secret/a.rs"), "a.rs");
    assert_eq!(base::short("/home/someone/.cargo/registry/src/index-1/libm-1/src/lib.rs"), "libm-1/src/lib.rs");
    assert_eq!(base::short("/home/someone/frde/std/vec.frde"), "std/vec.frde");
    assert_eq!(base::short("../../src/a.rs"), "src/a.rs");
}
fn main() {
    results_of_each_are_in_order();
    spread_also_does_what_comes_up_on_the_way();
    the_first_value_put_in_a_memo_stays();
    a_memo_makes_a_value_only_once_however_many_want_it();
    a_program_says_nothing_of_the_folders_of_this_computer();
    println!("all as promised");
}
