//! Frames are drawn in memory and then copied to the screen, with the mouse
//! pointer added last. A virtual machine's host can read them from memory too.
use crate::{efi::Screen, log};
use alloc::{boxed::Box, vec, vec::Vec};
use core::{
    ptr,
    sync::atomic::{fence, AtomicU64, Ordering::SeqCst},
};
use fos_ui::{Canvas, Rect};

const POINTER: (i32, i32) = (11, 17);

pub struct Display {
    screen: Screen,
    frame: Vec<u32>,
    /// Goes up when drawing starts and again when it ends, so it is odd meanwhile.
    count: &'static AtomicU64,
    fresh: bool,
    pointer: Option<(i32, i32)>,
}

impl Display {
    pub fn new(screen: Screen) -> Self {
        let frame = vec![0; (screen.width * screen.height) as usize];
        let count = Box::leak(Box::new(AtomicU64::new(0)));
        log!("SCREEN {}x{} pixels={} count={}", screen.width, screen.height, frame.as_ptr() as u64, count.as_ptr() as u64);
        Display { screen, frame, count, fresh: false, pointer: None }
    }

    pub fn draw(&mut self, f: impl FnOnce(&mut Canvas)) {
        let (w, h) = (self.screen.width, self.screen.height);
        self.count.fetch_add(1, SeqCst);
        fence(SeqCst);
        f(&mut Canvas::new(&mut self.frame, w, h, w as usize));
        fence(SeqCst);
        self.count.fetch_add(1, SeqCst);
        self.fresh = true;
    }

    /// Bring the screen up to date, touching only what changed.
    pub fn show(&mut self, pointer: Option<(i32, i32)>) {
        if core::mem::take(&mut self.fresh) {
            self.copy(Rect::new(0, 0, self.screen.width, self.screen.height));
        } else if pointer == self.pointer {
            return;
        } else if let Some((x, y)) = self.pointer {
            self.copy(Rect::new(x, y, POINTER.0, POINTER.1));
        }
        self.pointer = pointer;
        let Some((x, y)) = pointer else { return };
        // An arrow: a dark outline around a light body.
        for dy in 0..POINTER.1 {
            for dx in 0..=(dy * 2 / 3) {
                let edge = dx == 0 || dy == POINTER.1 - 1 || dx == dy * 2 / 3;
                if x + dx < self.screen.width && y + dy < self.screen.height {
                    // Grey, so the order of colours doesn't matter.
                    let to = (y + dy) as usize * self.screen.stride + (x + dx) as usize;
                    unsafe { self.screen.base.add(to).write_volatile(if edge { 0x101010 } else { 0xf8f8f8 }) };
                }
            }
        }
    }

    fn copy(&self, r: Rect) {
        let w = self.screen.width;
        let r = r.intersect(&Rect::new(0, 0, w, self.screen.height));
        for y in r.y..r.y + r.h {
            let row = &self.frame[(y * w + r.x) as usize..][..r.w as usize];
            unsafe {
                let to = self.screen.base.add(y as usize * self.screen.stride + r.x as usize);
                if self.screen.swap {
                    for (x, p) in row.iter().enumerate() {
                        to.add(x).write_volatile(p.swap_bytes() >> 8);
                    }
                } else {
                    ptr::copy_nonoverlapping(row.as_ptr(), to, r.w as usize);
                }
            }
        }
    }
}
