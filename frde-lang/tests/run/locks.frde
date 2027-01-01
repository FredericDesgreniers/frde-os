// Threads that wait for each other, and nobody sees something half done.
use std::sync::{atomic::{AtomicUsize, Ordering::*}, Condvar, Mutex, RwLock};
use std::thread;
fn main() {
    // What is written is never seen in between, and readers can be there at the same time.
    let both = RwLock::new((0u64, 0u64));
    thread::scope(|s| {
        for i in 0..4 {
            let both = &both;
            s.spawn(move || for _ in 0..3000 { let mut b = both.write().unwrap(); b.0 += i; b.1 += i; });
        }
        for _ in 0..4 {
            s.spawn(|| for _ in 0..3000 { let b = both.read().unwrap(); assert_eq!(b.0, b.1); });
        }
    });
    let inside = AtomicUsize::new(0);
    thread::scope(|s| for _ in 0..2 {
        s.spawn(|| { let _b = both.read().unwrap(); inside.fetch_add(1, SeqCst); while inside.load(SeqCst) < 2 { thread::yield_now(); } });
    });
    println!("{:?} {}", *both.read().unwrap(), inside.load(SeqCst));
    // Work that leads to more work, until there is none.
    let (work, wake) = (Mutex::new((vec![12u32], 0)), Condvar::new());
    let done = AtomicUsize::new(0);
    thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| loop {
                let mut w = work.lock().unwrap();
                while w.0.is_empty() {
                    if w.1 == 0 { wake.notify_all(); return; }
                    w = wake.wait(w).unwrap();
                }
                let n = w.0.pop().unwrap();
                w.1 += 1;
                drop(w);
                done.fetch_add(1, SeqCst);
                let mut w = work.lock().unwrap();
                if n > 0 { w.0.extend([n - 1, n - 1]); }
                w.1 -= 1;
                drop(w);
                wake.notify_all();
            });
        }
    });
    println!("{}", done.load(SeqCst));
    // Who asks to hear about the end first can still leave the rest to who did before.
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| { println!("the end"); before(i); }));
    panic!("enough");
}
