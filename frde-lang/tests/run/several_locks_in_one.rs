use std::{cell::RefCell, sync::{Mutex, RwLock, OnceLock}};
struct S { a: Mutex<u32>, b: Mutex<u32>, c: RwLock<u32>, d: RefCell<u32>, e: RefCell<u32>, f: OnceLock<u32>, g: OnceLock<u32> }
fn main() {
    let s = S { a: Mutex::new(1), b: Mutex::new(2), c: RwLock::new(3), d: RefCell::new(4), e: RefCell::new(5), f: OnceLock::new(), g: OnceLock::new() };
    let a = s.a.lock().unwrap(); let b = s.b.lock().unwrap(); let d = s.d.borrow_mut(); let e = s.e.borrow();
    drop(a); println!("{} {}", s.a.try_lock().is_ok(), s.b.try_lock().is_ok());
    drop(d); println!("{} {}", s.d.try_borrow_mut().is_ok(), s.e.try_borrow_mut().is_ok());
    let r = s.c.read().unwrap(); let r2 = s.c.read().unwrap(); drop(r); println!("{}", *r2); drop(r2); *s.c.write().unwrap() += 1; println!("{}", *s.c.read().unwrap());
    println!("{}", s.f.get_or_init(|| *s.g.get_or_init(|| 7) + 1)); drop((b, e));
    let v: Vec<RefCell<u32>> = (0..3).map(RefCell::new).collect(); let x: Vec<_> = v.iter().map(|c| c.borrow_mut()).collect();
    let mut x = x.into_iter(); x.next(); println!("{:?}", v.iter().map(|c| c.try_borrow().is_ok()).collect::<Vec<_>>());
}
