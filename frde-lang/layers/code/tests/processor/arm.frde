use super::*;
use frde_code::arm;

pub const KEPT_BY_WHOEVER_IS_CALLED: [u32; 10] = [19, 20, 21, 22, 23, 24, 25, 26, 27, 28];
const SP: u32 = 31;
const BYTES_KEPT: u32 = 96;
const READ_AND_WRITE: i32 = 3;
const READ_AND_RUN: i32 = 5;
extern "C" {
    fn mmap(at: u64, size: usize, may: i32, how: i32, file: i32, from: i64) -> i64;
    fn mprotect(at: u64, size: usize, may: i32) -> i32;
    fn sys_icache_invalidate(at: u64, size: usize);
}

pub fn map(at: i64, size: usize) {
    let (private_and_new, only_there) = (0x1002, 0x10);
    // SAFETY: nobody else is at these addresses, which is why they were chosen.
    let got = unsafe { mmap(at as u64, size, READ_AND_WRITE, private_and_new | only_there, -1, 0) };
    assert_eq!(got, at, "there is no memory for this test");
}
pub fn way_through_the_door() -> (Vec<u8>, usize) {
    let mut code: Vec<u32> = vec![];
    let door = 9;
    let set_door = 0xd2c00000 | (DOOR >> 32) as u32 * 32 | door;
    let field = |n: usize, r: u32| (n as u32) << 10 | door << 5 | r;
    let (load, store) = (0xf9400000, 0xf9000000);
    let pairs = |how: u32| (19..30).step_by(2).enumerate().map(move |(n, r)| how | (n as u32 * 2) << 15 | (r + 1) << 10 | SP << 5 | r);
    code.push(0xd10003ff | BYTES_KEPT << 10);
    code.extend(pairs(0xa9000000));
    code.extend([set_door, 0x910003e0 | 10, store | field(STACK, 10)]);
    for r in KEPT_BY_WHOEVER_IS_CALLED {
        let n = r * 1_000_003;
        code.extend([0xd2800000 | (n & 0xffff) << 5 | r, 0xf2a00000 | (n >> 16) << 5 | r]);
    }
    code.extend((0..4).map(|n| load | field(ARGS + n, n as u32)));
    code.extend([load | field(TO, 17), 0xd63f0000 | 17 << 5]);
    code.extend([set_door, 0xd2800020 | 10, store | field(CAME_BACK, 10), store | field(RESULTS, 0), store | field(RESULTS + 1, 1)]);
    code.extend(KEPT_BY_WHOEVER_IS_CALLED.iter().zip(0..).map(|(r, n)| store | field(KEPT + n, *r)));
    let failed = code.len() * 4;
    code.extend([set_door, load | field(STACK, 10), 0x9100001f | 10 << 5]);
    code.extend(pairs(0xa9400000));
    code.extend([0x910003ff | BYTES_KEPT << 10, 0xd65f03c0]);
    (code.iter().flat_map(|i| i.to_le_bytes()).collect(), failed)
}
pub fn fill(p: &Processor, place: usize, need: &Need, at: impl Fn(&Gid) -> usize) {
    // SAFETY: that's what `new` asked for, and nothing there runs now.
    let all = unsafe { std::slice::from_raw_parts_mut(p.code as *mut u8, ROOM_FOR_CODE) };
    let (place, from_here) = ((place - p.code) as u64, |to: usize| (to - p.code) as u64);
    match need {
        Need::Near(g, off, CountedFrom::JumpOnArm) => arm::put_jump(all, place, from_here(at(g)) + *off as u64),
        Need::Near(g, off, CountedFrom::PageAndPlaceOnArm) => arm::put_page_and_place(all, place, from_here(at(g)) + *off as u64),
        Need::WhereChecksFail { .. } => arm::put_jump(all, place, from_here(p.failed)),
        Need::NumberOfACheck(n) => arm::put_number(all, place, *n),
        _ => unreachable!("nobody asked for {need:?}"),
    }
}
// WHY: a Mac never lets the same memory be written and run.
thread_local! { static CAN_RUN: Cell<bool> = const { Cell::new(false) }; }
fn now(p: &Processor, can_run: bool) {
    if CAN_RUN.replace(can_run) == can_run { return }
    // SAFETY: nothing there runs now.
    unsafe {
        assert_eq!(mprotect(p.code as u64, ROOM_FOR_CODE, if can_run { READ_AND_RUN } else { READ_AND_WRITE }), 0);
        if can_run { sys_icache_invalidate(p.code as u64, FREE_FROM.get() - p.code); }
    }
}
pub fn may_be_written(p: &Processor) { now(p, false) }
pub fn may_run(p: &Processor) { now(p, true) }
