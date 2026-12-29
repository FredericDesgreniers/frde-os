// What a program is told when it's made: `d.sh` and `n.sh` turn on `told`.
macro_rules! told {
    () => { cfg!(feature = "told") };
}
#[cfg(feature = "told")]
const WORD: &str = "told";
#[cfg(not(feature = "told"))]
const WORD: &str = "not told";
const ALSO: bool = cfg!(feature = "told");
struct S;
impl S {
    fn is(&self) -> bool { cfg!(feature = "told") && !cfg!(feature = "tol") }
}
fn main() {
    let inside = || cfg!(not(feature = "told"));
    println!("{WORD} {ALSO} {} {} {} {}", S.is(), told!(), inside(), cfg!(feature = "nothing"));
}
