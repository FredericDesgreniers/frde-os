// Sorting in every shape: sorted, turned around, many the same, random, with a bad order, and stable.
fn rnd(s: &mut u64) -> u64 { *s ^= *s << 13; *s ^= *s >> 7; *s ^= *s << 17; *s }
fn sum(v: &[(u32, u32)]) -> u64 { v.iter().fold(7, |h, x| (h ^ x.0 as u64 ^ (x.1 as u64) << 32).wrapping_mul(0x100000001b3)) }
fn main() {
    let mut s = 42u64;
    for n in [0usize, 1, 2, 3, 4, 5, 7, 8, 15, 20, 21, 22, 31, 32, 33, 34, 63, 64, 65, 100, 127, 128, 129, 500, 1000, 5000, 20000] {
        for kind in 0..8 {
            let v: Vec<(u32, u32)> = (0..n as u32).map(|i| {
                let k = match kind { 0 => i, 1 => n as u32 - i, 2 => rnd(&mut s) as u32, 3 => rnd(&mut s) as u32 % 4, 4 => 5, 5 => i % 37, 6 => if i % 50 == 0 { rnd(&mut s) as u32 % n as u32 } else { i }, _ => i / 3 };
                (k, i)
            }).collect();
            let mut a = v.clone(); a.sort_by_key(|x| x.0);
            assert!(a.windows(2).all(|w| w[0].0 < w[1].0 || w[0].0 == w[1].0 && w[0].1 < w[1].1), "{n} {kind}");
            let mut b = v.clone(); b.sort_by(|x, y| y.cmp(x));
            let mut c: Vec<String> = v.iter().map(|x| format!("{}-{}", x.0 % 100, x.1)).collect(); c.sort();
            assert!(c.windows(2).all(|w| w[0] <= w[1]));
            let mut d: Vec<f64> = v.iter().map(|x| x.0 as f64 / 3.0).collect(); d.sort_by(|a, b| b.total_cmp(a)); d.sort_by(|a, b| a.partial_cmp(b).unwrap());
            println!("{n} {kind} {} {} {:?} {:?}", sum(&a), sum(&b), c.get(n / 2), d.get(n / 3));
        }
    }
    let mut e: Vec<[u64; 9]> = (0..300).map(|i| [rnd(&mut s) % 10, i, 0, 0, 0, 0, 0, 0, i]).collect();
    e.sort_by_key(|x| x[0]); println!("{:?}", e.iter().map(|x| x[8]).collect::<Vec<_>>());
    let mut z = vec![(); 100]; z.sort(); println!("{}", z.len());
}
