use super::memory::{give_unused_memory_to_others, GivesMemoryBackAtItsEnd};
use std::sync::{
    atomic::{AtomicUsize, Ordering::*},
    Mutex,
};

pub fn threads() -> usize {
    static N: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *N.get_or_init(|| {
        let own = std::env::var("FRDE_THREADS").ok().and_then(|n| n.parse().ok());
        own.unwrap_or_else(|| std::thread::available_parallelism().map_or(4, |n| n.get()).min(16))
    })
}
const STACK: usize = 256 << 20;

pub fn on_big_stack<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> R {
    std::thread::Builder::new().stack_size(STACK).spawn(f).unwrap().join().unwrap_or_else(|_| std::process::exit(101))
}

pub fn each<T: Sync, R: Send>(all: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let n = threads().min(all.len());
    if n <= 1 {
        return all.iter().map(f).collect();
    }
    give_unused_memory_to_others();
    let next = AtomicUsize::new(0);
    let step = (all.len() / (n * 16)).max(1);
    let mut parts: Vec<(usize, Vec<R>)> = std::thread::scope(|s| {
        let work = || {
            let _dropped_last = GivesMemoryBackAtItsEnd;
            let mut out = vec![];
            loop {
                let from = next.fetch_add(step, Relaxed);
                if from >= all.len() {
                    return out;
                }
                out.push((from, all[from..(from + step).min(all.len())].iter().map(&f).collect::<Vec<R>>()));
            }
        };
        let hands: Vec<_> = (0..n).map(|_| std::thread::Builder::new().stack_size(STACK).spawn_scoped(s, work).unwrap()).collect();
        hands.into_iter().flat_map(|h| h.join().unwrap_or_else(|_| std::process::exit(101))).collect()
    });
    parts.sort_by_key(|p| p.0);
    parts.into_iter().flat_map(|p| p.1).collect()
}

pub fn spread<T: Send>(start: Vec<T>, f: impl Fn(T, &mut Vec<T>) + Sync) {
    struct Work<T> {
        all: Vec<T>,
        busy: usize,
    }
    let work = Mutex::new(Work { all: start, busy: 0 });
    let wake = std::sync::Condvar::new();
    let hand = || {
        let mut mine: Vec<T> = vec![];
        let mut more = vec![];
        let mut busy = false;
        loop {
            if mine.is_empty() {
                let mut w = work.lock().unwrap();
                if busy {
                    w.busy -= 1;
                    busy = false;
                }
                while w.all.is_empty() {
                    if w.busy == 0 {
                        wake.notify_all();
                        return;
                    }
                    w = wake.wait(w).unwrap();
                }
                let fair_share = (w.all.len() / (threads() * 2)).clamp(1, 64);
                let from = w.all.len() - fair_share;
                mine.extend(w.all.drain(from..));
                w.busy += 1;
                busy = true;
            }
            let t = mine.pop().unwrap();
            f(t, &mut more);
            if !more.is_empty() {
                let mut w = work.lock().unwrap();
                w.all.append(&mut more);
                drop(w);
                wake.notify_all();
            }
        }
    };
    if threads() <= 1 {
        return hand();
    }
    give_unused_memory_to_others();
    std::thread::scope(|s| {
        for _ in 0..threads() {
            let work = || {
                let _dropped_last = GivesMemoryBackAtItsEnd;
                hand()
            };
            std::thread::Builder::new().stack_size(STACK).spawn_scoped(s, work).unwrap();
        }
    });
}
