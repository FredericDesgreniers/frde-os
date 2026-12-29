//! Disks: virtio block over PCI, or memory when there is none.
use crate::{
    cpu::uptime,
    log,
    virtio::{self, Desc, Device, Queue, NEXT},
};
use alloc::{boxed::Box, vec::Vec};
use core::{hint::spin_loop, ptr};
use fos_log::{BlockDevice, IoError, BLOCK};

pub enum Disk {
    Virtio(Box<Virtio>),
    /// Works like a disk until the power goes.
    Memory(Vec<u8>),
}

impl BlockDevice for Disk {
    fn blocks(&self) -> u64 {
        match self {
            Disk::Virtio(v) => v.sectors / 8,
            Disk::Memory(m) => (m.len() / BLOCK) as u64,
        }
    }
    fn read(&mut self, block: u64, buf: &mut [u8]) -> Result<(), IoError> {
        match self {
            Disk::Virtio(v) => v.request(READ, block * 8, buf.as_mut_ptr(), buf.len()),
            Disk::Memory(m) => {
                let at = block as usize * BLOCK;
                buf.copy_from_slice(m.get(at..at + buf.len()).ok_or(IoError)?);
                Ok(())
            }
        }
    }
    fn write(&mut self, block: u64, buf: &[u8]) -> Result<(), IoError> {
        match self {
            // The device only reads this buffer.
            Disk::Virtio(v) => v.request(WRITE, block * 8, buf.as_ptr().cast_mut(), buf.len()),
            Disk::Memory(m) => {
                let at = block as usize * BLOCK;
                m.get_mut(at..at + buf.len()).ok_or(IoError)?.copy_from_slice(buf);
                Ok(())
            }
        }
    }
    fn flush(&mut self) -> Result<(), IoError> {
        match self {
            Disk::Virtio(v) if v.can_flush => v.request(FLUSH, 0, ptr::null_mut(), 0),
            _ => Ok(()),
        }
    }
}

const READ: u32 = 0;
const WRITE: u32 = 1;
const FLUSH: u32 = 4;
const CAN_FLUSH: u64 = 1 << 9;
const TIMEOUT_MS: u64 = 5000;
const MAX_TRANSFER: usize = 1 << 20;

#[repr(C, align(16))]
struct Request {
    kind: u32,
    reserved: u32,
    sector: u64,
    status: u8,
}

pub struct Virtio {
    device: Device,
    queue: Queue<8>,
    /// Shared with the device, so it is boxed and never moves.
    request: *mut Request,
    sectors: u64,
    can_flush: bool,
    dead: bool,
}

pub fn find() -> Option<Disk> {
    let device = virtio::find(2, CAN_FLUSH)?;
    let queue = device.queue(0)?;
    device.ready();
    let sectors = unsafe {
        virtio::get::<u32>(device.config) as u64 | (virtio::get::<u32>(device.config + 4) as u64) << 32
    };
    let request = Box::into_raw(Box::new(Request { kind: 0, reserved: 0, sector: 0, status: 0 }));
    let can_flush = device.features & CAN_FLUSH != 0;
    Some(Disk::Virtio(Box::new(Virtio { device, queue, request, sectors, can_flush, dead: false })))
}

impl Virtio {
    fn request(&mut self, kind: u32, sector: u64, data: *mut u8, len: usize) -> Result<(), IoError> {
        if sector + (len / 512) as u64 > self.sectors {
            return Err(IoError);
        }
        let mut done = 0;
        loop {
            let n = (len - done).min(MAX_TRANSFER);
            self.transfer(kind, sector + (done / 512) as u64, data.wrapping_add(done), n)?;
            done += n;
            if done >= len {
                return Ok(());
            }
        }
    }

    fn transfer(&mut self, kind: u32, sector: u64, data: *mut u8, len: usize) -> Result<(), IoError> {
        if self.dead {
            return Err(IoError);
        }
        let r = self.request;
        unsafe { r.write_volatile(Request { kind, reserved: 0, sector, status: 0xff }) };
        let status = unsafe { ptr::addr_of!((*r).status) };
        let write_back = if kind == READ { virtio::WRITE } else { 0 };
        let last = if len > 0 { 2 } else { 1 };
        self.queue.describe(0, Desc { addr: r as u64, len: 16, flags: NEXT, next: 1 });
        if len > 0 {
            self.queue.describe(1, Desc { addr: data as u64, len: len as u32, flags: NEXT | write_back, next: 2 });
        }
        self.queue.describe(last, Desc { addr: status as u64, len: 1, flags: virtio::WRITE, next: 0 });
        self.queue.submit(0);
        self.queue.ring();
        let deadline = uptime() + TIMEOUT_MS;
        while self.queue.done().is_none() {
            if uptime() > deadline {
                // It must not write to memory we reuse.
                self.device.reset();
                self.dead = true;
                log!("disk: request timed out");
                return Err(IoError);
            }
            spin_loop();
        }
        if unsafe { status.read_volatile() } == 0 { Ok(()) } else { Err(IoError) }
    }
}
