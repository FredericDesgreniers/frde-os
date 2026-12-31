use frde_base::Span;
use frde_ir::*;

const IF: B = 0;
const THEN: B = 1;
const ELSE: B = 2;
const RETURN: B = 3;
fn if_else_that_is_right() -> Func {
    let mut f = Func::new();
    let mut block = |params: &[(u32, T)], all: &[(Op, T)], end: End| {
        let params = params.iter().map(|(n, t)| f.add(Op::Param(*n), *t)).collect();
        let all = all.iter().map(|(op, t)| f.add(*op, *t)).collect();
        f.blocks.push(Block { params, all, end, cold: false });
    };
    let to = |b: B, args: &[V]| To { b, args: args.to_vec() };
    block(&[(0, T::I64), (1, T::I64)], &[(Op::Cmp(Cc::LtU, 0, 1), T::I8)], End::If(2, to(THEN, &[]), to(ELSE, &[])));
    block(&[], &[(Op::Bin(Bin::Add, 0, 1), T::I64)], End::Goto(to(RETURN, &[3])));
    block(&[], &[(Op::Bin(Bin::Sub, 0, 1), T::I64)], End::Goto(to(RETURN, &[4])));
    block(&[(0, T::I64)], &[(Op::StopUnlessLess(5, 0, Span(0)), T::No)], End::Return(vec![5]));
    f
}
fn main() {
    every_broken_function_is_refused();
    every_function_comes_back_as_it_was_written();
    sums_are_as_published();
    no_round_of_a_sum_forgets_anything();
}
fn every_broken_function_is_refused() {
    assert_eq!(sound(&if_else_that_is_right()), Ok(()));
    let refused = |why: &str, change: &dyn Fn(&mut Func)| {
        let mut f = if_else_that_is_right();
        change(&mut f);
        let said = sound(&f);
        assert!(said.as_ref().is_err_and(|e| e.contains(why)), "{why}: {said:?}\n{f}");
    };
    refused("is there twice", &|f| f.blocks[1].all.push(2));
    refused("is there twice", &|f| f.blocks[1].all.push(3));
    refused("isn't parameter", &|f| f.blocks[0].params.swap(0, 1));
    refused("isn't parameter", &|f| f.all[5].op = Op::Int(1));
    let (before_it_is_made, by_itself, not_on_all_ways_there) = ("isn't known", "isn't known", "isn't known");
    refused(before_it_is_made, &|f| f.blocks[0].all.insert(0, { f.all.push(Ins { op: Op::Un(Un::Not, 2), t: T::I8, of: SaidOfNumber::NOTHING }); 7 }));
    refused(by_itself, &|f| f.all[3].op = Op::Bin(Bin::Add, 3, 1));
    refused(not_on_all_ways_there, &|f| f.all[4].op = Op::Bin(Bin::Sub, 3, 1));
    refused(not_on_all_ways_there, &|f| f.blocks[3].end = End::Return(vec![3]));
    refused(not_on_all_ways_there, &|f| f.blocks[1].end = End::Goto(To { b: 3, args: vec![4] }));
    let taken_out_but_still_used = "isn't known";
    refused(taken_out_but_still_used, &|f| f.blocks[1].all.clear());
    refused("the wrong things", &|f| f.blocks[1].end = End::Goto(To::new(3)));
    refused("the wrong things", &|f| f.blocks[1].end = End::Goto(To { b: 3, args: vec![3, 0] }));
    refused("the wrong things", &|f| f.blocks[1].end = End::Goto(To { b: 3, args: vec![2] }));
    refused("has no sign", &|f| {
        f.blocks[0].params.iter().for_each(|p| f.all[*p as usize].t = T::F64);
        f.blocks[1].end = End::Never;
        f.blocks[2].end = End::Never;
    });
}

fn sums_are_as_published() {
    let all: Vec<u8> = (0..16).collect();
    for (n, right) in [(0, "a3817f04ba25a8e66df67214c7550293"), (1, "da87c1d86b99af44347659119b22fc45"), (2, "8177228da4a45dc7fca38bdef60affe4"), (3, "9c70b60c5267a94e5f33b6b02985ed51"), (16, "6ee2a4ca67b054bbfd3315bf85230577")] {
        assert_eq!(sum(&all[..n]).to_le_bytes().iter().map(|b| format!("{b:02x}")).collect::<String>(), right, "of {n} bytes");
    }
}
fn no_round_of_a_sum_forgets_anything() {
    let undo = |[a, b, c, d]: [u64; 4]| {
        let c = c.rotate_right(32);
        let (b, d) = ((b ^ c).rotate_right(17), (d ^ a).rotate_right(21));
        let (a, c) = (a.wrapping_sub(d).rotate_right(32), c.wrapping_sub(b));
        let (b, d) = ((b ^ a).rotate_right(13), (d ^ c).rotate_right(16));
        [a.wrapping_sub(b), b, c.wrapping_sub(d), d]
    };
    let mut l = vec![0, 1, !0, 1 << 23, 1 << 41, 1 << 63, 0xe7037ed1a0b428db, 0x8ebc6af09c88c6e3, 0x8ebc68f09c88c6e3, 0xe7037ed1a03428db];
    (0..30).for_each(|i| l.push(sum(&[i]) as u64));
    for i in 0..l.len().pow(3) {
        let v = [l[i % l.len()], l[i / l.len() % l.len()], l[i / l.len().pow(2)], l[i * 7 % l.len()]];
        assert_eq!(undo(siphash_round(v)), v);
        assert_eq!(siphash_round(undo(v)), v);
    }
}

struct NameIsTwiceTheNumber {
    higher_now_by: u32,
}
const HAS_NO_NAME: Gid = 1000;
const GONE_LATER: Gid = 7;
const AT_FIRST: NameIsTwiceTheNumber = NameIsTwiceTheNumber { higher_now_by: 0 };
const LATER: NameIsTwiceTheNumber = NameIsTwiceTheNumber { higher_now_by: 1 };
impl LastingNames for NameIsTwiceTheNumber {
    fn thing(&self, g: Gid) -> Option<u64> {
        (g < HAS_NO_NAME).then_some(g as u64 * 2)
    }
    fn said(&self, o: SaidOfNumber) -> Option<u64> {
        Some(o.n() as u64 * 2)
    }
    fn place_near(&self, s: Span) -> (u64, u32) {
        (s.0 as u64 / 100 * 2, s.0 % 100)
    }
}
impl NumbersOfNow for NameIsTwiceTheNumber {
    fn thing(&self, n: u64) -> Option<Gid> {
        (n != GONE_LATER as u64 * 2 || self.higher_now_by == 0).then_some(n as Gid / 2 + self.higher_now_by)
    }
    fn said(&self, n: u64) -> Option<SaidOfNumber> {
        (n < 1 << 20).then(|| SaidOfNumber::new(n as u32 / 2 + self.higher_now_by))
    }
    fn place(&self, n: u64) -> Option<Span> {
        (n < 1 << 30).then(|| Span(n as u32 / 2 * 100 + self.higher_now_by))
    }
}
struct NameIsThreeTimesTheNumber;
impl LastingNames for NameIsThreeTimesTheNumber {
    fn thing(&self, g: Gid) -> Option<u64> {
        Some(g as u64 * 3)
    }
    fn said(&self, o: SaidOfNumber) -> Option<u64> {
        Some(o.n() as u64 * 3)
    }
    fn place_near(&self, s: Span) -> (u64, u32) {
        (s.0 as u64 / 100 * 3, s.0 % 100)
    }
}
fn back(b: &[u8], by: &NameIsTwiceTheNumber) -> Option<Func> {
    let mut from = In(b);
    let out = Outside::read_before_the_function(&mut from, by)?;
    read_after_outside(from, &out)
}
// WHY: a new sort of anything doesn't compile in `bytes.rs` until it has a place there, but nothing says that it's missing here.
fn every_function_comes_back_as_it_was_written() {
    let bins = [Bin::Add, Bin::Sub, Bin::Mul, Bin::DivS, Bin::DivU, Bin::RemS, Bin::RemU, Bin::And, Bin::Or, Bin::Xor, Bin::Shl, Bin::ShrS, Bin::ShrU, Bin::Rol, Bin::HighU, Bin::HighS, Bin::MinOrSecond, Bin::MaxOrSecond, Bin::LeastU, Bin::MostU, Bin::LeastS, Bin::MostS, Bin::MulHalvesU, Bin::MulHalvesS, Bin::AllOnesIfSame, Bin::AllOnesIfMoreS];
    let mut ops = vec![
        Op::Int(0), Op::Int(-1), Op::Int(i64::MIN), Op::Int(i64::MAX), Op::Int(64), Op::Undef, Op::Global(7, -8), Op::Global(999, i32::MAX), Op::Slot(3, i32::MIN), Op::Param(200), Op::Select(1, 2, 3),
        Op::CheckedBin(Bin::Add, true, 1, 2, Span(12345)), Op::CheckedBin(Bin::Mul, false, 1, 2, Span(0)), Op::Overflows(Bin::Sub, true, 4, 5), Op::StopIf(6, CANNOT_FAIL, Span(99)), Op::StopUnlessLess(7, 8, Span(1 << 31)), Op::Load(9, -1), Op::Store(10, 300, 11), Op::VolatileLoad(12),
        Op::VolatileStore(13, 14), Op::CopyApartOrSame(15, 16, u32::MAX), Op::CopyOverlapping(17, 18, 19), Op::Fill(20, 21, 22), Op::Compare(23, 24, 25), Op::Fence, Op::Call(1), Op::SecondResult(26), Op::HideWhatIsKnown(27), Op::SlotDone(28), Op::Note(SaidOfNumber::new(5), 29), Op::Gone,
        Op::SpecialThatStays(X86SameAllThroughAFunction::FirstWordOfThisThread),
    ];
    ops.extend(bins.map(|b| Op::Bin(b, 1, 1 << 20)));
    ops.extend([Un::Neg, Un::Not, Un::Leading, Un::Trailing, Un::Ones, Un::Swap, Un::Sqrt, Un::Round(0), Un::Round(3)].map(|u| Op::Un(u, 2)));
    ops.extend([Conv::ZeroExtend, Conv::SignExtend, Conv::Cut, Conv::SignedToFloat, Conv::FloatToSigned, Conv::FloatToFloat, Conv::SameBits, Conv::InEach].map(|c| Op::Conv(c, 3)));
    ops.extend([Cc::Eq, Cc::Ne, Cc::LtS, Cc::LeS, Cc::GtS, Cc::GeS, Cc::LtU, Cc::LeU, Cc::GtU, Cc::GeU].map(|c| Op::Cmp(c, 4, 5)));
    ops.extend([At::Load, At::Store, At::Swap, At::Add, At::Cas].map(|a| Op::Atomic(a, 6, 7, 8)));
    ops.extend(
        [
            X86::Trap, X86::Pause, X86::Rdtsc, X86::In(T::I8), X86::Out(T::I32), X86::Cli, X86::Sti, X86::Hlt, X86::StiHlt, X86::Flags, X86::ReadCr(3), X86::WriteCr(4), X86::Rdmsr, X86::Wrmsr, X86::Lgdt, X86::Lidt, X86::Ltr, X86::Invlpg,
            X86::Wbinvd, X86::Cpuid, X86::Rdrand, X86::Enter, X86::Switch, X86::Outer, X86::Syscall, X86::Clone, X86::RepMovs, X86::RepStos, X86::WhichOf16AreSame, X86::Are64Same, X86::AnyHighBitOf64, X86::GrowWebMemory,
        ]
        .map(|x| Op::Special(x, 1)),
    );
    let ts = [T::I8, T::I16, T::I32, T::I64, T::F32, T::F64, T::SixteenTimes8, T::EightTimes16, T::FourTimes32, T::TwoTimes64, T::FourTimesF32, T::TwoTimesF64, T::No];
    let to = |b: B, args: &[V]| To { b, args: args.to_vec() };
    let call = |to: Callee, abi: Abi| Call { to, args: vec![1, 2, 3], rets: (T::I64, T::No), abi, never_returns: abi == Abi::C, effect: EffectOnMemory { keeps_args: 5, writes_behind_args: !0, writes_elsewhere: true, said_to_be_rare: false }, at: Span(1234) };
    let mut f = Func::new();
    f.all = ops.iter().enumerate().map(|(i, op)| Ins { op: *op, t: ts[i % ts.len()], of: if i % 3 == 0 { SaidOfNumber::new(i as u32) } else { SaidOfNumber::NOTHING } }).collect();
    f.blocks = [
        End::Goto(to(1, &[1, 2])), End::If(3, to(1, &[]), to(2, &[4])), End::Switch(5, vec![(-9, to(3, &[6])), (i64::MAX, to(4, &[]))], to(0, &[7])), End::Return(vec![8, 9]), End::Never,
    ]
    .into_iter()
    .enumerate()
    .map(|(i, end)| Block { params: vec![i as V; i], all: (0..ops.len() as V).collect(), end, cold: i % 2 == 0 })
    .collect();
    f.calls = vec![call(Callee::Global(3), Abi::Own), call(Callee::Ptr(4), Abi::C), call(Callee::Global(5), Abi::Efi), call(Callee::Global(3), Abi::Interrupt)];
    f.args_of_special = vec![vec![], vec![1, 2, 300]];
    f.slots = vec![Slot { size: 1 << 30, align: 64, used_bytes: 1 << 100 | 5 }, Slot { size: 0, align: 1, used_bytes: !0 }];
    (f.rets, f.address_params, f.params_nobody_else_uses, f.params_nobody_writes) = ((T::F64, T::I8), 1, 1 << 63, 0);
    let mut most = 0;
    for (i, inline) in [Inline::May, Inline::Want, Inline::Always, Inline::Never].into_iter().enumerate() {
        (f.inline, f.never_returns, f.has_contract_or_proof, f.has_error_code, f.first_param_is_empty_room_for_the_result) = (inline, i & 1 != 0, i & 2 != 0, i == 3, i == 1);
        f.effect = EffectOnMemory { keeps_args: i as u64, writes_behind_args: 0, writes_elsewhere: i & 1 != 0, said_to_be_rare: i & 2 != 0 };
        let all_ints_are_there = i < 3;
        f.ints = f.all.iter().enumerate().filter_map(|(v, x)| if let (Op::Int(n), true) = (x.op, all_ints_are_there || v > 1) { Some(((x.t, n), v as V)) } else { None }).collect();
        let b = write(&f, &AT_FIRST).expect("everything has a name");
        let g = back(&b, &AT_FIRST).expect("it's all there");
        let text = |f: &Func| {
            let Func { all, blocks, calls, args_of_special, slots, rets, abi, inline, never_returns, has_contract_or_proof, has_error_code, first_param_is_empty_room_for_the_result, address_params, params_nobody_else_uses, params_nobody_writes, effect, ints: _ } = f;
            let flags = (abi, inline, never_returns, has_contract_or_proof, has_error_code, first_param_is_empty_room_for_the_result);
            (format!("{all:?}{calls:?}{args_of_special:?}{slots:?}{rets:?}"), format!("{blocks:?}{flags:?}{:?}", (address_params, params_nobody_else_uses, params_nobody_writes, effect)))
        };
        assert_eq!(text(&f), text(&g));
        assert_eq!(f.ints, g.ints);
        let renamed = with_other_names(&b, &AT_FIRST, &NameIsThreeTimesTheNumber).expect("everything has another name");
        let written_by_those_names = write(&f, &NameIsThreeTimesTheNumber).expect("everything has a name");
        assert!(renamed.from_there_to_each_place.iter().all(|by| *by == 0), "each place here is named by a hundred");
        assert_eq!(renamed.if_places_have_names_themselves(), Some(written_by_those_names));
        assert!(with_other_names(&b, &LATER, &NameIsThreeTimesTheNumber).is_none(), "one of them has no name any more");
        let later = back(&b, &LATER);
        assert!(later.is_none(), "one of them has no name any more");
        assert!((0..b.len()).all(|n| back(&b[..n], &AT_FIRST).is_none()), "its end is missing");
        assert!(back(&[&b[..], &[0]].concat(), &AT_FIRST).is_none(), "something is behind it");
        for i in 0..b.len() {
            for n in [0, 1, 0x7f, 0xff] {
                let mut b = b.clone();
                b[i] = n;
                most = most.max(back(&b, &AT_FIRST).map_or(0, |f| f.all.len()));
            }
        }
    }
    assert!(most <= f.all.len());
    f.all.retain(|x| !matches!(x.op, Op::Global(GONE_LATER, _)));
    f.ints.clear();
    let g = back(&write(&f, &AT_FIRST).unwrap(), &LATER).unwrap();
    assert!(g.all.iter().zip(&f.all).all(|(a, b)| matches!((a.op, b.op), (Op::Global(a, x), Op::Global(b, y)) if a == b + 1 && x == y) || !matches!(b.op, Op::Global(..))));
    assert!(matches!((g.calls[0].to, g.calls[0].at), (Callee::Global(4), Span(1235))));
    f.all[0].op = Op::Global(HAS_NO_NAME, 0);
    assert!(write(&f, &AT_FIRST).is_none());
}
