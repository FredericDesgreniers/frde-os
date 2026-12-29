// A number that is known inside of a function can be a length, also as what a call is given.
struct Reader<T> { from: T }
macro_rules! two { ($a:ident, $b:ident, $t:tt) => {
    impl<T: Iterator<Item = u8>> Reader<T> {
        fn $a(&mut self) -> $t { const SIZE: usize = core::mem::size_of::<$t>(); let b = self.some::<SIZE>(); $t::from_be_bytes(b) }
        fn $b(&mut self) -> $t { const SIZE: usize = core::mem::size_of::<$t>(); let mut b = [0; SIZE]; for x in &mut b { *x = self.from.next().unwrap_or(1); } $t::from_le_bytes(b) }
    }
} }
impl<T: Iterator<Item = u8>> Reader<T> {
    fn some<const N: usize>(&mut self) -> [u8; N] { let mut b = [0; N]; for x in &mut b { *x = self.from.next().unwrap_or(1); } b }
}
two!(a16, b16, u16);
two!(a32, b32, u32);
fn sum(all: [&[i16]; 3]) -> i32 { all.iter().flat_map(|a| a.iter()).map(|n| *n as i32).sum() }
fn lent(all: &[&[i16]; 3]) -> usize { all.iter().map(|a| a.len()).sum() }
fn main() {
    let mut r = Reader { from: 1..200u8 };
    println!("{} {} {} {}", r.a16(), r.b16(), r.a32(), r.b32());
    let few = [5i16; 4];
    let mut refs: [&[i16]; 3] = [&[]; 3];
    println!("{}", sum(refs));
    refs[1] = &few;
    println!("{} {}", sum(refs), lent(&[&few; 3]));
    let mut v: Vec<u8> = vec![];
    println!("{} {}", v.try_reserve_exact(5).is_ok(), v.capacity() >= 5);
    println!("{}", v.try_reserve_exact(usize::MAX).is_err());
    let mut a = [1, 2, 3, 4, 5, 6, 7];
    println!("{:?} {:?}", a.rchunks_exact(3).collect::<Vec<_>>(), a.rchunks_exact(3).next());
    for (i, c) in a.rchunks_exact_mut(2).enumerate() { c[0] = i as i32; }
    println!("{a:?}");
    println!("{}", std::ptr::from_ref(&a) as usize == &a as *const _ as usize);
}
