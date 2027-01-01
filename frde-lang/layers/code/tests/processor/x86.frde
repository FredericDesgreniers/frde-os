use super::*;
use std::arch::x86_syscall;

pub const KEPT_BY_WHOEVER_IS_CALLED: [R; 6] = [RBX, RBP, 12, 13, 14, 15];
pub fn map(at: i64, size: usize) {
    let (map, read_write_and_run, private_new_and_only_where_nothing_is) = (9, 7, 0x100022);
    // SAFETY: it's refused if something is there already.
    let got = unsafe { x86_syscall(map, at as u64, size as u64, read_write_and_run, private_new_and_only_where_nothing_is, !0, 0) };
    assert_eq!(got, at, "there is no memory for this test");
}
pub fn way_through_the_door() -> (Vec<u8>, usize) {
    let mut a = Asm::default();
    let door = 11;
    let field = |n: usize| M::at(door, n as i32 * 8);
    KEPT_BY_WHOEVER_IS_CALLED.iter().for_each(|r| a.push(*r));
    a.push(RAX);
    a.set(door, DOOR);
    a.store(8, field(STACK), RSP);
    KEPT_BY_WHOEVER_IS_CALLED.iter().for_each(|r| a.set(*r, *r as i64 * 1_000_003));
    (X..X + 16).for_each(|r| a.rr(0x66, false, &[0x0f, 0x76], r - X, r - X, false));
    [RDI, RSI, RDX, RCX].iter().zip(0..).for_each(|(r, n)| a.load_with_zeros_above(8, *r, field(ARGS + n)));
    let call_what_is_in = |a: &mut Asm, m: M| a.rm(0, false, &[0xff], 2, m, false, 0);
    call_what_is_in(&mut a, field(TO));
    a.set(door, DOOR);
    a.store_int(8, field(CAME_BACK), 1);
    a.store(8, field(RESULTS), RAX);
    a.store(8, field(RESULTS + 1), RDX);
    KEPT_BY_WHOEVER_IS_CALLED.iter().zip(0..).for_each(|(r, n)| a.store(8, field(KEPT + n), *r));
    let failed = a.code.len();
    a.set(door, DOOR);
    a.load_with_zeros_above(8, RSP, field(STACK));
    a.pop(RAX);
    KEPT_BY_WHOEVER_IS_CALLED.iter().rev().for_each(|r| a.pop(*r));
    a.b(0xc3);
    (a.code, failed)
}
pub fn fill(p: &Processor, place: usize, need: &Need, at: impl Fn(&Gid) -> usize) {
    let four: i32 = match need {
        Need::Near(g, off, CountedFrom::BytesAfterThese(after)) => (at(g) as i64 + *off as i64 - (place as i64 + 4 + *after as i64)) as i32,
        Need::WhereChecksFail { .. } => (p.failed as i64 - (place as i64 + 4)) as i32,
        Need::NumberOfACheck(n) => *n as i32,
        _ => unreachable!("nobody asked for {need:?}"),
    };
    p.write(place, &four.to_le_bytes());
}
pub fn may_be_written(_: &Processor) {}
pub fn may_run(_: &Processor) {}
