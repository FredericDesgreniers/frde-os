use std::{cell::{Cell, RefCell}, sync::{Arc, Mutex, atomic::{AtomicU64, Ordering}}, thread};
thread_local! {
    static A: Cell<u32> = const { Cell::new(5) };
    static B: RefCell<Vec<String>> = RefCell::new(vec!["x".into()]);
}
struct Loud(&'static str);
impl Drop for Loud { fn drop(&mut self) { println!("{} ends", self.0); } }
thread_local!(static C: Loud = Loud("local"));
struct AsksFor(&'static thread::LocalKey<AsksFor>);
impl Drop for AsksFor {
    fn drop(&mut self) { println!("one of two ends, and the other one is {}", self.0.try_with(|_| "there").unwrap_or("gone")); }
}
thread_local! {
    static ONE: AsksFor = AsksFor(&TWO);
    static TWO: AsksFor = AsksFor(&ONE);
}
macro_rules! sixteen_in_each {
    ($($m:ident)*) => {
        $(mod $m {
            use super::*;
            thread_local! {
                static A: Cell<u32> = const { Cell::new(0) }; static B: Cell<u32> = const { Cell::new(0) }; static C: Cell<u32> = const { Cell::new(0) }; static D: Cell<u32> = const { Cell::new(0) };
                static E: Cell<u32> = const { Cell::new(0) }; static F: Cell<u32> = const { Cell::new(0) }; static G: Cell<u32> = const { Cell::new(0) }; static H: Cell<u32> = const { Cell::new(0) };
                static I: Cell<u32> = const { Cell::new(0) }; static J: Cell<u32> = const { Cell::new(0) }; static K: Cell<u32> = const { Cell::new(0) }; static L: Cell<u32> = const { Cell::new(0) };
                static M: Cell<u32> = const { Cell::new(0) }; static N: Cell<u32> = const { Cell::new(0) }; static O: Cell<u32> = const { Cell::new(0) }; static P: Cell<u32> = const { Cell::new(0) };
            }
            pub static ALL: [&thread::LocalKey<Cell<u32>>; 16] = [&A, &B, &C, &D, &E, &F, &G, &H, &I, &J, &K, &L, &M, &N, &O, &P];
        })*
        fn more_than_a_u8_can_say() -> Vec<&'static thread::LocalKey<Cell<u32>>> { [$($m::ALL),*].concat() }
    };
}
sixteen_in_each!(a b c d e f g h i j k l m n o p q r);
fn each_keeps_its_own(from: u32) -> bool {
    let all = more_than_a_u8_can_say();
    all.iter().zip(from..).for_each(|(k, n)| k.set(n));
    all.len() > 256 && (0..2).all(|_| all.iter().zip(from..).all(|(k, n)| k.get() == n))
}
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
    thread::spawn(|| { ONE.with(|_| ()); TWO.with(|_| ()); }).join().unwrap();
    println!("{} {}", each_keeps_its_own(1), thread::spawn(|| each_keeps_its_own(1000)).join().unwrap());
    println!("{}", each_keeps_its_own(5000));
}
