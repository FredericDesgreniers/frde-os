// A struct that ends in something of any size, also one without parameters, keeps that size next to its address.
#[repr(transparent)] struct Bytes([u8]);
fn bytes(b: &[u8]) -> &Bytes { unsafe { &*(b as *const [u8] as *const Bytes) } }
impl Bytes {
    fn before(&self, n: usize) -> &Bytes { bytes(&self.0[..n]) }
    fn at(&self, n: usize) -> u8 { self.0[n - 1] }
}
struct Two { a: u16, b: Bytes }
struct Gen<T: ?Sized> { a: u8, b: T }
trait Says { fn says(&self) -> usize; }
impl Says for [u8; 3] { fn says(&self) -> usize { self[1] as usize } }
struct Any { n: u8, s: dyn Says }
fn main() {
    let x = bytes(b"abc");
    println!("{} {} {} {}", x.0.len(), std::mem::size_of_val(x), x.before(2).0.len(), x.at(3));
    let y = &x.0;
    println!("{} {:?} {}", y.len(), &x.0[1..], std::mem::size_of::<&Bytes>());
    let g: &Gen<[u8]> = &Gen { a: 1, b: [1u8, 2, 3] };
    println!("{} {}", g.a, g.b.len());
    let g: &Gen<dyn Says> = &Gen { a: 1, b: [1u8, 2, 3] };
    println!("{} {} {}", g.a, g.b.says(), std::mem::size_of::<&Two>() + std::mem::size_of::<&Any>());
    let b: Box<Bytes> = unsafe { std::mem::transmute(vec![7u8; 9].into_boxed_slice()) };
    println!("{} {}", b.0.len(), b.at(9));
}
