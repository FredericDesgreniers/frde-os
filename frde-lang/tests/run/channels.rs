//! What threads send each other: all of it arrives, in order, and both sides learn when the other is gone.
use std::sync::{mpsc::{channel, RecvTimeoutError, Sender, TryRecvError}, Arc};
use std::thread;
use std::time::{Duration, Instant};
struct HasOne(#[allow(dead_code)] Sender<HasOne>, #[allow(dead_code)] Arc<()>);
fn main() {
    let (to, from) = channel();
    thread::scope(|s| {
        for t in 0..8u64 { let to = to.clone(); s.spawn(move || for i in 0..5000u64 { to.send((t, i)).unwrap(); }); }
        drop(to);
        let (mut next, mut all) = ([0; 8], 0);
        for (t, i) in &from { assert_eq!(next[t as usize], i); next[t as usize] += 1; all += 1; }
        println!("{all}");
    });
    println!("{:?} {:?} {:?}", from.recv(), from.try_recv(), from.recv_timeout(Duration::from_secs(60)));

    let (to, from) = channel();
    println!("{:?}", from.try_recv() == Err(TryRecvError::Empty));
    let began = Instant::now();
    println!("{:?} {}", from.recv_timeout(Duration::from_millis(30)), began.elapsed() >= Duration::from_millis(30));
    to.send("first").unwrap();
    to.send("second").unwrap();
    println!("{:?} {:?}", from.recv_timeout(Duration::ZERO), from.try_iter().collect::<Vec<_>>());
    thread::scope(|s| {
        s.spawn(|| { thread::sleep(Duration::from_millis(20)); to.send("late").unwrap(); });
        println!("{:?}", from.recv_timeout(Duration::from_secs(60)));
    });
    let waits = thread::spawn(move || from.recv_timeout(Duration::from_secs(60)));
    thread::sleep(Duration::from_millis(20));
    drop(to);
    println!("{:?}", waits.join().unwrap() == Err(RecvTimeoutError::Disconnected));

    let (to, from) = channel();
    to.send(1).unwrap();
    drop(to);
    println!("{:?}", from.into_iter().collect::<Vec<i32>>());

    let (to, from) = channel();
    drop(from);
    println!("{}", to.send(7).unwrap_err().0);
    let (to, from) = channel();
    let held = Arc::new(());
    to.send(HasOne(to.clone(), held.clone())).unwrap();
    drop(from);
    println!("{}", Arc::strong_count(&held));
}
