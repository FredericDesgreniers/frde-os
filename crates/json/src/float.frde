//! The shortest text that reads back as exactly the same `f64`, and of those the
//! closest. This is Schubfach, by Raffaele Giulietti: "The Schubfach way to
//! render doubles". Rust's own way finds the same digits, but takes far longer.
use alloc::string::String;
use core::fmt::NumBuffer;

/// The powers of ten that any `f64` needs.
const FROM: i32 = -293;
const TO: i32 = 324;

/// The first 128 bits of each, rounded up.
static POWERS: [u128; (TO - FROM + 1) as usize] = powers();

/// Enough words for 10^324, and for 1 / 10^293 with 128 bits to spare.
const WORDS: usize = 19;

const fn powers() -> [u128; (TO - FROM + 1) as usize] {
    /// The first 128 bits of a large number, which starts with its lowest word.
    const fn first(n: &[u64; WORDS]) -> (u128, bool) {
        let mut top = WORDS - 1;
        while n[top] == 0 {
            top -= 1;
        }
        let shift = n[top].leading_zeros();
        let mut bits = 0u128;
        let mut i = 0;
        while i < 2 {
            bits = bits << 64 | if top >= i { n[top - i] as u128 } else { 0 };
            i += 1;
        }
        let third = if top >= 2 { n[top - 2] } else { 0 };
        if shift > 0 {
            bits = bits << shift | (third >> (64 - shift)) as u128;
        }
        let mut more = third << shift != 0;
        while i < top {
            i += 1;
            more |= n[top - i] != 0;
        }
        (bits, more)
    }
    let mut out = [0; (TO - FROM + 1) as usize];
    let mut n = [0u64; WORDS];
    n[0] = 1;
    let mut k = 0;
    while k <= TO {
        let (bits, more) = first(&n);
        out[(k - FROM) as usize] = bits + more as u128;
        let mut carry = 0u128;
        let mut i = 0;
        while i < WORDS {
            carry += n[i] as u128 * 10;
            n[i] = carry as u64;
            carry >>= 64;
            i += 1;
        }
        k += 1;
    }
    // A large power of two, divided by ten again and again. None of it comes out even.
    let mut n = [0u64; WORDS];
    n[WORDS - 1] = 1 << 63;
    let mut k = -1;
    while k >= FROM {
        let mut rest = 0u128;
        let mut i = WORDS;
        while i > 0 {
            i -= 1;
            rest = rest << 64 | n[i] as u128;
            n[i] = (rest / 10) as u64;
            rest %= 10;
        }
        out[(k - FROM) as usize] = first(&n).0 + 1;
        k -= 1;
    }
    out
}

/// The digits of a positive number, and the power of ten that they are times. This is
/// `shortest` for the usual numbers, with one multiplication instead of three, as found
/// by Xiang JunBo and used in Zmij by Victor Zverovich: what is after the point of one
/// digit less says at once whether that one is enough, and if not, which digit is last.
fn usual(n: f64) -> (u64, i32) {
    let bits = n.to_bits();
    let (part, e) = (bits & ((1 << 52) - 1), (bits >> 52 & 0x7ff) as i32);
    if part == 0 || e == 0 {
        return shortest(n);
    }
    let (c, q) = (part | 1 << 52, e - 1075);
    let k = (q * 315_653) >> 20;
    // Six bits more, so that this is never less than nothing.
    let h = q + (((-k - 1) * 1_741_647) >> 19) + 7;
    let g = POWERS[(-k - 1 - FROM) as usize];
    let c1 = u128::from(c << h);
    let all = (g >> 64) * c1 + (((g & u128::from(u64::MAX)) * c1) >> 64);
    let (whole, rest) = ((all >> 70) as u64, (all >> 6) as u64);
    // How far from `n` it can be and still read back as `n`.
    let half = ((g >> 64) as u64 >> (7 - h)) + (1 - (c & 1));
    let (up, down) = (rest.checked_add(half).is_none(), half > rest);
    let last = if rest == 1 << 62 { 2 } else { ((u128::from(rest) * 10 + (1 << 63) + 6) >> 64) as u64 };
    ((whole + u64::from(up)) * 10 + last * u64::from(!(up | down)), k)
}

/// The same for every number.
fn shortest(n: f64) -> (u64, i32) {
    let bits = n.to_bits();
    let (part, e) = (bits & ((1 << 52) - 1), (bits >> 52 & 0x7ff) as i32);
    let (c, q) = if e == 0 { (part, -1074) } else { (part | 1 << 52, e - 1075) };
    // Just above a power of two, the number below is closer than the one above.
    let uneven = part == 0 && e > 1;
    let k = (q * 1_262_611 - if uneven { 524_031 } else { 0 }) >> 22;
    let h = q + ((-k * 1_741_647) >> 19) + 1;
    let g = POWERS[(-k - FROM) as usize];
    let scale = |c: u64| {
        let c = u128::from(c << h);
        let low = ((g & u128::from(u64::MAX)) * c) >> 64;
        let all = (g >> 64) * c + low;
        // Whatever is lost shows in the last bit, so that comparisons stay right.
        (all >> 64) as u64 | u64::from(all as u64 > 1)
    };
    let odd = c & 1;
    let v = scale(4 * c);
    // Everything between these reads back as `n`.
    let low = scale(4 * c - if uneven { 1 } else { 2 }) + odd;
    let high = scale(4 * c + 2) - odd;
    let s = v / 4;
    if s >= 10 {
        let short = s / 10;
        let (below, above) = (low <= 40 * short, 40 * short + 40 <= high);
        if below != above {
            return (short + u64::from(above), k + 1);
        }
    }
    let (below, above) = (low <= 4 * s, 4 * s + 4 <= high);
    let up = if below != above { above } else { v > 4 * s + 2 || v == 4 * s + 2 && s & 1 == 1 };
    (s + u64::from(up), k)
}

/// The same for a number with at most three decimals, as most have. Two numbers of
/// up to 15 digits are never the same `f64`, so if this one is `n`, no other is.
fn few(n: f64) -> Option<(u64, i32)> {
    let all = n * 1e3;
    let d = (all + 0.5) as i64; // Not `u64`, which takes a computer much longer.
    // Dividing takes long too, so only do it when it's close.
    ((d as f64 - all).abs() < all * 1e-15 && d < 1_000_000_000_000_000 && d as f64 / 1e3 == n).then_some((d as u64, -3))
}

pub(crate) fn write(n: f64, out: &mut String) {
    const ZEROS: &str = "0000000000000000";
    if n.is_sign_negative() {
        out.push('-');
    }
    let n = n.abs();
    let whole = n as i64;
    if whole < 1 << 53 && whole as f64 == n {
        out.push_str(whole.format_into(&mut NumBuffer::new()));
        return out.push_str(".0");
    }
    let (digits, e) = few(n).unwrap_or_else(|| usual(n));
    let mut room = NumBuffer::new();
    let digits = digits.format_into(&mut room);
    // Where the point goes, from the first digit.
    let point = digits.len() as i32 + e;
    let digits = digits.trim_end_matches('0');
    match point {
        1..=16 if digits.len() <= point as usize => {
            out.push_str(digits);
            out.push_str(&ZEROS[..point as usize - digits.len()]);
            out.push_str(".0");
        }
        1..=16 => {
            let (before, after) = digits.split_at(point as usize);
            out.push_str(before);
            out.push('.');
            out.push_str(after);
        }
        -4..=0 => {
            out.push_str(["0.", "0.0", "0.00", "0.000", "0.0000"][-point as usize]);
            out.push_str(digits);
        }
        _ => {
            let (first, more) = digits.split_at(1);
            out.push_str(first);
            if !more.is_empty() {
                out.push('.');
                out.push_str(more);
            }
            out.push_str(if point < 1 { "e-" } else { "e+" });
            out.push_str((point - 1).unsigned_abs().format_into(&mut NumBuffer::new()));
        }
    }
}
