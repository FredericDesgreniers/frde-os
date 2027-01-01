use std::cmp::Ordering;
use std::hint::black_box;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Later { A = 5, B, C }
#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(i8)]
enum Below { A = -3, B, C }
#[derive(Clone, Copy, Debug)]
enum Apart { A = 1, B = 3, C = 4 }
#[derive(Clone, Copy, Debug)]
enum Back { A = 3, B = 2, C = 1 }
#[derive(Clone, Copy, Debug)]
#[repr(i64)]
enum Large { A = 1 << 40, B, C }
#[derive(Clone, Copy, Debug)]
enum Alone { A = 9 }

fn main() {
    for x in [Later::A, Later::B, Later::C] { let x = black_box(x); print!("{x:?} {} {} ", x as i32, x as u8 * 2); }
    println!();
    for x in [Below::A, Below::B, Below::C] { let x = black_box(x); print!("{x:?} {} {} {} ", x as i32, x as u8, 0 - x as i64); }
    println!();
    for x in [Apart::A, Apart::B, Apart::C] { let x = black_box(x); print!("{x:?} {} ", x as usize); }
    for x in [Back::A, Back::B, Back::C] { let x = black_box(x); print!("{x:?} {} ", x as usize); }
    for x in [Large::A, Large::B, Large::C] { let x = black_box(x); print!("{x:?} {} ", x as i64); }
    println!("{}", black_box(Alone::A) as u8);
    println!("{:?} {:?}", Later::A.cmp(&Later::C), black_box(Later::C).max(Later::B));

    for (a, b) in [(1, 2), (2, 1), (2, 2)] {
        let (a, b) = (black_box(a), black_box(b));
        print!("{:?} {:?} {:?} {} ", a.cmp(&b), (a as u64).cmp(&(b as u64)), b.cmp(&a).reverse(), a.cmp(&b) as i8);
        print!("{:?} {:?} ", i64::MIN.cmp(&(a as i64)), (a == 1).cmp(&(b == 1)));
        println!("{}", match a.cmp(&b) { Ordering::Less => "less", Ordering::Equal => "equal", Ordering::Greater => "greater" });
    }
    println!("{:?} {:?} {:?}", 'a'.cmp(&'é'), u128::MAX.cmp(&1), black_box("ab").cmp("b"));
    let mut all = vec![(3, 'c'), (1, 'z'), (3, 'a'), (2, 'b')];
    all.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    println!("{all:?}");
}
