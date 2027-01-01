// How long what has no name lives.
use std::cell::RefCell;
thread_local!(static LOG: RefCell<Vec<String>> = RefCell::new(vec![]));
fn say(s: String) { LOG.with(|l| l.borrow_mut().push(s)); }
fn show(what: &str) { println!("{what}: {:?}", LOG.take()); }
struct D(&'static str, Vec<u32>);
impl Drop for D { fn drop(&mut self) { say(format!("-{}", self.0)); } }
impl D { fn it(&self) -> &Vec<u32> { &self.1 } fn me(self) -> D { self } }
fn d(n: &'static str) -> D { say(format!("+{n}")); D(n, vec![1, 2]) }
fn r(n: &'static str, ok: bool) -> Result<D, String> { if ok { Ok(d(n)) } else { Err(n.into()) } }
fn t1() -> Result<(), String> { for x in r("a", true)?.it().iter() { say(x.to_string()); } show("for ?"); Ok(()) }
fn t2() -> Result<usize, String> { let n = r("a", true)?.it().len(); say("after".into()); Ok(n) }
fn t3() -> Result<(), String> { for x in d("a").it() { let _ = r("b", *x == 1)?; } Ok(()) }
fn t4() -> usize { match d("a").it() { v if v.len() > 5 => 0, v => { say("arm".into()); v.len() + d("b").it().len() } } }
fn t5() -> usize { if d("a").it().len() > 1 { say("yes".into()); } if let Some(v) = d("b").it().first() { say(v.to_string()); } else { say("no".into()); } while d("c").it().len() > 5 {} 1 }
fn t14() -> usize { if let Some(v) = d("b").it().get(9) { say(v.to_string()); } else { say("no".into()); } let mut n = 0; while let Some(v) = d("w").it().get(n) { say(v.to_string()); n += 1; } let x = if let Some(q) = d("i").it().first() { *q as usize } else { 0 }; say("x".into()); match r("m", true) { Ok(d) if d.1.len() > 5 => 0, Ok(D(_, ref v)) => v.len() + x, Err(_) => 1 } }
fn t15() -> Option<usize> { let D(_, v) = &d("p"); let Some(k) = d("le").it().first().copied() else { return None }; say("k".into()); let Some(_) = d("el").it().get(7).copied() else { say("else".into()); return Some(k as usize + v.len()) }; None }
fn t6() -> usize { let v = &d("long"); say("mid".into()); v.it().len() }
fn t7() -> u32 { let (a, b) = (d("x").it()[0], d("y").me().it()[1]); say("mid".into()); a + b }
fn t8() -> u32 { let s = { let q = d("q"); q.it()[0] + d("tail").it()[1] }; say("out".into()); s }
fn t9(n: u32) -> u32 { d("ret").it()[0] + match n { 0 => return 7, 1 => d("one").it()[1], _ => { let _k = d("k"); 3 } } }
fn t10() -> bool { d("l").it().len() == 2 && d("r").it().len() == 3 || d("z").it().is_empty() }
fn t11() { let v = vec![d("v0"), d("v1")]; let [a, b] = &v[..] else { panic!() }; say(format!("{}{}", a.0, b.0)); let x = Some(d("s")).map(|d| d.me()).filter(|d| d.1.len() == 2); say("k".into()); drop(v); if let Some(D(n, _)) = &x { say(n.to_string()); } }
fn t12() { let mut a = [d("0"), d("1")]; a[0] = d("2"); say("set".into()); let c = |q: D| q.it().len(); c(d("arg")); let t = std::mem::replace(&mut a[1], d("3")); say(t.0.into()); }
struct W<'a> { of: &'a D }
fn t13() { let w = W { of: &d("ext") }; say("mid".into()); let _ = w.of.it(); let z = Some(&d("gone")).map(|x| x.it().len()); say(format!("{z:?}")); }
fn main() {
    let _ = t1(); show("t1"); let _ = t2(); show("t2"); let _ = t3(); show("t3"); t4(); show("t4"); t5(); show("t5"); t6(); show("t6"); t7(); show("t7"); t8(); show("t8");
    for n in 0..3 { t9(n); show("t9"); }
    t10(); show("t10"); t11(); show("t11"); t12(); show("t12"); t13(); show("t13"); t14(); show("t14"); t15(); show("t15");
}
