use super::memory::{give_unused_memory_to_others, GivesMemoryBackAtItsEnd};
use std::collections::BinaryHeap;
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
pub fn each_given_away<T: Send, R: Send>(all: Vec<T>, f: impl Fn(T) -> R + Sync) -> Vec<R> {
    let all: Vec<Mutex<Option<T>>> = all.into_iter().map(|t| Mutex::new(Some(t))).collect();
    each(&all, |t| f(t.lock().unwrap().take().unwrap()))
}

pub fn spread<T: Send + Ord>(start: Vec<T>, f: impl Fn(T, &mut Vec<T>) + Sync) {
    spread_highest_first(start, |_| 0, f)
}
pub fn spread_highest_first<T: Send + Ord>(start: Vec<T>, rank: impl Fn(&T) -> u64 + Sync, f: impl Fn(T, &mut Vec<T>) + Sync) {
    struct Work<T> {
        all: BinaryHeap<(u64, T)>,
        busy: usize,
    }
    let ranked = |t: T| (rank(&t), t);
    let work = Mutex::new(Work { all: start.into_iter().map(ranked).collect(), busy: 0 });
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
                }
                while w.all.is_empty() {
                    if w.busy == 0 {
                        wake.notify_all();
                        return;
                    }
                    w = wake.wait(w).unwrap();
                }
                let fair_share = (w.all.len() / (threads() * 2)).clamp(1, 64);
                mine.extend((0..fair_share).map_while(|_| w.all.pop()).map(|x| x.1));
                mine.reverse();
                w.busy += 1;
                busy = true;
            }
            let t = mine.pop().unwrap();
            f(t, &mut more);
            if !more.is_empty() {
                let mut w = work.lock().unwrap();
                w.all.extend(more.drain(..).map(ranked));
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
