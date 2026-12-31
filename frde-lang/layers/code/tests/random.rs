//! Random functions have to do on this processor what the interpreter of `ir` says: random [how many] [first seed].
use frde_base::{on_big_stack, start_names};
use frde_ir::*;
use random::*;
mod processor;
use processor::{same as did_the_same, Placed, Processor};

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
    let mut args = std::env::args().skip(1).map(|a| a.parse::<u64>().unwrap());
    let (n, first) = (args.next().unwrap_or(500), args.next().unwrap_or(1));
    let processor = Processor::new();
    a_sum_that_was_dropped_folds_nothing(processor);
    let (mut returned, mut stopped) = (0, 0);
    for seed in first..first + n {
        let mut d = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        (0..4).for_each(|_| { d.next(); });
        let (mut raw, mut fast): (Vec<&'static Func>, Vec<&'static Func>) = (vec![], vec![]);
        let (mut raw_settled, mut fast_settled) = (vec![], vec![]);
        processor.forget_all();
        for k in 0..1 + d.below(3) as u32 {
            let mut f = make(&mut d, k, true);
            sound(&f).unwrap_or_else(|e| panic!("seed {seed}: the test itself made something wrong: {e}\n{f}"));
            let mut g = frde_fast::optimise(f.clone(), &Others(&fast, 0));
            raw.push(Box::leak(Box::new(f.clone())));
            fast.push(Box::leak(Box::new(g.clone())));
            frde_fast::settle(&mut f, &Others(&raw, 0));
            frde_fast::settle_well(&mut g, &Others(&fast, 0));
            raw_settled.push(f);
            fast_settled.push(g);
            let on_the_processor: [Placed; 2] = [&raw_settled, &fast_settled].map(|all| processor.place(all)[k as usize]);
            for _ in 0..6 {
                let (args, same) = ([d.number(), d.number()], d.chance(30));
                // Each is compared with itself: whether `fast` is right is the question of its own test.
                for (all, placed) in [&raw, &fast].into_iter().zip(on_the_processor) {
                    let f = all[k as usize];
                    let want = try_out(all, f, args, same);
                    match &want.0 {
                        Err(Stop::TooManySteps) => continue,
                        Err(Stop::MadeWrong(why)) => panic!("seed {seed}: the test itself made something wrong: {why}\n{f}"),
                        Err(Stop::FailedCheck) => stopped += 1,
                        Ok(_) => returned += 1,
                    }
                    let to_and_from = [start_of_area(0), start_of_area(!same as usize)];
                    let is = processor.run(placed, [args[0], sign(args[1], T::I32), to_and_from[0], to_and_from[1]], &start_of_areas(args[0]));
                    assert!(did_the_same(&want, &is, SECOND), "seed {seed}, function {k} with {args:?}: {:?} became {:?} on the processor\n{f}", want.0, is.0);
                }
            }
        }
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
    println!("{returned} returned and {stopped} stopped on this processor, and so did {rows} loops through rows many at a time.");
    assert!(rows > n * 2 && returned > stopped && stopped > 0 || n < 100);
}
fn main() {
    start_names();
    on_big_stack(run);
}
