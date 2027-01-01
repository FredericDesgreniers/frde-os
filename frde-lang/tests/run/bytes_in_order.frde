use std::cmp::Ordering;

fn one_at_a_time<T: Ord>(a: &[T], b: &[T]) -> Ordering {
    for (x, y) in a.iter().zip(b) {
        if x != y {
            return x.cmp(y);
        }
    }
    a.len().cmp(&b.len())
}

fn main() {
    let mut n = 1u32;
    let mut count = [0; 3];
    for len in 0..150 {
        for other in [len, len + 1, len / 2, 150] {
            for change in 0..40 {
                n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let a: Vec<u8> = (0..len).map(|i| (i * 37 + 200) as u8).collect();
                let mut b: Vec<u8> = (0..other).map(|i| (i * 37 + 200) as u8).collect();
                if change > 0 && !b.is_empty() {
                    let at = (n >> 8) as usize % b.len();
                    b[at] = b[at].wrapping_add((n >> 24) as u8);
                }
                let r = a.cmp(&b);
                assert_eq!(r, one_at_a_time(&a, &b));
                assert_eq!(a[..].partial_cmp(&b[..]), Some(r));
                assert_eq!((a < b, a <= b, a > b), (r.is_lt(), r.is_le(), r.is_gt()));
                let signed = |v: &[u8]| v.iter().map(|x| *x as i8).collect::<Vec<_>>();
                assert_eq!(signed(&a).cmp(&signed(&b)), one_at_a_time(&signed(&a), &signed(&b)));
                count[(r as i8 + 1) as usize] += 1;
            }
        }
    }
    println!("{count:?}");
}
