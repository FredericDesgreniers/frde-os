use std::hint::black_box as h;
fn main() {
    let parts = ["", "a", "Zz", "é", "ß", "ﬁ", "ΑΣ", "Σ", "日本", "😀", " \t", "\u{3000}", "\u{85}", "0123456789", "@[`{"];
    let mut all: Vec<String> = parts.iter().map(|s| s.to_string()).collect();
    for n in [5, 7, 8, 9, 15, 16, 17, 31, 32, 33, 63, 64, 65, 100, 1921, 2000] {
        for p in ["aZ", "é", "x\u{3000}"] {
            all.push(p.repeat(n));
            all.push(format!("{}{p}{}", "Q".repeat(n), "q".repeat(n + 1)));
            all.push(format!("{}{p}{}", " ".repeat(n), "\n".repeat(n)));
        }
    }
    let sum = |s: &str| s.bytes().fold(5381u64, |h, b| h.wrapping_mul(33) ^ b as u64);
    for s in &all {
        let s = h(s.as_str());
        println!("{} {} {} {:x} {:x} {:x} {:x}", s.len(), s.chars().count(), s.is_ascii(), sum(&s.to_uppercase()), sum(&s.to_lowercase()), sum(&s.to_ascii_uppercase()), sum(&s.to_ascii_lowercase()));
        println!("{:x} {:x} {:x} {:?}", sum(s.trim()), sum(s.trim_start()), sum(s.trim_end()), std::str::from_utf8(&s.as_bytes()[..s.len() / 2]).map(str::len));
        for p in ['q', 'é', 'Z', '\n', '😀'] { print!("{:?} {:?} {:?} ", s.find(p), s.rfind(p), s.find(|c| c == p)); }
        println!();
        for i in 0..s.len().min(40) + 2 { print!("{}{}{} ", s.is_char_boundary(i) as u8, s.get(..i).map_or(9999, str::len), s.get(i..).map_or(9999, str::len)); }
        println!();
        for i in [0, 1, 7, 8, 15, 16, 31, 32, 33, 47, 63] {
            let mut t = s.as_bytes().to_vec();
            if i < t.len() { t[i] ^= 1; }
            print!("{:?}{:?} ", t.as_slice().cmp(s.as_bytes()), t == s.as_bytes());
        }
        println!();
    }
}
