//1 // A line more, so everything after it is somewhere else, and a panic says so.
// `i.sh` compiles this step by step, each time with what it kept from the last one.
use std::{collections::HashMap, fmt::Display};

//2 // Nothing needs this but `main`.
//2 fn more(l: &[u32]) -> u32 {
//2     l.iter().map(|n| n * 3).filter(|n| n % 2 == 0).sum()
//2 }
/// It becomes a part of who calls it.
fn small(n: u32) -> u32 {
    n * 7 + 1 //-3
//3     n * 9 + 1
}
/// It's only called once, so it goes there however long it is. From the fourth step on it doesn't.
#[inline(never)]
fn user(l: &[u32]) -> u32 {
    long(l, 3).wrapping_add(small(l.len() as u32))
}
//4 #[inline(never)]
//4 fn other(l: &[u32]) -> u32 {
//4     long(l, 5) ^ long(l, 6)
//4 }
fn long(l: &[u32], k: u32) -> u32 {
    let mut n = k;
    for (i, x) in l.iter().enumerate() {
        n = n.rotate_left(k) ^ x.wrapping_mul(i as u32 + 1);
        if n % 5 == 0 {
            n = n.wrapping_add(l[(n as usize) % l.len()]);
        } else if n % 7 == 1 {
            n ^= l[(i * 3) % l.len()] << (n % 13);
        }
        match n % 11 {
            0 => n = n.wrapping_mul(13) ^ 0x55,
            1 | 4 => n = n.wrapping_sub(x / (k + 1)),
            2 => n = n.swap_bytes(),
            7 => n = !n,
            _ => n = n.wrapping_add(17),
        }
    }
    n
}
/// What is ever put in `at` is all that it can be, so nobody has to look whether it's in the list, until the fifth step.
struct Place {
    at: usize,
}
#[inline(never)]
fn place(n: u32) -> Place {
    Place { at: if n > 3 { 2 } else { 1 } } //-5
//5     Place { at: if n > 3 { 9 } else { 1 } }
}
#[inline(never)]
fn look(l: &[u32; 4], p: &Place) -> u32 {
    if p.at < 4 { l[p.at] } else { 0 }
}
/// Numbers that are known while it's compiled.
static TABLE: [u32; 4] = [2, 3, 5, 7]; //-6
//6 static TABLE: [u32; 4] = [2, 3, 6, 7];
const WORDS: [&str; 2] = ["one", "two"]; //-6
//6 const WORDS: [&str; 2] = ["one", "three"];
/// Two sums that we had forgot what was before these numbers: the first multiplied with them, and the second turned by so many bits.
const ODD: [u64; 6] = [1, 7, 0xa0761d6478bd642f, 0xe7037ed1a0b428db, 0x8ebc6af09c88c6e3, 0x589965cc75374cc3]; //-10
//10 const ODD: [u64; 6] = [2, 7, 0xa0761d6478bd642f, 0xe7037ed1a0b428db, 0x8ebc6af09c88c6e3, 0x589965cc75374cc3];
#[inline(never)]
fn first_odd() -> u64 {
    let l = &ODD;
    l[0]
}
#[inline(never)]
fn some_odd(i: usize) -> u64 {
    ODD[i % 6]
}
const TWO: [u64; 6] = [1, 7, 0x8ebc68f09c88c6e3, 0xe7037ed1a03428db, 5, 6]; //-11
//11 const TWO: [u64; 6] = [2, 7, 0x8ebc68f09c88c6e3, 0xe7037ed1a03428db, 5, 6];
#[inline(never)]
fn first_two() -> u64 {
    let l = &TWO;
    l[0]
}
#[inline(never)]
fn some_two(i: usize) -> u64 {
    TWO[i % 6]
}
/// The instructions for these need numbers and tables that are only made with them: one of 4 bytes, one of 8, and four in one.
#[inline(never)]
fn tenth(x: f32) -> f32 {
    -x * 0.1
}
#[inline(never)]
fn third_of(x: f64) -> f64 {
    x / 3.0 + 0.7
}
#[inline(never)]
fn four(l: &mut [u32]) {
    for x in l {
        *x = x.wrapping_mul(7).wrapping_add(3);
    }
}
/// Each of these leads to itself in its instructions. When they change places, so does that.
static mut SEEN: [u32; 2] = [0; 2];
extern "interrupt" fn one(_: &mut [u64; 5]) {
    unsafe { SEEN[0] = 1 } //-12
//12     unsafe { SEEN[1] = 2 }
}
extern "interrupt" fn two(_: &mut [u64; 5]) {
    unsafe { SEEN[1] = 2 } //-12
//12     unsafe { SEEN[0] = 1 }
}
/// Who calls it can count on what it leaves alone.
#[inline(never)]
fn touches(a: &mut [u32; 4], b: &mut [u32; 4]) {
    a[1] += b[2];
//7     b[0] += a[1];
}
#[inline(never)]
fn around(n: u32) -> u32 {
    let (mut a, mut b) = ([n; 4], [n + 1; 4]);
    let before = b[0];
    touches(&mut a, &mut b);
    a[1] + before + b[0]
}
/// These call each other, and one in the middle is called from outside too.
fn even(n: u32) -> bool {
    n == 0 || odd(n - 1)
}
fn odd(n: u32) -> bool {
    n != 0 && third(n - 1)
//8         || n == 1000
}
fn third(n: u32) -> bool {
    n == 0 || even(n - 1)
}
/// These two are the same once they are made fast, and only the calls tell what each of them is given. So what is known of one
/// says nothing of the other, and it still has to be looked whether the numbers from both are in the list.
#[inline(never)]
fn last_digit(n: u32) -> u32 {
    (n % 10).wrapping_add(1)
}
#[inline(never)]
fn last_digit_the_long_way(n: u32) -> u32 {
    let nobody_needs_it = n ^ 5;
    let _ = nobody_needs_it.wrapping_mul(3);
    (n % 10).wrapping_add(1)
}
#[inline(never)]
fn one_of(l: &[u32; 4], i: u32) -> u32 {
    l[i as usize]
}
#[inline(never)]
fn another_of(l: &[u32; 4], i: u32) -> u32 {
    l[i as usize] ^ 1
}
/// They declare something inside, and what is outside of them is all the same when they change places. But a panic says in which line
/// it was.
#[inline(never)]
fn one_deep(l: &[u32], i: usize) -> u32 { //-13
//13 fn two_deep(l: &[u32], i: usize) -> u32 { //+13
    use std::convert::identity;
    identity(l[i])
}
#[inline(never)]
fn two_deep(l: &[u32], i: usize) -> u32 { //-13
//13 fn one_deep(l: &[u32], i: usize) -> u32 { //+13
    use std::convert::identity;
    identity(l[i]) ^ 1
}
trait Say {
    fn say(&self) -> String;
}
impl<T: Display> Say for Vec<T> {
    fn say(&self) -> String {
        self.iter().map(|x| format!("<{x}>")).collect::<Vec<_>>().join(",")
    }
}
//9 impl Say for HashMap<u32, u32> {
//9     fn say(&self) -> String {
//9         let mut l: Vec<_> = self.iter().collect();
//9         l.sort();
//9         format!("{l:?}")
//9     }
//9 }
fn main() {
    let l: Vec<u32> = std::env::args().map(|a| a.len() as u32).chain(1..9).collect();
    println!("{} {}", user(&l), look(&TABLE, &place(l[0])));
    println!("{} {} {}", around(l[1]), WORDS[l.len() % 2], TABLE.iter().sum::<u32>());
    println!("{} {} {}", even(l[2]), third(l[3]), odd(l[0]));
//2     println!("{}", more(&l));
//4     println!("{}", other(&l));
    println!("{} {}", one_deep(&l, l[3] as usize), two_deep(&l, l[4] as usize));
    let mut m = l.clone();
    four(&mut m);
    println!("{} {} {m:?} {}", tenth(l[1] as f32), third_of(l[2] as f64), one as usize != two as usize);
    let all: [Box<dyn Say>; 2] = [Box::new(l), Box::new(vec!["a", "b"])]; //-9
//9     let all: [Box<dyn Say>; 2] = [Box::new(l), Box::new(HashMap::from([(1, 2)]))];
    println!("{} {} {} {}", first_odd(), some_odd(all.len() - 2), first_two(), some_two(all.len() - 2));
    let n = all.len() as u32 * 7;
    println!("{}", if n > 100 { one_of(&TABLE, 3) } else { one_of(&TABLE, last_digit_the_long_way(n & 63)) });
    println!("{}", if n > 100 { another_of(&TABLE, 3) } else { another_of(&TABLE, last_digit(n & 63)) });
    all.iter().for_each(|s| println!("{}", s.say()));
}
