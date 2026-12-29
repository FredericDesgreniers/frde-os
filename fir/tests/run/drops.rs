// The order in which things are dropped.
use std::{cell::RefCell, rc::Rc};
type Log = Rc<RefCell<Vec<String>>>;
struct D(&'static str, Log);
impl Drop for D {
    fn drop(&mut self) {
        self.1.borrow_mut().push(self.0.to_string());
    }
}
struct Pair { a: D, b: D }
enum E { One(D), Two(D, D), None }
fn early(l: &Log, n: i32) -> Option<D> {
    let _a = D("early-a", l.clone());
    if n == 0 { return None; }
    let b = D("early-b", l.clone());
    if n == 1 { return Some(b); }
    let _c = D("early-c", l.clone());
    None
}
fn question(l: &Log, x: Result<D, D>) -> Result<(), D> {
    let _g = D("q-guard", l.clone());
    let v = x?;
    l.borrow_mut().push("got".into());
    drop(v);
    Ok(())
}
fn main() {
    let l: Log = Default::default();
    let d = |n| D(n, l.clone());
    let show = |what: &str| println!("{what}: {:?}", std::mem::take(&mut *l.borrow_mut()));
    { let _a = d("a"); let _b = d("b"); let _ = d("at once"); }
    show("scope");
    { let a = d("a"); let _b = d("b"); drop(a); }
    show("moved");
    { let p = Pair { a: d("pa"), b: d("pb") }; let _x = p.b; }
    show("part");
    { let mut a = d("old"); a = d("new"); let _ = &a; }
    show("assign");
    for n in 0..3 { let _ = early(&l, n); show("early"); }
    let _ = question(&l, Ok(d("ok"))); show("ok");
    let _ = question(&l, Err(d("err"))); show("err");
    { let v = vec![d("1"), d("2"), d("3")]; for x in v { if x.0 == "2" { break; } } }
    show("into_iter");
    { let e = E::Two(d("x"), d("y")); match e { E::Two(a, _) => drop(a), E::One(_) | E::None => {} } }
    show("match move");
    { let e = [E::One(d("z")), E::None]; if let E::One(r) = &e[0] { let _ = r.0; } }
    show("match ref");
    { let c; { let k = d("k"); c = move || k.0.len(); } println!("{}", c()); }
    show("closure");
    { let b: Box<dyn Fn() -> usize> = { let k = d("boxed"); Box::new(move || k.0.len()) }; println!("{}", b()); }
    show("dyn closure");
    { let f: Box<dyn FnOnce()> = { let k = d("once"); Box::new(move || drop(k)) }; f(); l.borrow_mut().push("after".into()); }
    show("once");
    { let mut o = Some(d("o")); let t = o.take(); l.borrow_mut().push(format!("{}", o.is_none())); drop(t); }
    show("take");
    { let mut v = vec![d("1"), d("2"), d("3"), d("4")]; v.remove(1); v.truncate(2); v.insert(0, d("0")); v.swap(0, 1); v.retain(|x| x.0 != "1"); show("vec inner"); }
    show("vec");
    { let x = loop { let _i = d("i"); break d("r"); }; l.borrow_mut().push("mid".into()); let _ = &x; }
    show("loop");
    { let r = Rc::new(d("rc")); let r2 = r.clone(); drop(r); l.borrow_mut().push("one left".into()); drop(r2); }
    show("rc");
    { d("temp").0.len(); l.borrow_mut().push("next".into()); }
    show("temp");
    { match d("scrut").0.len() { _ => l.borrow_mut().push("arm".into()) } }
    show("scrutinee");
    { let _t = (d("t0"), d("t1")); let [_a, _b] = [d("e0"), d("e1")]; }
    show("tuple");
    { let cond = l.borrow().is_empty(); let v; if cond { v = d("maybe"); let _ = &v; } }
    show("maybe");
}
