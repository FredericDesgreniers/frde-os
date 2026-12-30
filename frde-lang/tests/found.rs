// The same as `again.rs`, for what macros declare in a body and others can find without its name. As long as any of that is there,
// nothing is kept of the first half, whatever changes.
// Bodies are checked at the same time, so one can look for an impl before a macro in another one declares it. What macros declare is
// checked after all others, so that is where they are looked for here.
//= 1 half something in a body, before a macro declares anything
//= 2 anew an impl that others find instead of another one
//= 3 anew something in the body that finds it
//= 4 half the impl is gone
//= 5 half something in a body after that
//= 6 anew a function that another one finds by its name for other languages
//= 7 anew one that hides a type
//= 8 wrong one that has itself in what it hides
//= 9 wrong an impl without all that has to be in it
//= 10 anew what lets something go to another thread
//= 11 anew and something else
//= 12 wrong and not any more
use std::rc::Rc;

trait Is {
    fn is(&self) -> u32 { 1 }
}
trait Must {
    fn must(&self) -> u32;
}
struct Mine(Rc<u32>);
impl Is for &Mine {}
macro_rules! is { ($t:ty, $n:expr) => { impl Is for $t { fn is(&self) -> u32 { $n } } }; }
macro_rules! must { ($t:ty) => { impl Must for $t {} }; }
macro_rules! goes { ($t:ty) => { unsafe impl Send for $t {} }; }
macro_rules! named { ($n:expr) => { #[no_mangle] extern "C" fn has_a_name() -> u32 { $n } }; }
macro_rules! hides { () => { fn hidden(n: u32) -> impl Fn() -> u32 { move || n } }; }
macro_rules! itself { () => {
    fn hidden(n: u32) -> impl Fn() -> u32 {
        let f = if n > 0 { Some(hidden(n - 1)) } else { None };
        move || f.as_ref().map_or(0, |_| 1)
    }
}; }
extern "C" {
    fn has_a_name() -> u32;
}

#[inline(never)]
fn gives() -> u32 {
//2     is!(Mine, 2); //-4
//6     named!(4); //-7
//7     hides!(); //-8
//8     itself!(); //-9
//9     must!(Mine); //-10
//10     goes!(Mine); //-12
    3
}
macro_rules! later { () => {
    fn later() -> u32 {
        let m = Mine(Rc::new(3));
        let n = (&m).is();
//10         let n = n + std::thread::spawn(move || { let m = m; *m.0 }).join().unwrap();
        n
    }
}; }
#[inline(never)]
fn finds() -> u32 {
    later!();
//3     let _n = 3;
    later()
}
#[inline(never)]
fn calls() -> u32 {
//6     return unsafe { has_a_name() }; //-7
    5
}
#[inline(never)]
fn other(n: u32) -> u32 {
//1     let n = n + 1;
//5     let n = n + 2;
//11     let n = n + 3;
    n * 2
}
fn main() {
    println!("{} {} {} {}", gives(), finds(), calls(), other(3));
}
