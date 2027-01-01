struct Machine {
    steps: Vec<extern "C" fn(&mut Machine, u64) -> u64>,
    made: [u64; 3],
}
extern "C" fn add(m: &mut Machine, n: u64) -> u64 {
    m.made[0] += n;
    m.made[0]
}
extern "C" fn mix(m: &mut Machine, n: u64) -> u64 {
    m.made[1] = m.made[1].rotate_left(5) ^ n;
    m.made[1]
}
#[inline(never)]
fn step(m: &mut Machine, which: u32, with: u64) -> u64 {
    let f = m.steps[which as usize];
    f(m, with << 32 | which as u64)
}
#[inline(never)]
fn step_at_the_end(m: &mut Machine, which: u32) -> u64 {
    let f = m.steps[which as usize];
    f(m, (which as u64) << 32)
}
fn main() {
    let mut m = Machine { steps: vec![add, mix], made: [0, 1, 0] };
    let sum = (0..10).fold(0, |sum: u64, k| sum.wrapping_add(step(&mut m, k % 2, k as u64)));
    println!("{sum} {} {:?}", step_at_the_end(&mut m, 1), m.made);
}
