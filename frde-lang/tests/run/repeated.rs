// The same value many times in a constant, for every count around the powers of two.
use std::hint::black_box as hide;
const PAIR: (u8, i64) = (7, -3);
const fn name() -> Option<&'static str> { Some("yes") }
macro_rules! all {
    ($($n:literal)*) => { $({
        const PAIRS: [(u8, i64); $n] = [PAIR; $n];
        static NAMES: [Option<&str>; $n] = [name(); $n];
        static ROWS: [[u16; 3]; $n] = [[1, 2, 3]; $n];
        let bytes: [u8; $n + 1] = const { let mut a = [9; $n + 1]; a[$n] = 1; a };
        let pairs: i64 = hide(PAIRS).iter().map(|p| p.0 as i64 + p.1).sum();
        let names: usize = hide(&NAMES).iter().map(|n| n.unwrap().len()).sum();
        let rows: u32 = hide(&ROWS).iter().map(|r| r[0] as u32 + r[1] as u32 * 10 + r[2] as u32 * 100).sum();
        println!("{} {pairs} {names} {rows} {} {}", $n, hide(bytes).iter().map(|b| *b as u32).sum::<u32>(), NAMES[hide($n - 1)].unwrap());
    })* };
}
static NOTHING: [Option<&str>; 70000] = [None; 70000];
fn main() {
    all!(1 2 3 4 5 6 7 8 9 15 16 17 31 33 1000);
    println!("{} {}", NOTHING.iter().filter(|n| n.is_none()).count(), NOTHING.len());
}
