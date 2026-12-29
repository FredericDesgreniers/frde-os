//! Contracts that are kept, and proofs that have to be found.
use std::cell::Cell;
struct Ring<T, const N: usize> { buf: [T; N], head: usize, len: usize }
impl<T: Copy, const N: usize> Ring<T, N> {
    prove fn new(x: T) -> Ring<T, N> requires N > 0 ensures |r| r.len == 0 && r.head < N { Ring { buf: [x; N], head: 0, len: 0 } }
    prove fn push(&mut self, x: T)
        requires self.len < N, self.head < N, N < 1 << 32
        ensures self.len == old(self.len) + 1, self.head < N
    {
        let i = (self.head + self.len) % N;
        self.buf[i] = x;
        self.len += 1;
    }
    prove fn pop(&mut self) -> T
        requires self.len > 0 && self.head < N, N < 1 << 32
        ensures self.len == old(self.len) - 1 && self.head < N
    {
        let x = self.buf[self.head];
        self.head = (self.head + 1) % N;
        self.len -= 1;
        x
    }
}
/// Where `x` is, or would be.
prove fn search(a: &[u32], x: u32) -> usize
    ensures |r| r <= a.len()
{
    let (mut lo, mut hi) = (0, a.len());
    while lo < hi invariant lo <= hi, hi <= a.len() {
        let mid = lo + (hi - lo) / 2;
        if a[mid] < x { lo = mid + 1 } else { hi = mid }
    }
    lo
}
prove fn sort(a: &mut [u32]) {
    for i in 1..a.len() {
        let mut j = i;
        while j > 0 invariant j <= i {
            if a[j - 1] <= a[j] { break }
            let x = a[j];
            a[j] = a[j - 1];
            a[j - 1] = x;
            j -= 1;
        }
    }
}
fn fact(n: u64) -> u64 requires n <= 20 ensures |r| r >= 1 { if n == 0 { 1 } else { n * fact(n - 1) } }
prove fn pick<T: Copy, const N: usize>(a: &[T; N], i: usize) -> T requires i < N { a[i] }
prove fn midpoint(a: u32, b: u32) -> u32 requires a <= b ensures |r| a <= r && r <= b { a + (b - a) / 2 }
prove fn clamp(x: i64, low: i64, high: i64) -> i64 requires low <= high ensures |r| r >= low, r <= high {
    if x < low { return low }
    if x > high { return high }
    x
}
prove fn divide(a: u32, b: u32) -> u32 requires b != 0 { a / b }
prove fn split(n: u8) -> (u8, u8) ensures |(a, b)| a < 16 && b < 16 { (n >> 4, n & 15) }
prove fn half(a: &[u8]) -> (&[u8], &[u8]) { a.split_at(a.len() / 2) }
prove fn total(a: &[u8]) -> u64 requires a.len() <= 1000 {
    let mut n = 0u64;
    for i in 0..a.len() invariant n <= i as u64 * 255 { n += a[i] as u64; }
    n
}
struct Even(u32);
impl Even {
    fn twice(&self, by: impl Fn(u32) -> u32) -> u32 { by(self.0) }
}
/// What a promise says is looked at even if nobody can show it.
fn odd_one(c: &Cell<u32>) -> u32 ensures |r| r % 2 == 1 { c.set(c.get() + 2); c.get() }

fn main() {
    let mut r = Ring::<u16, 8>::new(0);
    for i in 0..8 { r.push(i * 3); }
    let mut n = 0;
    while r.len > 0 { n += r.pop(); }
    println!("{n}");
    let mut a = [9, 1, 7, 7, 3, 0, 4];
    sort(&mut a);
    println!("{a:?} {} {}", search(&a, 7), search(&a, 100));
    println!("{} {}", fact(20), pick(&[1, 2, 3], 2));
    println!("{} {}", midpoint(3, u32::MAX), clamp(-5, -3, 9));
    println!("{} {:?} {:?} {}", divide(7, 2), split(0xab), half(b"hello"), total(b"hello"));
    println!("{} {}", Even(4).twice(|x| x + 1), odd_one(&Cell::new(5)));
    let f: fn(u32, u32) -> u32 = midpoint;
    println!("{}", f(2, 8));
}
