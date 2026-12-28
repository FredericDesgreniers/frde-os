//! PS/2 keyboard and mouse. US layout.
use crate::cpu::{inb, outb, quiet, Racy};
use fos_shell::{Edit, Key, To};

const RING: usize = 1024;
/// Raw bytes from the controller; the flag marks mouse bytes.
struct Ring {
    data: [(u8, bool); RING],
    head: usize,
    tail: usize,
}
static RX: Racy<Ring> = Racy::new(Ring { data: [(0, false); RING], head: 0, tail: 0 });

pub fn on_interrupt() {
    unsafe {
        let r = &mut *RX.get();
        for _ in 0..32 {
            let status = inb(0x64);
            if status & 1 == 0 || status == 0xff {
                break;
            }
            let b = inb(0x60);
            if r.head - r.tail < RING {
                r.data[r.head % RING] = (b, status & 0x20 != 0);
                r.head += 1;
            }
        }
    }
}

pub enum Input {
    Key(Key),
    /// `held` is whether the button is down.
    Move { dx: i32, dy: i32, held: bool },
    /// The button went down, and came up again.
    Down,
    Up,
    /// Notches, downwards.
    Wheel(i32),
}

#[derive(Default)]
pub struct Decoder {
    shift: bool,
    ctrl: bool,
    caps: bool,
    extended: bool,
    packet: [u8; 4],
    /// The mouse has a wheel, so its packets have a fourth byte.
    wheel: bool,
    filled: usize,
    pressed: bool,
    /// The rest of what the last packet said.
    more: [Option<Input>; 2],
}

unsafe fn wait(mask: u8, want: u8) -> bool {
    (0..100_000).any(|_| inb(0x64) & mask == want)
}
unsafe fn command(c: u8) {
    wait(2, 0);
    outb(0x64, c);
}
unsafe fn write(b: u8) {
    wait(2, 0);
    outb(0x60, b);
}
unsafe fn read() -> Option<u8> {
    wait(1, 1).then(|| inb(0x60))
}

impl Decoder {
    /// Set the controller up. Harmless if there isn't one.
    pub fn start() -> Self {
        let wheel = quiet(|| unsafe {
            if inb(0x64) == 0xff {
                return false;
            }
            command(0xad);
            command(0xa7);
            for _ in 0..64 {
                if inb(0x64) & 1 == 0 {
                    break;
                }
                inb(0x60);
            }
            command(0x20);
            let config = read().unwrap_or(0x44);
            command(0x60);
            // Both interrupts on, both clocks on, translate to scan code set 1.
            write((config | 0x43) & !0x30);
            command(0xae);
            command(0xa8);
            let mouse = |b: u8| {
                command(0xd4);
                write(b);
                read()
            };
            mouse(0xf6);
            // Setting these rates in this order asks for the wheel.
            for b in [0xf3, 200, 0xf3, 100, 0xf3, 80, 0xf2] {
                mouse(b);
            }
            let wheel = read() == Some(3);
            mouse(0xf4);
            write(0xf4);
            read();
            wheel
        });
        Self { wheel, ..Self::default() }
    }

    pub fn next(&mut self) -> Option<Input> {
        loop {
            if let Some(i) = self.more.iter_mut().find_map(Option::take) {
                return Some(i);
            }
            let (b, mouse) = quiet(|| unsafe {
                let r = &mut *RX.get();
                (r.head != r.tail).then(|| {
                    let b = r.data[r.tail % RING];
                    r.tail += 1;
                    b
                })
            })?;
            let out = if mouse { self.mouse(b) } else { self.keyboard(b).map(Input::Key) };
            if out.is_some() {
                return out;
            }
        }
    }

    fn mouse(&mut self, b: u8) -> Option<Input> {
        // Bit 3 of the first byte is always set, so use it to stay in step.
        if self.filled == 0 && b & 8 == 0 {
            return None;
        }
        self.packet[self.filled] = b;
        self.filled += 1;
        if self.filled < 3 + self.wheel as usize {
            return None;
        }
        self.filled = 0;
        let [flags, x, y, z] = self.packet;
        let down = flags & 1 != 0;
        let held = core::mem::replace(&mut self.pressed, down);
        // A quick turn takes more than the four bits that a slow one needs, and has its sign in the eighth.
        let turned = (z as i8) as i32;
        // One packet can say all of it at once. It moved before it was pressed or let go.
        self.more = [
            (held != down).then_some(if down { Input::Down } else { Input::Up }),
            (self.wheel && turned != 0).then_some(Input::Wheel(turned)),
        ];
        let dx = x as i32 - ((flags as i32) << 4 & 0x100);
        let dy = y as i32 - ((flags as i32) << 3 & 0x100);
        // Too far to say how far.
        let known = flags & 0xc0 == 0;
        (known && (dx, dy) != (0, 0)).then_some(Input::Move { dx, dy: -dy, held })
    }

    /// Left, Right, Home and End, with what is held down beside them.
    fn travel(&self, code: u8) -> Key {
        let to = match (code, self.ctrl) {
            (0x4b, false) => To::Left,
            (0x4b, true) => To::WordLeft,
            (0x4d, false) => To::Right,
            (0x4d, true) => To::WordRight,
            (0x47, _) => To::Start,
            _ => To::End,
        };
        match to {
            _ if self.shift => Key::Edit(Edit::Select(to)),
            To::Left => Key::Left,
            To::Right => Key::Right,
            _ => Key::Edit(Edit::Move(to)),
        }
    }

    fn keyboard(&mut self, b: u8) -> Option<Key> {
        if b == 0xe0 {
            self.extended = true;
            return None;
        }
        let extended = core::mem::take(&mut self.extended);
        let (code, down) = (b & 0x7f, b & 0x80 == 0);
        match code {
            0x2a | 0x36 if !extended => self.shift = down,
            0x1d => self.ctrl = down,
            0x3a if down => self.caps = !self.caps,
            _ => {}
        }
        if !down {
            return None;
        }
        if extended {
            return Some(match code {
                0x48 => Key::Up,
                0x50 => Key::Down,
                0x4b | 0x4d | 0x47 | 0x4f => self.travel(code),
                0x53 => Key::Edit(Edit::Erase(if self.ctrl { To::WordRight } else { To::Right })),
                0x49 => Key::PageUp,
                0x51 => Key::PageDown,
                0x1c => Key::Enter,
                0x35 => Key::Char('/'),
                _ => return None,
            });
        }
        Some(match code {
            0x01 => Key::Esc,
            0x0e if self.ctrl => Key::Edit(Edit::Erase(To::WordLeft)),
            0x0e => Key::Backspace,
            0x0f if self.shift => Key::BackTab,
            0x0f => Key::Tab,
            0x1c if self.shift => Key::Edit(Edit::Insert('\n')),
            0x1c => Key::Enter,
            0x3b..=0x44 => Key::F(code - 0x3a),
            0x1e if self.ctrl => Key::Edit(Edit::All),
            0x2e if self.ctrl => Key::Edit(Edit::Copy),
            0x2d if self.ctrl => Key::Edit(Edit::Cut),
            0x2f if self.ctrl => Key::Edit(Edit::Paste),
            0x25 if self.ctrl => Key::Agent,
            _ if self.ctrl => return None,
            _ => {
                let plain = *PLAIN.get(code as usize)?;
                if plain == 0 {
                    return None;
                }
                let upper = self.shift != (self.caps && plain.is_ascii_lowercase());
                Key::Char(if upper { SHIFTED[code as usize] } else { plain } as char)
            }
        })
    }
}

const PLAIN: &[u8; 58] = b"\0\x001234567890-=\0\0qwertyuiop[]\0\0asdfghjkl;'`\0\\zxcvbnm,./\0*\0 ";
const SHIFTED: &[u8; 58] = b"\0\0!@#$%^&*()_+\0\0QWERTYUIOP{}\0\0ASDFGHJKL:\"~\0|ZXCVBNM<>?\0*\0 ";
