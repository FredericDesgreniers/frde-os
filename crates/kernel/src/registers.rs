//! Looks whether an interrupt leaves the vector registers as they were. Only in the kernel that `./os e2e` builds for this.
use crate::{cpu::{let_run, Racy}, efi::Range};
use core::{ptr, sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}};

#[repr(C, align(4096))]
struct Page([u8; 4096]);
static CODE: Racy<Page> = Racy::new(Page([0; 4096]));
const SPOIL: usize = 2048;
static READY: AtomicBool = AtomicBool::new(false);
static SPOILT: AtomicU64 = AtomicU64::new(0);

/// Every interrupt calls this, and it leaves nothing as it was.
pub fn spoil() {
    if READY.load(Relaxed) {
        // SAFETY: `check` has put a function there that only changes registers which a call may change.
        unsafe { at::<extern "C" fn()>(SPOIL)() }
        SPOILT.fetch_add(1, Relaxed);
    }
}

unsafe fn at<F: Copy>(offset: usize) -> F {
    let place = CODE.get() as usize + offset;
    ptr::from_ref(&place).cast::<F>().read()
}

struct Code([u8; 4096], usize);
impl Code {
    fn put(&mut self, bytes: &[u8]) {
        self.0[self.1..][..bytes.len()].copy_from_slice(bytes);
        self.1 += bytes.len();
    }
    /// movups between each register and the memory at rdi + `offset`. 0x10 fills the registers, and 0x11 the memory.
    fn every(&mut self, what: u8, offset: u32) {
        for i in 0..16 {
            if i > 7 {
                self.put(&[0x44]);
            }
            self.put(&[0x0f, what, 0x87 | (i & 7) << 3]);
            self.put(&(offset + i as u32 * 16).to_le_bytes());
        }
    }
}

/// Fills all of them, waits while interrupts come, and compares.
pub fn check() {
    let mut code = Code([0; 4096], 0);
    code.every(0x10, 0);
    // Until the number at rsi is as large as rdx: cmp [rsi], rdx; jb.
    code.put(&[0x48, 0x39, 0x16, 0x72, 0xfb]);
    code.every(0x11, 256);
    code.put(&[0xc3]);
    code.1 = SPOIL;
    for i in 0..16 {
        // pcmpeqd: every bit is set.
        code.put(&[0x66]);
        if i > 7 {
            code.put(&[0x45]);
        }
        code.put(&[0x0f, 0x76, 0xc0 | (i & 7) << 3 | i & 7]);
    }
    code.put(&[0xc3]);

    let mut values: [u8; 512] = core::array::from_fn(|i| if i < 256 { i as u8 } else { 0 });
    // SAFETY: nobody runs what is there yet, and it's a page of its own, so nothing else changes with it.
    unsafe {
        (*CODE.get()).0 = code.0;
        let_run(Range { start: CODE.get() as u64, len: 4096 });
        READY.store(true, Relaxed);
        let keep: extern "C" fn(*mut u8, *const AtomicU64, u64) = at(0);
        keep(values.as_mut_ptr(), &SPOILT, 50);
        READY.store(false, Relaxed);
    }
    let bad = (0..256).find(|i| values[256 + i] != *i as u8);
    assert!(bad.is_none(), "an interrupt changed vector register {}", bad.unwrap_or(0) / 16);
    log!("REGISTERS kept through {} interrupts", SPOILT.load(Relaxed));
}
