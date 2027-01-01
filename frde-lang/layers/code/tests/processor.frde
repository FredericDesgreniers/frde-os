use frde_code::{asm::*, emit::emit, Outer, OUTER};
use frde_ir::*;
use random::*;
use std::{arch::x86_syscall, cell::{Cell, RefCell}};

const FIRST_NUMBER_FOR_CONSTANTS: Gid = 1 << 20;
thread_local! {
    static CONSTANTS: RefCell<Vec<Blob>> = const { RefCell::new(vec![]) };
    static FREE_FROM: Cell<usize> = const { Cell::new(0) };
}
fn constant(b: Blob) -> Gid {
    CONSTANTS.with_borrow_mut(|all| { all.push(b); FIRST_NUMBER_FOR_CONSTANTS + all.len() as Gid - 1 })
}

const DOOR: i64 = 3 << 32;
const ROOM_FOR_CODE: usize = 1 << 24;
const KEPT_BY_WHOEVER_IS_CALLED: [R; 6] = [RBX, RBP, 12, 13, 14, 15];
const ARGS: usize = 0;
const TO: usize = 4;
const STACK: usize = 5;
const CAME_BACK: usize = 6;
const RESULTS: usize = 7;
const KEPT: usize = 9;
type Door = [i64; KEPT + 6];

fn map(at: i64, size: usize) {
    let (map, read_write_and_run, private_new_and_only_where_nothing_is) = (9, 7, 0x100022);
    // SAFETY: it's refused if something is there already.
    let got = unsafe { x86_syscall(map, at as u64, size as u64, read_write_and_run, private_new_and_only_where_nothing_is, !0, 0) };
    assert_eq!(got, at, "there is no memory for this test");
}
fn way_through_the_door() -> (Vec<u8>, usize) {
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

#[derive(Clone, Copy)]
pub struct Processor { code: usize, failed: usize }
#[derive(Clone, Copy)]
pub struct Placed(usize);
impl Processor {
    pub fn new() -> Processor {
        let _ = OUTER.set(Outer { is_outside_of_the_program: |_| false, tells_the_line_that_it_is_given_last: |_| false, number_for_bytes_that_never_change: constant });
        [start_of_area(0), start_of_area(1), DOOR].iter().for_each(|at| map(*at, 4096));
        let code = 4 << 32;
        map(code, ROOM_FOR_CODE);
        let (way, failed) = way_through_the_door();
        let me = Processor { code: code as usize, failed: code as usize + failed };
        me.write(me.code, &way);
        me.forget_all();
        me
    }
    fn write(&self, at: usize, bytes: &[u8]) {
        assert!(at >= self.code && at + bytes.len() <= self.code + ROOM_FOR_CODE, "all of it has room");
        // SAFETY: that's within what `new` asked for, and nothing there runs now.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len()) }
    }
    pub fn forget_all(&self) {
        FREE_FROM.set(self.code + 4096);
    }
    pub fn place(&self, all: &[Func]) -> Vec<Placed> {
        let mut next = FREE_FROM.get();
        let mut put = |bytes: &[u8]| {
            let at = next;
            self.write(at, bytes);
            next = (at + bytes.len()).next_multiple_of(16);
            at
        };
        let codes: Vec<_> = all.iter().enumerate().map(|(k, f)| emit(f.clone(), k as Gid)).collect();
        let at: Vec<usize> = codes.iter().map(|c| put(&c.bytes)).collect();
        let constants: Vec<usize> = CONSTANTS.with_borrow_mut(std::mem::take).iter().map(|b| put(&b.bytes)).collect();
        for (c, at_code) in codes.iter().zip(&at) {
            for (o, need) in &c.needs {
                let place = at_code + *o as usize;
                let four: i32 = match need {
                    Need::Near(g, off, CountedFrom::BytesAfterThese(after)) => {
                        let to = g.checked_sub(FIRST_NUMBER_FOR_CONSTANTS).map_or_else(|| at[*g as usize], |n| constants[n as usize]);
                        (to as i64 + *off as i64 - (place as i64 + 4 + *after as i64)) as i32
                    }
                    Need::WhereChecksFail { .. } => (self.failed as i64 - (place as i64 + 4)) as i32,
                    Need::NumberOfACheck(n) => *n as i32,
                    _ => unreachable!("nobody asked for {need:?}"),
                };
                self.write(place, &four.to_le_bytes());
            }
        }
        FREE_FROM.set(next);
        at.into_iter().map(Placed).collect()
    }
    pub fn run(&self, f: Placed, args: [i64; 4], areas: &[Vec<u8>]) -> Said {
        let door = DOOR as *mut Door;
        // SAFETY: `new` made the areas and the door, `place` made what is called, and the interpreter already saw that it stays within the areas.
        unsafe {
            areas.iter().zip(0..).for_each(|(a, k)| std::ptr::copy_nonoverlapping(a.as_ptr(), start_of_area(k) as *mut u8, a.len()));
            let mut before: Door = [0; KEPT + 6];
            before[..4].copy_from_slice(&args);
            before[TO] = f.0 as i64;
            door.write(before);
            std::mem::transmute::<usize, fn()>(self.code)();
            let door = door.read();
            let areas = areas.iter().zip(0..).map(|(a, k)| std::slice::from_raw_parts(start_of_area(k) as *const u8, a.len()).to_vec()).collect();
            if door[CAME_BACK] == 0 {
                return (Err(Stop::FailedCheck), areas);
            }
            assert_eq!(door[KEPT..], KEPT_BY_WHOEVER_IS_CALLED.map(|r| r as i64 * 1_000_003), "it gives back what isn't its own");
            (Ok([door[RESULTS], door[RESULTS + 1]]), areas)
        }
    }
}
pub fn same(want: &Said, is: &Said, second: T) -> bool {
    match (&want.0, &is.0) {
        (Ok(a), Ok(b)) => a[0] == b[0] && cut(a[1], second) == cut(b[1], second) && want.1 == is.1,
        (a, b) => a == b,
    }
}
