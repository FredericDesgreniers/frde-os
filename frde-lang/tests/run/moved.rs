#[derive(Clone, Copy, PartialEq, Debug)]
struct Big {
    all: [u64; 20],
    n: usize,
}
#[inline(never)]
fn filled(from: u64) -> Big {
    let mut b = Big { all: [0; 20], n: 0 };
    for k in 0..20 {
        b.all[k] = from.wrapping_mul(k as u64 + 1);
        b.n += (b.all[k] & 1) as usize;
    }
    b
}
#[inline(never)]
fn turned(b: &Big) -> Big {
    let mut r = *b;
    for k in 0..20 {
        r.all[k] = b.all[19 - k];
    }
    r
}
#[inline(never)]
fn filled_if_even(from: u64) -> Option<Big> {
    let b = filled(from);
    if b.n > 0 { None } else { Some(b) }
}
fn the_result_goes_where_its_own_source_is() {
    let mut b = filled(3);
    let was = b;
    b = turned(&b);
    println!("{} {} {}", b.all[0], b.all[19], b == was);
    b = turned(&b);
    println!("{}", b == was);
}
fn what_was_moved_can_be_written_again() {
    let mut a = filled(5);
    let b = a;
    for k in 0..20 {
        a.all[k] += b.all[(k + 1) % 20];
    }
    println!("{} {}", a.all.iter().sum::<u64>(), b.all.iter().sum::<u64>());
    let all: Vec<Big> = (0..4).map(filled).collect();
    println!("{:?}", all.iter().map(|b| b.n).collect::<Vec<_>>());
    println!("{:?} {:?}", filled_if_even(4).map(|b| b.all[2]), filled_if_even(7).map(|b| b.all[2]));
}
#[inline(never)]
fn is_even(n: u64, seen: &mut u64) -> bool {
    *seen = seen.wrapping_mul(31).wrapping_add(n);
    if n == 0 { true } else { is_odd(n - 1, seen) }
}
#[inline(never)]
fn is_odd(n: u64, seen: &mut u64) -> bool {
    *seen ^= n;
    if n == 0 { false } else { is_even(n - 1, seen) }
}
#[inline(never)]
fn only_sometimes_needs_room(n: u64) -> u64 {
    if n < 10 {
        return n * 3;
    }
    let b = filled(n);
    turned(&b).all[(n % 20) as usize] + b.all[1]
}
fn with_a_few_calls_each(times: usize) -> u64 {
    let mut sum = 0;
    for k in 0..times {
        sum = only_sometimes_needs_room(k as u64 * 3) ^ (sum << 1);
    }
    sum
}
fn main() {
    the_result_goes_where_its_own_source_is();
    what_was_moved_can_be_written_again();
    let mut seen = 1;
    println!("{} {}", is_even(10_001, &mut seen), seen);
    let more_than_the_stack_has_room_for = if cfg!(target_arch = "wasm32") { 10_000 } else { 3_000_000 };
    println!("{}", is_even(more_than_the_stack_has_room_for, &mut seen));
    println!("{:?}", [0, 1, 4, 7, 8, 9, 33].map(with_a_few_calls_each));
}
