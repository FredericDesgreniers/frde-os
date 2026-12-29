struct A(u32);
impl Iterator for A { type Item = u32; fn next(&mut self) -> Option<u32> { if self.0 == 0 { None } else { self.0 -= 1; Some(self.0) } } }
trait Back: Iterator { fn go<G: FnMut(Self::Item) -> u32>(self, g: G) -> u32; }
impl Back for A { fn go<G: FnMut(Self::Item) -> u32>(mut self, mut g: G) -> u32 { let mut n = 0; while let Some(v) = self.next() { n += g(v); } n } }
struct W<I>(I);
impl<I: Iterator> Iterator for W<I> { type Item = I::Item; fn next(&mut self) -> Option<I::Item> { self.0.next() } }
impl<I: Back> Back for W<I> { fn go<G: FnMut(Self::Item) -> u32>(self, mut g: G) -> u32 { self.0.go(|x| g(x)) } }
fn main() { println!("{} {}", A(5).go(|x| x * 2), W(A(5)).go(|x| x * 2)); }
