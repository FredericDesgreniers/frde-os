//! Random functions have to do as WebAssembly, and on this processor, what the interpreter of `ir` says: random file [how many] [first seed].
//! Writes a program of them to file.wasm, and what each has to do to file.txt, for `random.mjs`.
use frde_base::{on_big_stack, start_names};
use frde_ir::*;
use random::*;
use std::fmt::Write;
mod processor;
use processor::{same as did_the_same, Placed, Processor};

/// Reads what goes into this function from an address, and writes there what comes out.
fn door(g: Gid) -> Func {
    let mut f = Func::new();
    let at = f.add(Op::Param(0), T::I64);
    let mut all = vec![];
    let mut put = |f: &mut Func, op, t| { let v = f.add(op, t); all.push(v); v };
    let args = [(0, T::I64), (8, T::I32), (16, T::I64), (24, T::I64)].map(|(o, t)| put(&mut f, Op::Load(at, o), t)).to_vec();
    f.calls.push(Call { to: Callee::Global(g), args, rets: (T::I64, SECOND), abi: Abi::Own, never_returns: false, effect: EffectOnMemory::ALL, at: frde_base::Span(0) });
    let c = put(&mut f, Op::Call(0), T::I64);
    let d = put(&mut f, Op::SecondResult(c), SECOND);
    put(&mut f, Op::Store(at, 32, c), T::No);
    put(&mut f, Op::Store(at, 40, d), T::No);
    // Its own place on the stack is the same each time, if everyone gives back what they took.
    let s = f.slot(16, 8);
    let s = f.add(Op::Slot(s, 0), T::I64);
    put(&mut f, Op::Store(at, 48, s), T::No);
    f.blocks.push(Block { params: vec![at], all, end: End::Return(vec![]), cold: false });
    f
}
fn hex(all: &[Vec<u8>]) -> String {
    all.iter().flatten().map(|b| format!("{b:02x}")).collect()
}
fn a_sum_that_was_dropped_folds_nothing(processor: Processor) {
    let mut f = Func::new();
    f.rets = (T::I64, T::I32);
    let params: Vec<V> = [T::I64, T::I32, T::I64].into_iter().enumerate().map(|(n, t)| f.add(Op::Param(n as u32), t)).collect();
    let (three, mask) = (f.int(T::I32, 3), f.int(T::I32, 1024));
    let one = f.add(Op::Bin(Bin::Xor, params[1], mask), T::I32);
    let shifted = f.add(Op::Bin(Bin::Shl, one, three), T::I32);
    let _dropped = f.add(Op::Bin(Bin::Add, one, shifted), T::I32);
    let store = f.add(Op::Store(params[2], 4, shifted), T::No);
    let end = End::Return(vec![params[0], one]);
    f.blocks.push(Block { params, all: vec![one, shifted, store], end, cold: false });
    let (args, areas) = ([7, 5, start_of_area(0), 0], start_of_areas(1));
    let mut e = Eval { code: &|_| unreachable!(), areas: areas.clone(), steps_left: 100 };
    let want = (e.run(&f, &args[..3]), e.areas);
    processor.forget_all();
    let is = processor.run(processor.place(&[f])[0], args, &areas);
    assert!(did_the_same(&want, &is, T::I32), "{want:?} became {is:?}");
}
fn run() {
    let mut args = std::env::args().skip(1);
    let file = args.next().expect("the name of what is made");
    let mut args = args.map(|a| a.parse::<u64>().unwrap());
    let (n, first) = (args.next().unwrap_or(500), args.next().unwrap_or(1));
    let processor = Processor::new();
    a_sum_that_was_dropped_folds_nothing(processor);
    let (mut all, mut says): (Vec<Func>, String) = (vec![], String::new());
    for seed in first..first + n {
        let mut d = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        (0..4).for_each(|_| { d.next(); });
        // As they are, and made fast, because then there are other things in them.
        let (mut raw, mut fast): (Vec<&'static Func>, Vec<&'static Func>) = (vec![], vec![]);
        let start = all.len() as u32;
        let many = 1 + d.below(3) as u32;
        let (mut raw_settled, mut fast_settled) = (vec![], vec![]);
        processor.forget_all();
        for k in 0..many {
            let f = make(&mut d, k, true);
            sound(&f).unwrap_or_else(|e| panic!("seed {seed}: the test itself made something wrong: {e}\n{f}"));
            let mut g = frde_fast::optimise(f.clone(), &Others(&fast, 0));
            fast.push(Box::leak(Box::new(g.clone())));
            frde_fast::settle_well(&mut g, &Others(&fast, 0));
            raw.push(Box::leak(Box::new(f.clone())));
            let mut r = f.clone();
            frde_fast::settle(&mut r, &Others(&raw, 0));
            raw_settled.push(r);
            fast_settled.push(g.clone());
            let on_the_processor: [Placed; 2] = [&raw_settled, &fast_settled].map(|all| processor.place(all)[k as usize]);
            for (mut f, start) in [(f, start), (g, start + many * 2)] {
                f.calls.iter_mut().for_each(|c| if let Callee::Global(g) = &mut c.to { *g = start + *g * 2 });
                // They come in the order of their numbers, each with its door.
                all.push(f);
                all.push(door(start + k * 2));
            }
            for _ in 0..6 {
                let (args, same) = ([d.number(), d.number()], d.chance(30));
                // Each is compared with itself: whether `fast` is right is the question of its own test.
                for (all, start, placed) in [(&raw, start, on_the_processor[0]), (&fast, start + many * 2, on_the_processor[1])] {
                    let f = all[k as usize];
                    let (r, areas) = try_out(all, f, args, same);
                    if !matches!(r, Err(Stop::TooManySteps | Stop::MadeWrong(_))) {
                        let to_and_from = [start_of_area(0), start_of_area(!same as usize)];
                        let is = processor.run(placed, [args[0], sign(args[1], T::I32), to_and_from[0], to_and_from[1]], &start_of_areas(args[0]));
                        assert!(did_the_same(&(r.clone(), areas.clone()), &is, SECOND), "seed {seed}, function {k} with {args:?}: {r:?} became {:?} on the processor\n{f}", is.0);
                    }
                    let said = match r {
                        Err(Stop::TooManySteps) => continue,
                        Err(Stop::MadeWrong(why)) => panic!("seed {seed}: the test itself made something wrong: {why}\n{f}"),
                        Err(Stop::FailedCheck) => "stops - -".into(),
                        Ok(r) => format!("{} {} {}", r[0], cut(r[1], SECOND), hex(&areas)),
                    };
                    writeln!(says, "{seed} {} {} {} {} {} {said}", start + k * 2 + 1, args[0], cut(args[1], T::I32), same as u8, hex(&start_of_areas(args[0]))).unwrap();
                }
            }
        }
        // Those that are fast are behind all others of this seed.
        let mine = all.split_off(start as usize);
        let (mut a, mut b) = (vec![], vec![]);
        for (i, f) in mine.into_iter().enumerate() {
            if i % 4 < 2 { a.push(f) } else { b.push(f) }
        }
        all.extend(a.into_iter().chain(b));
    }
    let rows = std::cell::Cell::new(0);
    (first * 16..(first + n) * 16).map(|seed| loop_through_rows(seed, |f| {
        let mut f = f.clone();
        frde_fast::settle_well(&mut f, &Others(&[], 0));
        let mut many = f.clone();
        frde_fast::many_at_a_time(&mut many);
        rows.set(rows.get() + many.all.iter().any(|i| i.t.is_many()) as u64);
        processor.forget_all();
        let placed = processor.place(&[f.clone()])[0];
        Some(Box::new(move |args, areas| {
            let (r, areas) = processor.run(placed, args, areas);
            (r.map(|r| [r[0], sign(r[1], f.rets.1)]), areas)
        }))
    })).for_each(drop);
    let rows = rows.get();
    println!("On this processor, all of that did the same, and {rows} loops through rows many at a time.");
    assert!(rows > n * 2 || n < 100);
    std::fs::write(format!("{file}.wasm"), frde::wasm::program_of_only_these(all)).unwrap();
    std::fs::write(format!("{file}.txt"), says).unwrap();
}
fn main() {
    start_names();
    on_big_stack(run);
}
