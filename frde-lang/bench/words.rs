//! Counts words in a long text: strings, a hash map and a sort.
use std::collections::HashMap;
fn main() {
    let mut seed = 7u32;
    let mut text = String::new();
    for _ in 0..12_000_000 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let mut n = (seed >> 16) % 20_000 + 26;
        while n > 0 { text.push((b'a' + (n % 26) as u8) as char); n /= 26; }
        text.push(' ');
    }
    let mut count: HashMap<&str, u32> = HashMap::new();
    for w in text.split_whitespace() { *count.entry(w).or_insert(0) += 1; }
    let mut all: Vec<(&str, u32)> = count.into_iter().collect();
    all.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    println!("{} words", all.len());
    for (w, n) in &all[..5] { println!("{n} {w}"); }
}
