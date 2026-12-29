fn main() {
    let v = std::hint::black_box([1u8, 2, 3, 4, 5]);
    let s = &v[..];
    for a in 0..8usize {
        println!("{a} {:?} {:?} {:?} {:?}", s.get(a..), s.get(..a), s.get(..=a), s.get(a));
        for b in 0..8usize { print!("{:?} {:?};", s.get(a..b), s.get(a..=b)); }
        println!();
    }
    println!("{:?} {:?}", s.get(3..usize::MAX), s.get(0..=usize::MAX));
    let t = "aéb";
    for a in 0..6usize { println!("{:?} {:?} {:?}", t.get(a..), t.get(..a), t.get(1..a)); }
    println!("{:?} {:?} {:?}", s.split_first(), s.split_last(), s.split_at_checked(9));
    println!("{:?} {:?} {:?}", s.first_chunk::<2>(), s.last_chunk::<6>(), s.chunks(2).collect::<Vec<_>>());
    println!("{:?} {:?} {:?}", s.windows(2).map(|w| w[0] * w[1]).collect::<Vec<_>>(), s.rchunks(2).collect::<Vec<_>>(), s.chunks_exact(2).remainder());
    println!("{:?} {:?}", s.iter().rev().step_by(2).collect::<Vec<_>>(), s.split(|x| *x == 3).collect::<Vec<_>>());
}
