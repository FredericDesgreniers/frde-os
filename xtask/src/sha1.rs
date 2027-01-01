//! SHA-1, which WebSocket's handshake asks for, and which names what we keep after its content. It proves nothing about who made it.

pub type Sum = [u8; 20];

#[derive(Clone)]
pub struct Sha1 {
    state: [u32; 5],
    bytes: u64,
    rest: [u8; 64],
}

impl Sha1 {
    pub fn new() -> Sha1 {
        Sha1 { state: [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0], bytes: 0, rest: [0; 64] }
    }

    pub fn digest(of: impl AsRef<[u8]>) -> Sum {
        let mut sum = Sha1::new();
        sum.update(of);
        sum.finalize()
    }

    pub fn update(&mut self, more: impl AsRef<[u8]>) {
        let mut more = more.as_ref();
        let waits = (self.bytes % 64) as usize;
        self.bytes += more.len() as u64;
        if waits > 0 {
            let (now, later) = more.split_at(more.len().min(64 - waits));
            self.rest[waits..][..now.len()].copy_from_slice(now);
            if waits + now.len() < 64 {
                return;
            }
            let whole = self.rest;
            self.block(&whole);
            more = later;
        }
        let (blocks, left) = more.as_chunks();
        blocks.iter().for_each(|b| self.block(b));
        self.rest[..left.len()].copy_from_slice(left);
    }

    pub fn finalize(mut self) -> Sum {
        let bits = self.bytes * 8;
        let zeros_until_the_length = (119 - self.bytes % 64) % 64;
        self.update(0x80u8.to_be_bytes());
        self.update(&[0; 64][..zeros_until_the_length as usize]);
        self.update(bits.to_be_bytes());
        let mut sum = [0; 20];
        sum.as_chunks_mut().0.iter_mut().zip(self.state).for_each(|(to, word)| *to = word.to_be_bytes());
        sum
    }

    fn block(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 80];
        for (word, b) in w.iter_mut().zip(block.as_chunks().0) {
            *word = u32::from_be_bytes(*b);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let mut next = self.state;
        rounds(&mut next, &w[..20], 0x5a827999, |b, c, d| d ^ (b & (c ^ d)));
        rounds(&mut next, &w[20..40], 0x6ed9eba1, |b, c, d| b ^ c ^ d);
        rounds(&mut next, &w[40..60], 0x8f1bbcdc, |b, c, d| (b & c) | (d & (b | c)));
        rounds(&mut next, &w[60..], 0xca62c1d6, |b, c, d| b ^ c ^ d);
        for (s, n) in self.state.iter_mut().zip(next) {
            *s = s.wrapping_add(n);
        }
    }
}

fn rounds(state: &mut [u32; 5], words: &[u32], constant: u32, mix: impl Fn(u32, u32, u32) -> u32) {
    let [mut a, mut b, mut c, mut d, mut e] = *state;
    for word in words {
        let next = a.rotate_left(5).wrapping_add(mix(b, c, d)).wrapping_add(e).wrapping_add(constant).wrapping_add(*word);
        (a, b, c, d, e) = (next, a, b.rotate_left(30), c, d);
    }
    *state = [a, b, c, d, e];
}

#[cfg(test)]
fn hex(sum: Sum) -> String {
    sum.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
#[test]
fn matches_the_examples_of_the_standard() {
    for (of, sum) in [
        ("", "da39a3ee5e6b4b0d3255bfef95601890afd80709"),
        ("abc", "a9993e364706816aba3e25717850c26c9cd0d89d"),
        ("abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq", "84983e441c3bd26ebaae4aa1f95129e5e54670f1"),
        (&"a".repeat(1_000_000), "34aa973cd4c4daa4f61eeb2bdbad27316534016f"),
    ] {
        assert_eq!(hex(Sha1::digest(of)), sum);
    }
}

#[cfg(test)]
#[test]
fn parts_of_any_length_make_the_same_sum() {
    let all: Vec<u8> = (0..300u32).map(|n| (n * 7) as u8).collect();
    for len in 0..all.len() {
        for first in [0, 1, 55, 63, 64, 65, len / 2] {
            let (a, b) = all[..len].split_at(first.min(len));
            let mut sum = Sha1::new();
            sum.update(a);
            sum.update(b);
            assert_eq!(sum.finalize(), Sha1::digest(&all[..len]), "{first} of {len}");
        }
    }
}
