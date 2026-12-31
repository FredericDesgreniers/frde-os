// What was cloned, taken or lent is a thing of its own, or the same thing, also where a script keeps it as an object.
#[derive(Debug, Clone, PartialEq)] enum Step { None, Name(String), Count(u32), Both { a: u32, b: [u32; 2] } }
#[derive(Debug, Clone, PartialEq)] struct Row { step: Step, n: u32 }
#[derive(Debug, Clone)] enum Of<T> { One(T), Two(T, u32) }
fn next(s: &mut Step) { match s { Step::None => *s = Step::Count(0), Step::Name(s) => s.push('!'), Step::Count(n) => *n += 1, Step::Both { a, b } => { *a += 1; b[1] += 1; } } }
fn zero_tail(a: &mut [i32; 4]) { let [_, rest @ ..] = a; for x in rest.iter_mut() { *x = 0 } }
fn all_new(a: &mut [i32; 4]) -> i32 { let [first, rest @ ..] = a; *rest = [7, 8, 9]; let kept = *rest; rest[0] = 1; *first += kept[0]; rest.iter().sum() }
fn main() {
    let mut all = vec![Step::None, Step::Name("a".into()), Step::Count(1), Step::Both { a: 1, b: [2, 3] }];
    let before = all.clone();
    all.iter_mut().for_each(next);
    println!("{all:?} {before:?}");
    let mut row = Row { step: Step::Count(5), n: 1 };
    let (old, some, boxed) = (row.clone(), Some(row.clone()), Box::new(row.clone()));
    next(&mut row.step); row.n = 2;
    println!("{row:?} {old:?} {some:?} {boxed:?} {}", row == old);
    let mut of = Of::Two(Step::Count(1), 1); let kept = of.clone();
    if let Of::Two(s, n) = &mut of { next(s); *n = 9; }
    let mut plain = Of::One(1); let other = plain.clone(); if let Of::One(n) = &mut plain { *n = 2; }
    println!("{of:?} {kept:?} {plain:?} {other:?}");

    let mut a = [1, 2, 3, 4]; zero_tail(&mut a);
    let mut b = [1, 2, 3, 4]; let sum = all_new(&mut b);
    println!("{a:?} {b:?} {sum}");
    let mut c = [vec![1], vec![2], vec![3]];
    { let [_, rest @ ..] = &mut c; rest[0].push(4); rest[1] = vec![]; }
    let mut other = [vec![8], vec![9]];
    { let [_, rest @ ..] = &mut c; std::mem::swap(rest, &mut other); let was = std::mem::replace(rest, [vec![5], vec![6]]); rest[0].push(0); println!("{was:?}"); }
    println!("{c:?} {other:?}");
    let mut grid = [[0; 3]; 3]; let [top, below @ ..] = &mut grid; top[0] = 1; below[1][2] = 2; below[0] = [5; 3];
    println!("{grid:?}");
    let d = [1, 2, 3]; let [_, mut copied @ ..] = d; copied[0] = 9; println!("{d:?} {copied:?}");
    let cells = [std::cell::Cell::new(1), std::cell::Cell::new(2)]; let [_, r @ ..] = &cells; r[0].set(5); println!("{}", cells[1].get());
    let mut chunks = [3, 1, 2, 9, 0, 5]; chunks.as_chunks_mut::<2>().0.sort(); let taken = chunks.as_chunks::<2>().0.to_vec(); chunks[0] = 7; println!("{chunks:?} {taken:?}");
}
