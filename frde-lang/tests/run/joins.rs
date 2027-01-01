use std::cell::Cell;
use std::fmt;

struct Says<'a>(&'a Cell<u32>);
impl fmt::Display for Says<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.0.set(self.0.get() + 1);
        write!(f, "<{}>", self.0.get())
    }
}
struct Padded(&'static str);
impl fmt::Display for Padded {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.pad(self.0) }
}
macro_rules! both { ($a:expr, $b:expr) => { format!("{}{}", $a, $b) } }
fn of<T: fmt::Display + ?Sized>(t: &T) -> String { format!("{t}|{t}") }
fn told<T: fmt::Display>(t: T) -> String { format!("({t})") }
fn asked(n: &Cell<u32>, add: u32) -> u32 { n.set(n.get() * 10 + add); n.get() }

fn main() {
    println!("[{}]", format!(""));
    println!("[{}]", format!("only \0 text {{}} \"quoted\" \\ `${{x}}`\n"));
    println!("[{}]", both!(1, 2));
    println!("[{}]", both!(-1i64, 2u64));
    println!("[{}]", both!(1u8, "a"));
    println!("[{}]", both!(u64::MAX, i128::MIN));
    println!("[{}]", both!(true, false));
    println!("[{}]", both!('a', 'é'));
    println!("[{}]", both!('\u{1F600}', 1));
    println!("[{}]", both!(1.0f64, 0.1f32));
    println!("[{}]", both!(-0.0, f64::NAN));
    println!("[{}]", both!(String::from("né"), &&&"on"));
    println!("[{}]", both!(Box::new(5), std::rc::Rc::new("rc")));
    println!("[{}]", both!(Padded("p"), &Padded("q")));
    let (a, b) = (3 - 1, 7);
    println!("[{}]", format!("{}{}", a - b, a + b));
    println!("[{}]", format!("{} and {b}", a * b));
    println!("[{}] [{}]", of("text"), of(&5));
    println!("[{}] [{}]", of(&Padded("x")), of(&"y" as &dyn fmt::Display));
    println!("[{}] [{}] [{}]", told(1), told("a"), told(String::from("s")));

    // Each is asked for in the order in which it's written, and what one changes is seen by the next.
    let n = Cell::new(0);
    println!("[{}]", format!("{}{}{}", Says(&n), Says(&n), Says(&n)));
    println!("[{}]", format!("{}, {}, {}", asked(&n, 1), asked(&n, 2), n.get()));
    println!("[{}]", format!("{}{}", Says(&n), n.get()));
    let mut s = String::from("before");
    let was = format!("{s}");
    s.push_str(" and after");
    println!("[{was}] [{s}] [{}]", format!("{}{}", s, { let mut t = s.clone(); t.push('!'); t }));

    // What says more of how it's written is as it was.
    println!("[{}]", format!("{:>4}{:<4}|{:03}|{:?}|{0}", 1, 2, 3, "q"));
    println!("[{}]", format!("{1}{0}", "a", "b"));
    println!("[{}]", format!("{0}{0}", a));
    println!("[{}]", format!("{:x}{}", 255, 255));
    println!("[{:>6}] [{:-^7}]", format!("{}{}", 1, 2), format!("{}", 'c'));
}
