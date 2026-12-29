//! Finding devices on the PCI bus and talking to virtio ones through queues of
//! buffers in shared memory. Everything is polled, so there are no interrupts.
use crate::cpu::{inl, map_device, outl, uptime};
use alloc::boxed::Box;
use core::{
    hint::spin_loop,
    ptr,
    sync::atomic::{fence, Ordering::SeqCst},
};

const VERSION_1: u64 = 1 << 32;
pub const NEXT: u16 = 1;
/// The device writes to this buffer.
pub const WRITE: u16 = 2;

fn pci_read(dev: u32, reg: u32) -> u32 {
    unsafe {
        outl(0xcf8, 0x8000_0000 | dev << 8 | (reg & 0xfc));
        inl(0xcfc)
    }
}
fn pci_write(dev: u32, reg: u32, v: u32) {
    unsafe {
        outl(0xcf8, 0x8000_0000 | dev << 8 | (reg & 0xfc));
        outl(0xcfc, v);
    }
}

pub unsafe fn get<T>(a: u64) -> T {
    (a as *const T).read_volatile()
}
unsafe fn set<T>(a: u64, v: T) {
    (a as *mut T).write_volatile(v)
}

pub struct Device {
    common: u64,
    notify: u64,
    multiplier: u64,
    /// The device's own registers.
    pub config: u64,
    pub features: u64,
}

/// Start the first virtio device of a kind (1 is network, 2 is disk, 3 is a console), using
/// those of `wanted` features that it has.
pub fn find(kind: u32, wanted: u64) -> Option<Device> {
    for dev in 0..0x10000u32 {
        // Skip functions 1-7 of devices that only have one.
        if dev & 7 != 0 && pci_read(dev & !7, 0x0c) >> 16 & 0x80 == 0 {
            continue;
        }
        let id = pci_read(dev, 0);
        if id == (0x1040 + kind) << 16 | 0x1af4 || id == (0x0fff + kind) << 16 | 0x1af4 {
            if let Some(d) = unsafe { Device::start(dev, wanted | VERSION_1) } {
                return Some(d);
            }
        }
    }
    None
}

impl Device {
    unsafe fn start(dev: u32, wanted: u64) -> Option<Device> {
        let bar = |n: u32| {
            let lo = pci_read(dev, 0x10 + n * 4);
            let hi = if lo & 6 == 4 { pci_read(dev, 0x14 + n * 4) } else { 0 };
            (lo & 1 == 0).then_some((hi as u64) << 32 | (lo & !15) as u64)
        };
        pci_write(dev, 4, pci_read(dev, 4) | 6);
        let mut d = Device { common: 0, notify: 0, multiplier: 0, config: 0, features: 0 };
        let mut cap = pci_read(dev, 0x34) & 0xfc;
        for _ in 0..48 {
            if cap == 0 {
                break;
            }
            let head = pci_read(dev, cap);
            if head & 0xff == 9 {
                let (kind, index) = (head >> 24, pci_read(dev, cap + 4) & 0xff);
                let (offset, len) = (pci_read(dev, cap + 8), pci_read(dev, cap + 12));
                if let (1..=4, true) = (kind, index < 6) {
                    let base = bar(index)? + offset as u64;
                    map_device(base, len as u64);
                    match kind {
                        1 => d.common = base,
                        2 => {
                            d.notify = base;
                            d.multiplier = pci_read(dev, cap + 16) as u64;
                        }
                        4 => d.config = base,
                        _ => {}
                    }
                }
            }
            cap = head >> 8 & 0xfc;
        }
        if d.common == 0 || d.notify == 0 || d.config == 0 {
            return None;
        }

        d.reset();
        let deadline = uptime() + 1000;
        while get::<u8>(d.common + 20) != 0 {
            if uptime() > deadline {
                return None;
            }
            spin_loop();
        }
        d.status(3);
        for half in 0..2u32 {
            set(d.common, half);
            d.features |= (get::<u32>(d.common + 4) as u64) << (32 * half);
        }
        d.features &= wanted;
        if d.features & VERSION_1 == 0 {
            return None;
        }
        for half in 0..2u32 {
            set(d.common + 8, half);
            set(d.common + 12, (d.features >> (32 * half)) as u32);
        }
        d.status(11);
        (get::<u8>(d.common + 20) & 8 != 0).then_some(d)
    }

    unsafe fn status(&self, v: u8) {
        set(self.common + 20, v)
    }
    /// All queues are set up, so the device may begin.
    pub fn ready(&self) {
        unsafe { self.status(15) }
    }
    /// Stop the device, so that it no longer touches our memory.
    pub fn reset(&self) {
        unsafe { self.status(0) }
    }

    pub fn queue<const N: usize>(&self, index: u16) -> Option<Queue<N>> {
        unsafe {
            let c = self.common;
            set(c + 22, index);
            if (get::<u16>(c + 24) as usize) < N {
                return None;
            }
            set(c + 24, N as u16);
            // Never freed: the device keeps using it. Our addresses are physical
            // ones, so it can use them as they are.
            let ring = Box::into_raw(Box::new(core::mem::zeroed::<Ring<N>>()));
            set(c + 32, ptr::addr_of!((*ring).desc) as u64);
            set(c + 40, ptr::addr_of!((*ring).avail) as u64);
            set(c + 48, ptr::addr_of!((*ring).used) as u64);
            (*ring).avail.flags = 1; // No interrupts, please.
            let bell = self.notify + get::<u16>(c + 30) as u64 * self.multiplier;
            set(c + 28, 1u16);
            Some(Queue { ring, bell, index, sent: 0, seen: 0 })
        }
    }
}

#[repr(C, align(16))]
#[derive(Clone, Copy)]
pub struct Desc {
    pub addr: u64,
    pub len: u32,
    pub flags: u16,
    pub next: u16,
}
#[repr(C)]
struct Avail<const N: usize> {
    flags: u16,
    index: u16,
    ring: [u16; N],
}
#[repr(C, align(4))]
struct Used<const N: usize> {
    flags: u16,
    index: u16,
    ring: [[u32; 2]; N],
}
#[repr(C, align(4096))]
struct Ring<const N: usize> {
    desc: [Desc; N],
    avail: Avail<N>,
    used: Used<N>,
}

pub struct Queue<const N: usize> {
    ring: *mut Ring<N>,
    bell: u64,
    index: u16,
    sent: u16,
    seen: u16,
}

impl<const N: usize> Queue<N> {
    pub fn describe(&mut self, i: usize, d: Desc) {
        assert!(i < N);
        unsafe { ptr::addr_of_mut!((*self.ring).desc[i]).write_volatile(d) }
    }
    /// Hand over the buffers starting at descriptor `head`.
    pub fn submit(&mut self, head: u16) {
        unsafe {
            let a = ptr::addr_of_mut!((*self.ring).avail);
            ptr::addr_of_mut!((*a).ring[self.sent as usize % N]).write_volatile(head);
            fence(SeqCst);
            self.sent = self.sent.wrapping_add(1);
            ptr::addr_of_mut!((*a).index).write_volatile(self.sent);
        }
    }
    /// Tell the device to look.
    pub fn ring(&self) {
        fence(SeqCst);
        unsafe { set(self.bell, self.index) }
    }
    /// The next descriptor the device is done with, and how much it wrote.
    pub fn done(&mut self) -> Option<(usize, usize)> {
        unsafe {
            let u = ptr::addr_of!((*self.ring).used);
            if ptr::addr_of!((*u).index).read_volatile() == self.seen {
                return None;
            }
            fence(SeqCst);
            let [id, len] = ptr::addr_of!((*u).ring[self.seen as usize % N]).read_volatile();
            self.seen = self.seen.wrapping_add(1);
            assert!((id as usize) < N, "a device returned a buffer it was never given");
            Some((id as usize, len as usize))
        }
    }
}
