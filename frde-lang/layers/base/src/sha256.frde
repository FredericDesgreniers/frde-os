// WHY: SHA-256, as FIPS 180-4 has it. Its numbers are the first bits of the roots of the first primes, so they can be worked out.
const fn prime(nth: usize) -> u128 {
    let (mut n, mut found) = (1u128, 0);
    while found <= nth {
        n += 1;
        let mut d = 2;
        while d * d <= n && n % d != 0 {
            d += 1;
        }
        if d * d > n {
            found += 1;
        }
    }
    n
}
const fn bits_of_the_root(n: u128, cubic: bool) -> u32 {
    let (mut low, mut high) = (0u128, 1u128 << 37);
    while high - low > 1 {
        let m = (low + high) / 2;
        let is_over = if cubic { m * m * m > n << 96 } else { m * m > n << 64 };
        if is_over { high = m } else { low = m }
    }
    low as u32
}
const START: [u32; 8] = {
    let mut all = [0; 8];
    let mut i = 0;
    while i < 8 {
        all[i] = bits_of_the_root(prime(i), false);
        i += 1;
    }
    all
};
const ROUNDS: [u32; 64] = {
    let mut all = [0; 64];
    let mut i = 0;
    while i < 64 {
        all[i] = bits_of_the_root(prime(i), true);
        i += 1;
    }
    all
};
pub fn sha256(of: &[u8]) -> [u8; 32] {
    let mut now = START;
    let mut last = of.chunks_exact(64).remainder().to_vec();
    last.push(0x80);
    last.resize((last.len() + 8).next_multiple_of(64) - 8, 0);
    last.extend((of.len() as u64 * 8).to_be_bytes());
    for block in of.chunks_exact(64).chain(last.chunks_exact(64)) {
        let mut w = [0u32; 64];
        for (w, b) in w.iter_mut().zip(block.chunks_exact(4)) {
            *w = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..64 {
            let (a, b) = (w[i - 15], w[i - 2]);
            let a = a.rotate_right(7) ^ a.rotate_right(18) ^ a >> 3;
            let b = b.rotate_right(17) ^ b.rotate_right(19) ^ b >> 10;
            w[i] = w[i - 16].wrapping_add(a).wrapping_add(w[i - 7]).wrapping_add(b);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = now;
        for i in 0..64 {
            let x = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let x = h.wrapping_add(x).wrapping_add(e & f ^ !e & g).wrapping_add(ROUNDS[i]).wrapping_add(w[i]);
            let y = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let y = y.wrapping_add(a & b ^ a & c ^ b & c);
            (h, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(x), c, b, a, x.wrapping_add(y));
        }
        for (n, x) in now.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *n = n.wrapping_add(x);
        }
    }
    let mut out = [0; 32];
    for (o, n) in out.chunks_exact_mut(4).zip(now) {
        o.copy_from_slice(&n.to_be_bytes());
    }
    out
}
