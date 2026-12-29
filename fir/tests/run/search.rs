// Looking for things in texts and lists, where most of it goes eight bytes at a time.
fn main() {
    let text = "naïve façade — “quotes” 𝄞 and a long tail of plain words, to go past eight bytes at a time 𝄞.";
    for n in 0..=text.len() {
        let Some(s) = text.get(n..) else { continue };
        let slow = { let mut k = 0; for _ in s.chars() { k += 1; } k };
        assert_eq!(s.chars().count(), slow);
        for c in ['a', ' ', '.', 'ï', '𝄞', '“', 'z', '\0'] {
            let mut slow = None; let mut last = None;
            for (i, d) in s.char_indices() { if d == c { if slow.is_none() { slow = Some(i); } last = Some(i); } }
            assert_eq!(s.find(c), slow); assert_eq!(s.rfind(c), last);
            assert_eq!(s.find(&c.to_string()), slow); assert_eq!(s.rfind(&c.to_string()), last);
        }
        assert_eq!(s.is_ascii(), s.bytes().all(|b| b < 128));
    }
    println!("{:?}", text.find("plain w")); println!("{:?}", text.find("plain x")); println!("{:?}", "aaaaaaaaaaaab".find("aab"));
    println!("{:?}", text.match_indices("a").map(|x| x.0).collect::<Vec<_>>());
    println!("{:?}", "a,b,,c,".split(',').collect::<Vec<_>>());
    for n in 0..40 { let s = "ab\u{80}".repeat(n); assert_eq!(s.len(), 4 * n); assert_eq!(s.chars().count(), 3 * n); assert!(s.chars().step_by(3).all(|c| c == 'a')); }
    println!("{}", "xy".repeat(9)); println!("{:?} {:?}", "".repeat(1000), "x".repeat(0)); println!("{:?}", [1u16, 2].repeat(3));
    // One right behind the other.
    let mut v: Vec<u32> = (0..5000).collect();
    for k in 1..40 { v.copy_within(k.., 0); v.copy_within(..5000 - k, k); }
    println!("{}", v.iter().enumerate().fold(0u64, |h, (i, x)| h.wrapping_mul(31).wrapping_add(*x as u64 ^ i as u64)));
    let mut b: Vec<u8> = (0..3000u32).map(|i| (i * 7) as u8).collect();
    for k in 1..70 { b.copy_within(k.., 0); b.copy_within(..3000 - k, k); b.remove(k); b.insert(0, k as u8); }
    println!("{}", b.iter().fold(0u64, |h, x| h.wrapping_mul(31).wrapping_add(*x as u64)));
    let mut big = vec![0u64; 100_000]; for r in 0..20 { let mut n = big.clone(); n[r * 100] += 1; n.push(1); big = n; } println!("{} {}", big.len(), big.iter().sum::<u64>());
    println!("{}", vec![0u8; 1 << 20].iter().all(|b| *b == 0));
}
