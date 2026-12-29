//! The wire to screens elsewhere: a port of a virtio console, which leads to the program that
//! runs this virtual machine. It's apart from the network, so nothing there can reach it.
//!
//! The console itself, port 0, would throw away what the other end has no room for. The
//! ports after it wait, and we get a buffer back only when all of it was taken.
use crate::{
    log,
    virtio::{self, Desc, Device, Queue},
};
use alloc::{boxed::Box, vec, vec::Vec};
use core::ptr;

const BUFFERS: usize = 32;
const BUFFER: usize = 16 << 10;
/// The device has more ports than the console itself.
const PORTS: u64 = 1 << 1;
/// What we tell the device about itself or a port, in its own numbers.
const DEVICE_READY: u16 = 0;
const PORT_READY: u16 = 3;
const PORT_OPEN: u16 = 6;

#[repr(C)]
struct Control {
    port: u32,
    what: u16,
    value: u16,
}

pub struct Wire {
    /// Kept because the queues are its own.
    _device: Device,
    receive: Queue<BUFFERS>,
    transmit: Queue<BUFFERS>,
    control: Queue<BUFFERS>,
    /// Buffers for both queues, shared with the device and never freed.
    incoming: *mut [u8; BUFFER],
    outgoing: *mut [u8; BUFFER],
    free: Vec<usize>,
}

impl Wire {
    pub fn find() -> Option<Wire> {
        let device = virtio::find(3, PORTS)?;
        if device.features & PORTS == 0 {
            return None;
        }
        // Port 0 has the first two, then come those for control, and then port 1. What the device
        // says about its ports has no buffers, so it's dropped: there is only this one.
        let (control, receive, transmit) = (device.queue(3)?, device.queue(4)?, device.queue(5)?);
        let buffers = || Box::into_raw(vec![[0u8; BUFFER]; BUFFERS].into_boxed_slice()).cast();
        let mut w = Wire { receive, transmit, incoming: buffers(), outgoing: buffers(), free: (0..BUFFERS).collect(), control, _device: device };
        (0..BUFFERS).for_each(|i| w.offer(i));
        w._device.ready();
        // Never freed, because the device reads it whenever it likes.
        let opening = [(0, DEVICE_READY), (1, PORT_READY), (1, PORT_OPEN)].map(|(port, what)| Control { port, what, value: 1 });
        for (i, c) in Box::leak(Box::new(opening)).iter().enumerate() {
            w.control.describe(i, Desc { addr: ptr::from_ref(c) as u64, len: size_of::<Control>() as u32, flags: 0, next: 0 });
            w.control.submit(i as u16);
        }
        w.control.ring();
        w.receive.ring();
        log!("wire: found");
        Some(w)
    }

    /// Give a buffer to the device to receive into.
    fn offer(&mut self, i: usize) {
        let addr = self.incoming.wrapping_add(i) as u64;
        self.receive.describe(i, Desc { addr, len: BUFFER as u32, flags: virtio::WRITE, next: 0 });
        self.receive.submit(i as u16);
    }

    /// What came in since the last time. At most what fits the buffers, so that there's time for everything else.
    pub fn receive(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        for _ in 0..BUFFERS {
            let Some((i, len)) = self.receive.done() else { break };
            // SAFETY: `done` only gives numbers of buffers, and the device is finished with this one until we offer it again.
            let buffer = unsafe { core::slice::from_raw_parts(self.incoming.add(i).cast::<u8>(), len.min(BUFFER)) };
            out.extend_from_slice(buffer);
            self.offer(i);
        }
        if !out.is_empty() {
            self.receive.ring();
        }
        out
    }

    /// Send what `next` has, at most the number of bytes that it's asked for, while there's room. True if there was any.
    pub fn send(&mut self, mut next: impl FnMut(usize) -> Vec<u8>) -> bool {
        while let Some((i, _)) = self.transmit.done() {
            self.free.push(i);
        }
        let mut sent = false;
        while let Some(i) = self.free.pop() {
            let bytes = next(BUFFER);
            if bytes.is_empty() {
                self.free.push(i);
                break;
            }
            let len = bytes.len().min(BUFFER);
            let at = self.outgoing.wrapping_add(i);
            // SAFETY: a free buffer is only ours, and `len` bytes fit in it.
            unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), at.cast::<u8>(), len) };
            self.transmit.describe(i, Desc { addr: at as u64, len: len as u32, flags: 0, next: 0 });
            self.transmit.submit(i as u16);
            sent = true;
        }
        if sent {
            self.transmit.ring();
        }
        sent
    }
}
