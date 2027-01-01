// A thread that nobody waits for gives back all that it had too, and one that can't begin says so.
use std::sync::{atomic::{AtomicU32, Ordering::SeqCst}, Arc};
use std::thread;
fn pieces_of_memory() -> usize { std::fs::read_to_string("/proc/self/maps").unwrap().lines().count() }
struct Dropped(Arc<AtomicU32>);
impl Drop for Dropped { fn drop(&mut self) { self.0.fetch_add(1, SeqCst); } }
fn main() {
    let before = pieces_of_memory();
    let n = Arc::new(AtomicU32::new(0));
    for i in 0..5000 {
        let m = n.clone();
        let t = thread::spawn(move || m.fetch_add(1, SeqCst));
        if i % 3 == 0 { while !t.is_finished() { thread::yield_now(); } }
        if i % 3 == 1 { t.join().unwrap(); }
    }
    while n.load(SeqCst) < 5000 { thread::yield_now(); }
    thread::sleep(std::time::Duration::from_millis(50));
    thread::spawn(|| ()).join().unwrap();
    println!("{}", pieces_of_memory() < before + 40);
    let dropped = Arc::new(AtomicU32::new(0));
    let d = Dropped(dropped.clone());
    println!("{}", thread::Builder::new().stack_size(1 << 50).spawn(move || drop(d)).is_err());
    let d = Dropped(dropped.clone());
    println!("{}", thread::scope(|s| thread::Builder::new().stack_size(1 << 50).spawn_scoped(s, move || drop(d)).is_err()));
    println!("{}", dropped.load(SeqCst));
}
