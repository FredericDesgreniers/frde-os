//! What a person would see on their screen, as a picture.
use fos_harness::State;
use fos_shell::{Shell, Status};
use fos_ui::{Canvas, Fonts};

pub struct Photo {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
}

/// The view that is open, on a screen of this width that is high enough to show all of it.
pub fn photo(state: &State, width: i32, fonts: &mut Fonts) -> Result<Photo, String> {
    state.open_on(0).ok_or("no view is open")?;
    let mut shell = Shell::new(state);
    let mut height = if width < 600 { 800 } else { 720 };
    let mut pixels = vec![];
    // The first pass opens the page and says how high it is, and then it comes in.
    for _ in 0..6 {
        pixels = vec![0; (width * height) as usize];
        let mut c = Canvas::new(&mut pixels, width, height, width as usize);
        shell.forget();
        shell.draw(state, state.now, Status { durable: true, saying: None, asks: false }, &mut c, fonts);
        while shell.glide(100) {}
        height = shell.full_height().clamp(height, 4000);
    }
    Ok(Photo { width, height, pixels })
}

/// This screen as it is, at a fixed size and with `scale` pixels to a unit, once everything on it
/// has stopped moving.
pub fn snap(shell: &mut Shell, state: &State, (width, height, scale): (i32, i32, i32), saying: Option<&str>, fonts: &mut Fonts) -> Photo {
    let (wide, high) = (width * scale, height * scale);
    let mut pixels = vec![0; (wide * high) as usize];
    for _ in 0..6 {
        let mut c = Canvas::sharp(&mut pixels, width, height, wide as usize, scale);
        shell.forget();
        shell.draw(state, state.now, Status { durable: true, saying, asks: false }, &mut c, fonts);
        // The ring never stops while the agent works.
        (0..40).take_while(|_| shell.glide(40)).count();
    }
    Photo { width: wide, height: high, pixels }
}

impl Photo {
    /// As a PNG file.
    pub fn png(&self) -> Vec<u8> {
        let mut raw = vec![];
        for row in self.pixels.chunks(self.width as usize) {
            raw.push(0);
            row.iter().for_each(|p| raw.extend(&p.to_be_bytes()[1..]));
        }
        png(self.width, self.height, (8, 2, false), &raw)
    }
}

/// Very many zeros in very few bytes, as a PNG has them: each 13 bits repeat the byte before 258 times.
pub fn zeros(many: usize) -> Vec<u8> {
    let (mut out, mut n) = (vec![0x78, 1], 0);
    let mut bit = |b: bool| {
        if n % 8 == 0 {
            out.push(0);
        }
        *out.last_mut().unwrap() |= (b as u8) << (n % 8);
        n += 1;
    };
    "110".chars().chain("00110000".chars()).for_each(|c| bit(c == '1'));
    (0..many / 258).for_each(|_| "1100010100000".chars().for_each(|c| bit(c == '1')));
    out
}

/// A PNG file with these rows, which aren't made smaller: how many bits for each colour, which sort of
/// colour, and whether it comes in seven passes.
pub fn png(width: i32, height: i32, (bits, color, woven): (u8, u8, bool), raw: &[u8]) -> Vec<u8> {
    let mut data = vec![0x78, 1];
    let mut parts = raw.chunks(65535).peekable();
    while let Some(p) = parts.next() {
        data.push(parts.peek().is_none() as u8);
        data.extend((p.len() as u16).to_le_bytes());
        data.extend((!(p.len() as u16)).to_le_bytes());
        data.extend(p);
    }
    let (a, b) = raw.iter().fold((1u32, 0u32), |(a, b), v| ((a + *v as u32) % 65521, (b + a + *v as u32) % 65521));
    data.extend((b << 16 | a).to_be_bytes());
    packed(width, height, (bits, color, woven), &data)
}

/// The same with rows that were made smaller already.
pub fn packed(width: i32, height: i32, (bits, color, woven): (u8, u8, bool), data: &[u8]) -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut part = |kind: &[u8], body: &[u8]| {
        let all: Vec<u8> = [kind, body].concat();
        let crc = all.iter().fold(!0u32, |c, v| (0..8).fold(c ^ *v as u32, |c, _| if c & 1 == 1 { c >> 1 ^ 0xedb8_8320 } else { c >> 1 }));
        out.extend((body.len() as u32).to_be_bytes());
        out.extend(all);
        out.extend((!crc).to_be_bytes());
    };
    let size = [width.to_be_bytes(), height.to_be_bytes()].concat();
    part(b"IHDR", &[&size[..], &[bits, color, 0, 0, woven as u8]].concat());
    part(b"IDAT", data);
    part(b"IEND", &[]);
    out
}
