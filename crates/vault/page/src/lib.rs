//! What a web page needs of the vault, as a small program of its own: it seals and opens the blocks of the disk. The
//! browser's own cryptography can't, because it only answers later, and a write has to be done before the next step.
//!
//! The page writes a key and records into the memory here, and calls one of the functions. It can only reach this memory.
#![no_std]
#[path = "../../src/disk.rs"]
mod disk;
use core::{cell::UnsafeCell, panic::PanicInfo};
use disk::{KEY_RECORD, RECORD};

/// Records at once: what the log reads.
const MANY: usize = 64;

struct Shared<T>(UnsafeCell<T>);
// SAFETY: a page has one thread here.
unsafe impl<T> Sync for Shared<T> {}
static KEY: Shared<[u8; 32]> = Shared(UnsafeCell::new([0; 32]));
static RECORDS: Shared<[[u8; RECORD]; MANY]> = Shared(UnsafeCell::new([[0; RECORD]; MANY]));

#[no_mangle]
pub extern "C" fn key() -> *mut u8 {
    KEY.0.get().cast()
}
#[no_mangle]
pub extern "C" fn records() -> *mut u8 {
    RECORDS.0.get().cast()
}
/// Seals this many records, which go to `place` and after that.
#[no_mangle]
pub extern "C" fn seal(place: u32, many: usize) {
    each(place, many, |key, place, r| {
        disk::seal(key, place, r);
        true
    });
}
/// The same for a key, where the first record begins.
#[no_mangle]
pub extern "C" fn seal_key() {
    each(0, 1, |key, _, r| {
        disk::seal_key(key, start(r));
        true
    });
}
#[no_mangle]
pub extern "C" fn open_key() -> bool {
    each(0, 1, |key, _, r| disk::open_key(key, start(r))) == 1
}
fn start(r: &mut [u8; RECORD]) -> &mut [u8; KEY_RECORD] {
    r.first_chunk_mut().expect("a record is longer")
}
/// Opens them, and says how many were what was sealed there.
#[no_mangle]
pub extern "C" fn open(place: u32, many: usize) -> usize {
    each(place, many, disk::open)
}

fn each(place: u32, many: usize, f: impl Fn(&[u8; 32], u32, &mut [u8; RECORD]) -> bool) -> usize {
    // SAFETY: nothing else runs until this returns, and no call is inside another.
    let (key, records) = unsafe { (&*KEY.0.get(), &mut *RECORDS.0.get()) };
    records[..many].iter_mut().zip(place..).filter_map(|(r, place)| f(key, place, r).then_some(())).count()
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}
