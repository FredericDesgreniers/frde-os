trait Is { fn is(&self) -> u32; }
fn one<T: Is>(t: T) -> u32 { 2 * const { impl Is for u32 { fn is(&self) -> u32 { *self + 1 } } 5 } + t.is() }
fn main() {
    println!("{}", 2 * const { const fn g() -> u32 { 4 } g() });
    let x = 2 * const { const fn g() -> u32 { 4 } g() };
    let y: u32 = const { struct S(u32); impl S { const fn g(&self) -> u32 { self.0 } } S(x_()).g() } * 3;
    println!("{x} {y} {}", one(6u32));
    let all = [const { const N: usize = 3; N * 2 }; 2];
    println!("{all:?}");
    let more = [0u8; const { 1 + 2 }];
    println!("{more:?}");
    if const { const YES: bool = true; YES } { println!("yes") }
}
const fn x_() -> u32 { 7 }
