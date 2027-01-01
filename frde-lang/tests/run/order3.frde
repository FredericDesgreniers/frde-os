//! When what is used in the last expression of a function goes away.
struct L(u8); impl Drop for L { fn drop(&mut self) { print!("{} ", self.0) } } impl L { fn n(&self) -> u8 { self.0 } }
fn a() { let _l = L(1); for _ in 0..L(2).n() {} }
fn b() { let _l = L(1); while L(2).n() == 0 {} }
fn c() { let _l = L(1); if L(2).n() == 0 {} }
fn d() { let _l = L(1); if let 0 = L(2).n() {} }
fn e() { let _l = L(1); match L(2).n() { _ => () } }
fn f() { let _l = L(1); if let 0 = L(2).n() {} else { print!("else ") } }
fn g() { let _l = L(1); while let 0 = L(2).n() {} }
fn h() { let _l = L(1); print!("{} ", L(2).n()) }
fn i() { let _l = L(1); { L(2).n(); } }
fn j() -> u8 { let _l = L(1); { L(2).n() } }
fn k() -> u8 { let _l = L(1); return L(2).n() }
fn l() -> u8 { let _l = L(1); if true { L(2).n() } else { 1 } }
fn m() -> u8 { let _l = L(1); match 1 { 1 => L(2).n(), _ => 1 } }
fn n() -> bool { let _l = L(1); L(2).n() == 2 && L(3).n() == 3 }
fn o() -> bool { let _l = L(1); let c = || L(2).n() == 2; c() }
fn q() -> u8 { let _l = L(1); loop { let _k = L(5); break L(2).n() } }
fn main() { a(); println!("a"); b(); println!("b"); c(); println!("c"); d(); println!("d"); e(); println!("e"); f(); println!("f"); g(); println!("g"); h(); println!("h"); i(); println!("i"); j(); println!("j"); k(); println!("k"); l(); println!("l"); m(); println!("m"); n(); println!("n"); o(); println!("o"); q(); println!("q"); }
