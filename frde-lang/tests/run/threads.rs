use std::{cell::{Cell, RefCell}, sync::{Arc, Mutex, atomic::{AtomicU64, Ordering}}, thread};
thread_local! {
    static A: Cell<u32> = const { Cell::new(5) };
    static B: RefCell<Vec<String>> = RefCell::new(vec!["x".into()]);
}
struct Loud(&'static str);
impl Drop for Loud { fn drop(&mut self) { println!("{} ends", self.0); } }
thread_local!(static C: Loud = Loud("local"));
fn main() {
    let total = AtomicU64::new(0);
    let all = Mutex::new(vec![]);
    thread::scope(|s| {
        for i in 0..20u64 {
            let (total, all) = (&total, &all);
            s.spawn(move || {
                for n in 0..1000 { total.fetch_add(n * i, Ordering::Relaxed); }
                A.set(A.get() + i as u32);
                B.with(|b| b.borrow_mut().push(i.to_string()));
                all.lock().unwrap().push((A.get(), B.with(|b| b.borrow().concat())));
            });
        }
    });
    println!("{}", total.load(Ordering::SeqCst));
    let mut all = all.into_inner().unwrap();
    all.sort();
    println!("{all:?} {}", A.get());
    let shared = Arc::new(Mutex::new(0u64));
    let hs: Vec<_> = (0..8).map(|i| { let s = shared.clone(); thread::spawn(move || { for _ in 0..5000 { *s.lock().unwrap() += i; } C.with(|c| c.0.len()); i * 2 }) }).collect();
    println!("{}", hs.into_iter().map(|h| h.join().unwrap()).sum::<u64>());
    println!("{}", shared.lock().unwrap());
}
