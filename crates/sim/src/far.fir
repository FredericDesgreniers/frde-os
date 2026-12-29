//! `far.rs` for Fir, which can't compile the C in it. It's a program of its own (`examples/far.rs`),
//! that `FAR` names, and every process has one.
use crate::pipe::*;
use std::{process::{Child, Command, Stdio}, sync::{atomic::{AtomicU64, Ordering::Relaxed}, Mutex}};

static OTHER: Mutex<Option<Child>> = Mutex::new(None);
fn ask(parts: &[&[u8]]) -> Vec<Vec<u8>> {
    let mut other = OTHER.lock().unwrap();
    let far = other.get_or_insert_with(|| {
        let program = std::env::var("FAR").expect("FAR says where the program is");
        Command::new(program).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().expect("start the other end of the cable")
    });
    send(far.stdin.as_mut().unwrap(), parts).unwrap();
    receive(far.stdout.as_mut().unwrap()).expect("the other end of the cable has gone")
}

pub fn authority() -> Vec<u8> {
    ask(&[&[AUTHORITY], &0u64.to_le_bytes()]).remove(0)
}

pub struct Far(u64);
impl Far {
    pub fn new(seed: u64) -> Self {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let id = COUNT.fetch_add(1, Relaxed);
        ask(&[&[NEW], &id.to_le_bytes(), &seed.to_le_bytes()]);
        Far(id)
    }
    pub fn step(&mut self, now: u64, leases: Option<u32>, frames: Vec<Vec<u8>>) -> (Vec<Vec<u8>>, Vec<String>) {
        let (id, now, leases) = (self.0.to_le_bytes(), now.to_le_bytes(), leases.map_or(u64::MAX, u64::from).to_le_bytes());
        let mut parts: Vec<&[u8]> = vec![&[STEP], &id, &now, &leases];
        parts.extend(frames.iter().map(|f| &f[..]));
        let mut a = ask(&parts);
        let count = number(&a.remove(0)) as usize;
        let posted = a.split_off(count);
        (a, posted.into_iter().map(|p| String::from_utf8(p).unwrap()).collect())
    }
}
impl Drop for Far {
    fn drop(&mut self) {
        ask(&[&[DROP], &self.0.to_le_bytes()]);
    }
}
