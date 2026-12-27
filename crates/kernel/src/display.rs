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
    /// What was drawn since it was last shown.
    fresh: Option<Rect>,
    pointer: Option<(i32, i32)>,
}

impl Display {
    pub fn new(screen: Screen) -> Self {
        let frame = vec![0; (screen.width * screen.height) as usize];
        let count = Box::leak(Box::new(AtomicU64::new(0)));
        log!("SCREEN {}x{} pixels={} count={}", screen.width, screen.height, frame.as_ptr() as u64, count.as_ptr() as u64);
        Display { screen, frame, count, fresh: None, pointer: None }
    }

    /// `f` returns the part that it may have changed.
    pub fn draw(&mut self, f: impl FnOnce(&mut Canvas) -> Rect) {
        let (w, h) = (self.screen.width, self.screen.height);
        self.count.fetch_add(1, SeqCst);
        fence(SeqCst);
        let r = f(&mut Canvas::new(&mut self.frame, w, h, w as usize));
        fence(SeqCst);
        self.count.fetch_add(1, SeqCst);
        self.fresh = Some(self.fresh.map_or(r, |old| old.around(&r)));
    }

    /// Bring the screen up to date, touching only what changed.
    pub fn show(&mut self, pointer: Option<(i32, i32)>) {
        let fresh = self.fresh.take();
        if let Some(r) = fresh {
            self.copy(r);
        }
        if pointer != self.pointer {
            if let Some((x, y)) = self.pointer {
                self.copy(Rect::new(x, y, POINTER.0, POINTER.1));
            }
        } else if fresh.is_none() {
            return;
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
