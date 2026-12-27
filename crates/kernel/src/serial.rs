//! The debug console, on the first serial port.
use crate::cpu::{inb, outb};
use core::fmt;

const COM1: u16 = 0x3f8;

fn put(b: u8) {
    unsafe {
        // Give up rather than hang if nothing is draining the port.
        for _ in 0..200_000 {
            if inb(COM1 + 5) & 0x20 != 0 {
                break;
            }
        }
        outb(COM1, b);
    }
}

pub struct Console;
impl fmt::Write for Console {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        s.bytes().for_each(put);
        Ok(())
    }
}
#[macro_export]
macro_rules! log {
    ($($a:tt)*) => {{ use core::fmt::Write; let _ = writeln!($crate::serial::Console, $($a)*); }};
}

pub fn start() {
    unsafe {
        // 115200 baud, 8 data bits, FIFO on.
        for (r, v) in [(1, 0), (3, 0x80), (0, 1), (1, 0), (3, 3), (2, 0xc7), (4, 0x0b)] {
            outb(COM1 + r, v);
        }
    }
}
