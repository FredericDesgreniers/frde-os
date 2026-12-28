//! The wire to screens elsewhere: a virtio console, which leads to the program that
//! runs this virtual machine. It's apart from the network, so nothing there can reach it.
use crate::{
    log,
    virtio::{self, Desc, Device, Queue},
};
use alloc::{boxed::Box, vec, vec::Vec};

const BUFFERS: usize = 32;
const BUFFER: usize = 16 << 10;

pub struct Wire {
    /// Kept because the queues are its own.
    _device: Device,
    receive: Queue<BUFFERS>,
    transmit: Queue<BUFFERS>,
    /// Buffers for both queues, shared with the device and never freed.
    incoming: *mut [u8; BUFFER],
    outgoing: *mut [u8; BUFFER],
    free: Vec<usize>,
}

impl Wire {
    pub fn find() -> Option<Wire> {
        let device = virtio::find(3, 0)?;
        let (receive, transmit) = (device.queue(0)?, device.queue(1)?);
        let buffers = || Box::into_raw(vec![[0u8; BUFFER]; BUFFERS].into_boxed_slice()).cast();
        let mut w = Wire { receive, transmit, incoming: buffers(), outgoing: buffers(), free: (0..BUFFERS).collect(), _device: device };
        (0..BUFFERS).for_each(|i| w.offer(i));
        w._device.ready();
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
            unsafe { core::ptr::copy_nonoverlapping(bytes.as_ptr(), at.cast::<u8>(), len) };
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
