use frde_code::{asm::*, emit::emit, Outer, OUTER};
use frde_ir::*;
use random::*;
use std::cell::{Cell, RefCell};
#[cfg(target_arch = "aarch64")]
mod arm;
#[cfg(target_arch = "aarch64")]
use arm::*;
#[cfg(target_arch = "x86_64")]
mod x86;
#[cfg(target_arch = "x86_64")]
use x86::*;

const FIRST_NUMBER_FOR_CONSTANTS: Gid = 1 << 20;
thread_local! {
    static CONSTANTS: RefCell<Vec<Blob>> = const { RefCell::new(vec![]) };
    static FREE_FROM: Cell<usize> = const { Cell::new(0) };
}
fn constant(b: Blob) -> Gid {
    CONSTANTS.with_borrow_mut(|all| { all.push(b); FIRST_NUMBER_FOR_CONSTANTS + all.len() as Gid - 1 })
}

const DOOR: i64 = start_of_area(2);
const ROOM_FOR_CODE: usize = 1 << 24;
const ARGS: usize = 0;
const TO: usize = 4;
const STACK: usize = 5;
const CAME_BACK: usize = 6;
const RESULTS: usize = 7;
const KEPT: usize = 9;
type Door = [i64; KEPT + KEPT_BY_WHOEVER_IS_CALLED.len()];

#[derive(Clone, Copy)]
pub struct Processor { code: usize, failed: usize }
#[derive(Clone, Copy)]
pub struct Placed(usize);
impl Processor {
    pub fn new() -> Processor {
        frde_code::FOR_ARM.store(cfg!(target_arch = "aarch64"), std::sync::atomic::Ordering::Relaxed);
        let _ = OUTER.set(Outer { is_outside_of_the_program: |_| false, tells_the_line_that_it_is_given_last: |_| false, number_for_bytes_that_never_change: constant });
        [start_of_area(0), start_of_area(1), DOOR].iter().for_each(|at| map(*at, 4096));
        let code = start_of_area(3);
        map(code, ROOM_FOR_CODE);
        let (way, failed) = way_through_the_door();
        let me = Processor { code: code as usize, failed: code as usize + failed };
        me.write(me.code, &way);
        me.forget_all();
        me
    }
    fn write(&self, at: usize, bytes: &[u8]) {
        assert!(at >= self.code && at + bytes.len() <= self.code + ROOM_FOR_CODE, "all of it has room");
        may_be_written(self);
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
                let at_number = |g: &Gid| g.checked_sub(FIRST_NUMBER_FOR_CONSTANTS).map_or_else(|| at[*g as usize], |n| constants[n as usize]);
                fill(self, place, need, at_number);
            }
        }
        FREE_FROM.set(next);
        at.into_iter().map(Placed).collect()
    }
    pub fn run(&self, f: Placed, args: [i64; 4], areas: &[Vec<u8>]) -> Said {
        let door = DOOR as *mut Door;
        may_run(self);
        // SAFETY: `new` made the areas and the door, `place` made what is called, and the interpreter already saw that it stays within the areas.
        unsafe {
            areas.iter().zip(0..).for_each(|(a, k)| std::ptr::copy_nonoverlapping(a.as_ptr(), start_of_area(k) as *mut u8, a.len()));
            let mut before: Door = [0; KEPT + KEPT_BY_WHOEVER_IS_CALLED.len()];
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
