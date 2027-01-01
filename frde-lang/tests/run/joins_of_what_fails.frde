use std::fmt;
struct Bad;
impl fmt::Display for Bad {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("half")?; Err(fmt::Error) }
}
fn main() {
    println!("before");
    println!("{}", format!("{}{}", Bad, 1));
    println!("after");
}
