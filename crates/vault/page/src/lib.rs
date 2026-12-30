//! What a web page needs of the vault, as a small program of its own: it seals and opens the blocks of the disk. The
//! browser's own cryptography can't, because it only answers later, and a write has to be done before the next step.
//!
//! The page writes a key and records into the memory here, and calls one of the functions. It can only reach this memory.
#![no_std]
#[path = "../../src/disk.rs"]
mod disk;
use core::{cell::UnsafeCell, panic::PanicInfo};
use disk::{KEY_RECORD, RECORD};

const MOST_RECORDS_AT_ONCE: usize = 64;

struct Shared<T>(UnsafeCell<T>);
// SAFETY: a page has one thread here.
unsafe impl<T> Sync for Shared<T> {}
static KEY: Shared<[u8; 32]> = Shared(UnsafeCell::new([0; 32]));
static RECORDS: Shared<[[u8; RECORD]; MOST_RECORDS_AT_ONCE]> = Shared(UnsafeCell::new([[0; RECORD]; MOST_RECORDS_AT_ONCE]));

#[no_mangle]
pub extern "C" fn key() -> *mut u8 {
    KEY.0.get().cast()
}
#[no_mangle]
pub extern "C" fn records() -> *mut u8 {
    RECORDS.0.get().cast()
}
#[no_mangle]
pub extern "C" fn seal(first_place: u32, many: usize) {
    count_true(first_place, many, |key, place, r| {
        disk::seal(key, place, r);
        true
    });
}
#[no_mangle]
pub extern "C" fn seal_key() {
    count_true(0, 1, |key, _, r| {
        disk::seal_key(key, key_at_start_of(r));
        true
    });
}
#[no_mangle]
pub extern "C" fn open_key() -> bool {
    count_true(0, 1, |key, _, r| disk::open_key(key, key_at_start_of(r))) == 1
}
fn key_at_start_of(r: &mut [u8; RECORD]) -> &mut [u8; KEY_RECORD] {
    r.first_chunk_mut().expect("a record is longer")
}
#[no_mangle]
pub extern "C" fn open(first_place: u32, many: usize) -> usize {
    count_true(first_place, many, disk::open)
}

fn count_true(first_place: u32, many: usize, f: impl Fn(&[u8; 32], u32, &mut [u8; RECORD]) -> bool) -> usize {
    // SAFETY: nothing else runs until this returns, and no call is inside another.
    let (key, records) = unsafe { (&*KEY.0.get(), &mut *RECORDS.0.get()) };
    records[..many].iter_mut().zip(first_place..).filter_map(|(r, place)| f(key, place, r).then_some(())).count()
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}
