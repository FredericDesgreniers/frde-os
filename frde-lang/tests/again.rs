// `i.sh` compiles this step by step too, to see what is kept of the first half: how each function is before it's made fast.
// Each step says whether that is kept: `half` if only bodies changed, `anew` if everything has to be looked at again,
// `much` if it's kept, but so much is new that it's written down again, and `wrong` if it's no program.
//= 1 half a number in a body
//= 2 half a closure before others in the same body
//= 3 half something generic that closures of others are given to
//= 4 half a line more in a body, so that others below it stop somewhere else
//= 5 anew the same above a constant that says in which line it is
//= 6 anew what runs to know a constant
//= 7 anew the type that a function hides
//= 8 half an address goes where nobody knows what is written with it
//= 9 half and not any more
//= 10 anew a file that is included, which a line at the end says too
//= 11 anew what the environment says
//= 12 half a body in which a macro declares something
//= 13 anew something declared in a body
//= 14 anew a function more
//= 15 half types that something was never used with, with closures and with what a macro declares in it
//= 16 wrong a mistake in a body
//= 17 half and not any more
//= 18 much a lot that nobody needed until now
//= 19 half a line more in a body after that
//= 20 anew what runs to know a constant after that
//= 21 anew a number outside of bodies
//= 22 half a closure that a macro makes before others that it makes in the same body
//= 23 half a macro that declares another type with the same name in a body
//= 24 half a body with something in it that is called through a table
//= 25 wrong two types get the same number, and nobody else asked for one of them now
//= 26 half and not any more
//= 27 wrong a function more that can't be proven, which is found out when the first half is there already
//= 28 wrong the same mistake after a change somewhere else
//= 29 half and not any more
//= 30 wrong what a check runs that nobody uses
//= 31 anew and not any more
//= 32 wrong a check that a macro makes in a body
//= 33 half and not any more
//= 34 anew the type that a function of an impl hides
use std::{collections::{BTreeMap, HashMap, HashSet}, fmt::Debug};

macro_rules! bare {
    ($t:ty) => {
        const BY: $t = 3;
        struct Bare($t);
        #[inline]
        fn bare(n: usize) -> Vec<Bare> { (0..n).map(|_| Bare(BY)).collect() }
    };
}
macro_rules! adds {
    ($l:expr, $x:expr) => { each_of($l, |x| x as u64 + $x as u64) };
}
macro_rules! show {
    ($($x:expr),*) => { println!("{} {}", line!(), [$(format!("{:?}", $x)),*].join(" ")) };
}

fn three() -> u32 {
    3 //-30
//30     4 //-31
//31     3
}
const _: () = assert!(three() == 3);
// The steps before the fifth change nothing above this.
#[inline(never)]
fn above(n: u32) -> u32 {
//5     let n = n ^ 1;
    n % 7
}
#[inline(never)]
fn knows(i: usize) -> u32 {
    RAN[i % 2] + OUTSIDE
}
const OUTSIDE: u32 = 5; //-21
//21 const OUTSIDE: u32 = 6;
const HERE: u32 = line!();
#[inline(never)]
fn plain(n: u32) -> u32 {
    n * 3 + 1 //-1
//1     n * 5 + 1
//19     // One more.
}
#[inline(never)]
fn each_of<T: Copy + Debug, R: Debug>(l: &[T], f: impl Fn(T) -> R) -> Vec<R> {
//3     assert!(l.len() < 1000);
    l.iter().map(|x| f(*x)).collect()
}
#[inline(never)]
fn closures(l: &[u32], by: u32) -> Vec<u32> {
//2     let more = each_of(l, |x| x as u8 + 1);
    let (all, name) = (each_of(l, |x| x * by), String::from("closures"));
    let last = move |n: u32| n + name.len() as u32;
//2     show!(more);
    all.into_iter().map(last).collect()
}
#[inline(never)]
fn holds(l: &[u32], a: u64, b: String) -> Vec<String> {
    each_of(l, move |x| format!("{b}{}", x as u64 + a))
}
#[inline(never)]
fn made(l: &[u32], n: u8) -> usize {
//22     let all = [String::new(), n.to_string()];
//22     show!(adds!(l, all[1].len()));
    let (a, b) = (adds!(l, n), adds!(l, l[0]));
    a.len() + b.len()
}
#[inline(never)]
fn long(n: u32) -> u32 {
//4     let n = n + 1;
    n / 2
}
#[inline(never)]
fn stops(l: &[u32], i: usize) -> u32 {
    if i > 100 { panic!("too far") }
    let n = l.get(i).expect("something is there");
    show!(n);
    l[i + 1] + line!()
}
const fn runs(n: u32) -> u32 {
    let mut all = 1;
    let mut i = 0;
    while i < n {
        all = all * 3 + i; //-6
//6         all = all * 5 + i;
        i += 1;
    }
    all + more(n)
}
const fn more(n: u32) -> u32 {
    n + 2 //-20
//20     n + 3
}
const RAN: [u32; 2] = [runs(3), runs(4)];
#[inline(never)]
fn hides(n: u32) -> impl Fn(u32) -> u32 {
    move |x| x + n //-7
//7     let (n, m) = (n as u64, 3u64);
//7     move |x| x + (n * m) as u32
}
#[inline(never)]
fn asks() -> u32 {
    let f = hides(4);
    f(2) + std::mem::size_of_val(&f) as u32
}
trait Hides {
    fn hides(&self) -> impl Fn(u32) -> u32 { |x| x }
}
impl Hides for u32 {
    fn hides(&self) -> impl Fn(u32) -> u32 {
        let n = *self;
        move |x| x + n //-34
//34         let m = 3u64;
//34         move |x| x + n * m as u32
    }
}
impl Hides for u8 {}
#[inline(never)]
fn asks_what_an_impl_hides(h: impl Hides) -> u32 {
    let f = h.hides();
    f(2) + std::mem::size_of_val(&f) as u32
}

/// All that is ever put in `at` fits, so nobody has to look. Whoever has an address of all of it can put anything there.
struct Place {
    at: usize,
    all: [u32; 4],
}
#[inline(never)]
fn get(p: &Place) -> u32 {
    p.all[p.at]
}
#[inline(never)]
fn change(p: &mut Place, n: usize) {
//8     unsafe { *(p as *mut Place as *mut usize) = n } //-9
    p.at = n % 4;
}

fn told<T: 'static>(_: &T) -> (&'static str, String) {
    (std::any::type_name::<T>(), format!("{:?}", std::any::TypeId::of::<T>()))
}
#[inline(never)]
fn bares(n: u8) -> usize {
    bare!(u32); //-23
//23     bare!(u64);
//12     show!(n);
    let mut l = bare(2);
    l.push(Bare(n.into()));
    let end = move |i: usize| l[i].0 as usize + std::mem::size_of::<Bare>();
    show!(told(&end), told(&|n: u8| n + 1));
    end(1)
}
// The same file twice, so its type is at the same place in both.
#[path = "twin.rs"]
mod one;
#[path = "twin.rs"]
mod two;
#[inline(never)]
fn twins(n: u32) -> bool {
//25     show!(told(&two::Twin(n))); //-26
//26     let n = n + 1;
    told(&one::Twin(n)).0.len() > 3
}
#[inline(never)]
fn boxed(n: u32) -> Vec<Box<dyn Fn(u32) -> u32>> {
//24     let n = n + 1;
    vec![Box::new(move |x| x + n), Box::new(|x| x * 2)]
}
#[inline(never)]
fn also<T: Debug + Clone>(x: T) -> String {
    bare!(u8);
    let l = [(x.clone(), Bare(BY)), (x, bare(3).remove(1))];
    let end = |n: usize| format!("{:?} {}", l[n].0, l[n].1.0);
    end(1)
}
#[inline(never)]
fn inside(n: u32) -> u32 {
//13     const BY: u32 = 3;
//13     return n * BY;
    n * 2
}
//14 #[inline(never)]
//14 fn another(n: u32) -> u32 {
//14     n.pow(2)
//14 }
#[inline(never)]
fn included() -> usize {
    let said: Option<&str> = option_env!("FRDE_WORDS");
    include_str!("words.txt").len() + said.map_or(0, |w| w.len())
}
#[inline(never)]
fn uses(l: &[u32]) -> String {
//15     show!(also(l.len() as u8), each_of(&["a", "b"], |s| s.len()), also(vec![Some(2.5)]));
//16     let l: &str = l; //-17
    also(l.to_vec())
}
//27 #[inline(never)]
//27 prove fn never_fails(l: &[u32], i: usize) -> u32 {
//27     l[i] //-29
//29     l.get(i).copied().unwrap_or(0)
//27 }
#[inline(never)]
fn lots(l: &[u32]) {
//18     let mut a: BTreeMap<String, HashMap<u16, Vec<Option<String>>>> = BTreeMap::new();
//18     let mut b: HashMap<(u8, i64), BTreeMap<u8, HashSet<String>>> = HashMap::new();
//18     for x in l {
//18         a.entry(x.to_string()).or_default().entry(*x as u16).or_default().push(Some(format!("{x:x}")));
//18         b.entry((*x as u8, 1)).or_default().entry(3).or_default().insert(x.to_string());
//18     }
//18     let mut c: Vec<(i16, String)> = a.keys().map(|k| (k.len() as i16, k.clone())).collect();
//18     c.sort_by(|a, b| b.cmp(a));
//18     c.dedup();
//18     let (d, e): (Vec<i16>, Vec<String>) = c.iter().cloned().unzip();
//18     show!(a.range("1".to_string()..).count(), b.values().map(|b| b.len()).max(), c, d, e.join("+").split('+').rev().collect::<Vec<_>>());
//18     a.retain(|k, _| k != "3");
//18     let f: std::collections::VecDeque<char> = e.concat().chars().rev().collect();
//18     show!(a, f, e.iter().map(|x| x.parse::<f32>()).collect::<Result<Vec<_>, _>>(), "a-b".replace('-', "+").to_uppercase());
    show!(l.len());
}
macro_rules! is_three {
    ($n:expr) => { const _: () = assert!($n == 3); };
}
#[inline(never)]
fn checks() -> u32 {
    is_three!(3); //-32
//32     is_three!(4); //-33
//33     is_three!(3);
    three()
}
fn main() {
    let l: Vec<u32> = std::env::args().map(|a| a.len() as u32).chain(1..9).collect();
    show!(plain(l[0]), closures(&l, 2), holds(&l, 3, "x".into()), long(l[1]), above(l[2]));
    show!(HERE, knows(0), made(&l, 3), asks(), inside(l[2]), included(), uses(&l), asks_what_an_impl_hides(5u32), asks_what_an_impl_hides(5u8));
    let mut p = Place { at: 1, all: [l[1], 2, 3, 4] };
    change(&mut p, l.len());
    show!(get(&p), std::any::type_name::<Place>(), std::any::TypeId::of::<Place>() == std::any::TypeId::of::<BTreeMap<u8, HashMap<u8, HashSet<u8>>>>());
    show!(bares(l[1] as u8), boxed(l[1]).iter().map(|f| f(3)).sum::<u32>(), twins(3));
    lots(&l);
//27     show!(never_fails(&l, 2));
//28     show!(l.first());
    show!(checks());
    show!(stops(&l, 1));
}
