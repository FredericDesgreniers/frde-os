//! When what is only used within a statement goes away, and in what order.
struct D(&'static str);
impl Drop for D { fn drop(&mut self) { print!("{} ", self.0) } }
impl D {
    fn on(&self, n: &'static str) -> D { D(n) }
    fn to(self, n: &'static str) -> D { print!("[{}>{n}] ", self.0); D(n) }
    fn n(&self) -> usize { self.0.len() }
}
struct Two { a: D, b: D }
enum E { One(D), None }
fn mk(_: &D, n: &'static str) -> D { D(n) }
fn both(_: &D, _: &D, n: &'static str) -> D { D(n) }
fn takes(_: D, _: &D) {}
fn stop(yes: bool) -> Option<D> { if yes { None } else { Some(D("some")) } }
fn early(yes: bool) -> Option<usize> { let _a = D("a"); let n = both(&D("e1"), &stop(yes)?, "e2").n(); takes(D("e3"), &stop(!yes)?); Some(n) }
fn tail() -> usize { let _x = D("x"); mk(&D("tail"), "made").n() }
fn tail2() -> D { let _x = D("x"); mk(&D("tail"), "made") }
fn line(s: &str) { println!("| {s}"); }
fn main() {
    mk(&D("t1"), "v1"); line("statement");
    let _ = mk(&D("t2"), "v2"); line("let _");
    { let _x = mk(&D("t3"), "v3"); line("let"); } line("end");
    { mk(&D("t4"), "v4") }; line("block");
    if mk(&D("t5"), "v5").n() == 2 { line("in if"); } line("if");
    if let D("v6") = mk(&D("t6"), "v6") { line("in if let"); } line("if let");
    match mk(&D("t7"), "v7") { _ => line("in match") } line("match");
    match mk(&D("t8"), "v8").n() { 2 => line("in match"), _ => () } line("match number");
    while mk(&D("t9"), "v9").n() == 3 {} line("while");
    { let r = &mk(&D("t10"), "v10"); line("held"); r.n(); } line("end");
    { let r = &Two { a: D("a"), b: mk(&D("t11"), "b") }; line("held two"); r.a.n(); } line("end");
    { let r = &mk(&D("t12"), "v12").0; line("held part"); r.len(); } line("end");
    both(&D("p"), &D("q"), "r"); line("both");
    both(&mk(&D("p1"), "p2"), &mk(&D("q1"), "q2"), "r").on("s").on("u"); line("chain");
    D("m").to("n").on("o").to("p"); line("moved chain");
    takes(D("g"), &D("h")); line("given");
    takes(mk(&D("g1"), "g2"), &mk(&D("h1"), "h2")); line("given and lent");
    let n = mk(&D("i"), "j").n() + mk(&D("k"), "l").n(); line("sum");
    let _b = mk(&D("i"), "j").n() == 1 && mk(&D("k"), "l").n() == n; line("and");
    let _b = mk(&D("i"), "j").n() == 2 || mk(&D("k"), "l").n() == n; line("or");
    let _a = [mk(&D("a1"), "a2"), mk(&D("a3"), "a4")]; line("array");
    let t = (mk(&D("b1"), "b2"), D("b3")).1; line("part of a tuple"); drop(t); line("dropped");
    early(true); line("early"); early(false); line("not early");
    tail(); line("tail"); tail2(); line("tail2");
    let e = E::One(mk(&D("c1"), "c2")); line("in enum");
    match &e { E::One(d) => { mk(d, "c3"); } E::None => () } line("matched");
    let c = |n| mk(&D("cl"), n); c("c4"); line("closure");
    let mut x = D("old"); x = mk(&x, "new"); line("assigned"); x.0 = D("tmp").0; line("text");
    for d in [D("f1"), D("f2")].iter().map(|d| d.on("g")) { d.n(); line("round"); } line("for");
    let v: Vec<D> = vec![mk(&D("w1"), "w2")]; mk(&v[0], "w3"); line("vec");
    let s = format!("{}{}", mk(&D("y1"), "y2").0, D("z").0); line(&s);
    loop { break { mk(&D("br"), "bs").n() }; }; line("break");
    let _ = &mk(&D("u1"), "u2"); line("let _ ref"); let _ = (&D("u3"), D("u4")); line("let _ tuple");
    let Two { a, .. } = Two { a: D("ta"), b: D("tb") }; line("taken apart"); let _k = a;
    let Some(z) = stop(false) else { return }; line("else"); z.n();
}
