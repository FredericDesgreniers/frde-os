// One condition can be for several attributes, and each of them counts.
#[cfg_attr(not(test), derive(Debug, Clone), derive(PartialEq),)]
struct A { n: (u32, Option<u8>) }
#[cfg_attr(test, derive(Debug), nonsense(1))]
struct B;
#[cfg_attr(not(test), cfg(test), derive(Debug))]
struct C;
struct D;
#[cfg_attr(not(test), cfg(not(test)), cfg(not(test)))]
impl D { fn is_there(&self) -> bool { true } }
fn main() {
    let a = A { n: (1, Some(2)) };
    println!("{a:?} {}", a.clone() == a);
    let _ = B;
    println!("{}", D.is_there());
}
