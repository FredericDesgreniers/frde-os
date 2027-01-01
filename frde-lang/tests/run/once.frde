// A boxed function that can only be called once, with arguments that are worked out on the spot.
struct P { a: usize }
struct D(&'static str);
impl Drop for D { fn drop(&mut self) { println!("{} is gone", self.0) } }
fn two(s: &str) -> usize { println!("argument {s}"); 2 }
fn make(s: &'static str) -> Box<dyn FnOnce(usize, P) -> usize> {
    let d = D(s);
    Box::new(move |x, p| { let d = d; println!("called {}", d.0); x * 10 + p.a })
}
struct Later { f: Option<Box<dyn FnOnce(String) -> usize>>, n: usize }
fn stops(d: D, f: Box<dyn FnOnce(usize) -> usize>, n: Option<usize>) -> Option<usize> { let x = f(n?); drop(d); Some(x) }
fn main() {
    let f = make("first");
    println!("{}", f(two("a"), P { a: 1 }));
    println!("{}", make("second")(two("b"), P { a: two("c") }));
    let mut f = make("third");
    println!("{}", f({ f = make("fourth"); two("d") }, P { a: 5 }));
    println!("{}", f(1, P { a: 6 }));
    let mut l = Later { f: Some(Box::new(|s: String| s.len())), n: 3 };
    println!("{} {}", l.f.take().unwrap()("x".repeat(l.n)), l.f.is_none());
    let e = D("held");
    println!("{:?}", stops(D("one"), Box::new(move |x| { let _e = &e; x }), None));
    println!("{:?}", stops(D("two"), Box::new(|x| x + 1), Some(1)));
}
