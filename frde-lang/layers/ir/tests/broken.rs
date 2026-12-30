//! Functions that are broken in every way that `sound` is there for. Each has to be refused, and for that reason.
//! And one with everything in it that there is, which has to come back as it was after it was written as bytes.
use frde_base::Span;
use frde_ir::*;

/// `if x < y { goto 1 } else { goto 2 }`, and both go to 3 with a number, which returns it. That's fine as it is.
fn right() -> Func {
    let mut f = Func::new();
    let mut block = |params: &[(u32, T)], all: &[(Op, T)], end: End| {
        let params = params.iter().map(|(n, t)| f.add(Op::Param(*n), *t)).collect();
        let all = all.iter().map(|(op, t)| f.add(*op, *t)).collect();
        f.blocks.push(Block { params, all, end, cold: false });
    };
    let to = |b: B, args: &[V]| To { b, args: args.to_vec() };
    block(&[(0, T::I64), (1, T::I64)], &[(Op::Cmp(Cc::LtU, 0, 1), T::I8)], End::If(2, to(1, &[]), to(2, &[])));
    block(&[], &[(Op::Bin(Bin::Add, 0, 1), T::I64)], End::Goto(to(3, &[3])));
    block(&[], &[(Op::Bin(Bin::Sub, 0, 1), T::I64)], End::Goto(to(3, &[4])));
    block(&[(0, T::I64)], &[(Op::Bound(5, 0, Span(0)), T::No)], End::Return(vec![5]));
    f
}
fn main() {
    let fine = right();
    assert_eq!(sound(&fine), Ok(()));
    let refused = |why: &str, change: &dyn Fn(&mut Func)| {
        let mut f = right();
        change(&mut f);
        let said = sound(&f);
        assert!(said.as_ref().is_err_and(|e| e.contains(why)), "{why}: {said:?}\n{f}");
    };
    refused("is there twice", &|f| f.blocks[1].all.push(2));
    refused("is there twice", &|f| f.blocks[1].all.push(3));
    refused("isn't parameter", &|f| f.blocks[0].params.swap(0, 1));
    refused("isn't parameter", &|f| f.all[5].op = Op::Int(1));
    // Before it's made, by itself, and where only some of the ways there have it.
    refused("isn't known", &|f| f.blocks[0].all.insert(0, { f.all.push(Ins { op: Op::Un(Un::Not, 2), t: T::I8, of: Of::NO }); 7 }));
    refused("isn't known", &|f| f.all[3].op = Op::Bin(Bin::Add, 3, 1));
    refused("isn't known", &|f| f.all[4].op = Op::Bin(Bin::Sub, 3, 1));
    refused("isn't known", &|f| f.blocks[3].end = End::Return(vec![3]));
    refused("isn't known", &|f| f.blocks[1].end = End::Goto(To { b: 3, args: vec![4] }));
    // Something that was taken out, but is still used.
    refused("isn't known", &|f| f.blocks[1].all.clear());
    refused("the wrong things", &|f| f.blocks[1].end = End::Goto(To::new(3)));
    refused("the wrong things", &|f| f.blocks[1].end = End::Goto(To { b: 3, args: vec![3, 0] }));
    refused("the wrong things", &|f| f.blocks[1].end = End::Goto(To { b: 3, args: vec![2] }));
    println!("every broken function is refused");
    written();
    sums();
}

/// What others say that it has to be, and that no step of it forgets anything, whatever the numbers are.
fn sums() {
    let all: Vec<u8> = (0..16).collect();
    for (n, right) in [(0, "a3817f04ba25a8e66df67214c7550293"), (1, "da87c1d86b99af44347659119b22fc45"), (2, "8177228da4a45dc7fca38bdef60affe4"), (3, "9c70b60c5267a94e5f33b6b02985ed51"), (16, "6ee2a4ca67b054bbfd3315bf85230577")] {
        assert_eq!(sum(&all[..n]).to_le_bytes().iter().map(|b| format!("{b:02x}")).collect::<String>(), right, "of {n} bytes");
    }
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
        assert_eq!(undo(stir(v)), v);
        assert_eq!(stir(undo(v)), v);
    }
    println!("no step of a sum forgets anything");
}

/// Everything outside has twice its number as a name, and one more later. Two things later have no name at all.
struct Outer(u32);
impl Names for Outer {
    fn thing(&self, g: Gid) -> Option<u64> {
        (g < 1000).then_some(g as u64 * 2)
    }
    fn said(&self, o: Of) -> Option<u64> {
        Some(o.n() as u64 * 2)
    }
    fn place(&self, s: Span) -> (u64, u32) {
        (s.0 as u64 / 100 * 2, s.0 % 100)
    }
}
impl Named for Outer {
    fn thing(&self, n: u64) -> Option<Gid> {
        (n != 14 || self.0 == 0).then_some(n as Gid / 2 + self.0)
    }
    fn said(&self, n: u64) -> Option<Of> {
        (n < 1 << 20).then(|| Of::new(n as u32 / 2 + self.0))
    }
    fn place(&self, n: u64) -> Option<Span> {
        (n < 1 << 30).then(|| Span(n as u32 / 2 * 100 + self.0))
    }
}
fn back(b: &[u8], by: &Outer) -> Option<Func> {
    let mut from = In(b);
    let out = Outside::read(&mut from, by)?;
    read(from, &out)
}
fn written() {
    // A new sort of anything doesn't compile in `bytes.rs` until it has a place there. Here is each of those that are there.
    let bins = [Bin::Add, Bin::Sub, Bin::Mul, Bin::DivS, Bin::DivU, Bin::RemS, Bin::RemU, Bin::And, Bin::Or, Bin::Xor, Bin::Shl, Bin::ShrS, Bin::ShrU, Bin::Rol, Bin::HighU, Bin::HighS, Bin::Min, Bin::Max];
    let mut ops = vec![
        Op::Int(0), Op::Int(-1), Op::Int(i64::MIN), Op::Int(i64::MAX), Op::Int(64), Op::Undef, Op::Global(7, -8), Op::Global(999, i32::MAX), Op::Slot(3, i32::MIN), Op::Param(200), Op::Select(1, 2, 3),
        Op::Over(Bin::Add, true, 1, 2, Span(12345)), Op::Over(Bin::Mul, false, 1, 2, Span(0)), Op::Spills(Bin::Sub, true, 4, 5), Op::Check(6, SURE, Span(99)), Op::Bound(7, 8, Span(1 << 31)), Op::Load(9, -1), Op::Store(10, 300, 11), Op::Look(12),
        Op::Put(13, 14), Op::Copy(15, 16, u32::MAX), Op::Move(17, 18, 19), Op::Fill(20, 21, 22), Op::Compare(23, 24, 25), Op::Fence, Op::Call(1), Op::Second(26), Op::Hide(27), Op::Done(28), Op::Note(Of::new(5), 29), Op::Gone,
    ];
    ops.extend(bins.map(|b| Op::Bin(b, 1, 1 << 20)));
    ops.extend([Un::Neg, Un::Not, Un::Leading, Un::Trailing, Un::Ones, Un::Swap, Un::Sqrt, Un::Round(0), Un::Round(3)].map(|u| Op::Un(u, 2)));
    ops.extend([Conv::Zero, Conv::Sign, Conv::Cut, Conv::ToF, Conv::ToI, Conv::FtoF, Conv::Bits, Conv::All].map(|c| Op::Conv(c, 3)));
    ops.extend([Cc::Eq, Cc::Ne, Cc::LtS, Cc::LeS, Cc::GtS, Cc::GeS, Cc::LtU, Cc::LeU, Cc::GtU, Cc::GeU].map(|c| Op::Cmp(c, 4, 5)));
    ops.extend([At::Load, At::Store, At::Swap, At::Add, At::Cas].map(|a| Op::Atomic(a, 6, 7, 8)));
    ops.extend(
        [
            X86::Trap, X86::Pause, X86::Rdtsc, X86::In(T::I8), X86::Out(T::I32), X86::Cli, X86::Sti, X86::Hlt, X86::StiHlt, X86::Flags, X86::ReadCr(3), X86::WriteCr(4), X86::Rdmsr, X86::Wrmsr, X86::Lgdt, X86::Lidt, X86::Ltr, X86::Invlpg,
            X86::Wbinvd, X86::Cpuid, X86::Rdrand, X86::Enter, X86::Switch, X86::Outer, X86::Syscall, X86::Clone, X86::Fs, X86::RepMovs, X86::RepStos, X86::Same, X86::Same64, X86::High, X86::Grow,
        ]
        .map(|x| Op::Special(x, 1)),
    );
    let ts = [T::I8, T::I16, T::I32, T::I64, T::F32, T::F64, T::Four, T::No];
    let to = |b: B, args: &[V]| To { b, args: args.to_vec() };
    let call = |to: Callee, abi: Abi| Call { to, args: vec![1, 2, 3], rets: (T::I64, T::No), abi, never: abi == Abi::C, does: Does { keeps: 5, changes: !0, wild: true, rare: false }, at: Span(1234) };
    let mut f = Func::new();
    f.all = ops.iter().enumerate().map(|(i, op)| Ins { op: *op, t: ts[i % ts.len()], of: if i % 3 == 0 { Of::new(i as u32) } else { Of::NO } }).collect();
    f.blocks = [
        End::Goto(to(1, &[1, 2])), End::If(3, to(1, &[]), to(2, &[4])), End::Switch(5, vec![(-9, to(3, &[6])), (i64::MAX, to(4, &[]))], to(0, &[7])), End::Return(vec![8, 9]), End::Never,
    ]
    .into_iter()
    .enumerate()
    .map(|(i, end)| Block { params: vec![i as V; i], all: (0..ops.len() as V).collect(), end, cold: i % 2 == 0 })
    .collect();
    f.calls = vec![call(Callee::Global(3), Abi::Own), call(Callee::Ptr(4), Abi::C), call(Callee::Global(5), Abi::Efi), call(Callee::Global(3), Abi::Interrupt)];
    f.lists = vec![vec![], vec![1, 2, 300]];
    f.slots = vec![Slot { size: 1 << 30, align: 64, used: 1 << 100 | 5 }, Slot { size: 0, align: 1, used: !0 }];
    (f.rets, f.points, f.only, f.fixed) = ((T::F64, T::I8), 1, 1 << 63, 0);
    let mut most = 0;
    for (i, inline) in [Inline::May, Inline::Want, Inline::Always, Inline::Never].into_iter().enumerate() {
        (f.inline, f.never, f.careful, f.numbered) = (inline, i & 1 != 0, i & 2 != 0, i == 3);
        f.does = Does { keeps: i as u64, changes: 0, wild: i & 1 != 0, rare: i & 2 != 0 };
        // Which constants are there already is mostly what anyone can see, and sometimes less.
        f.known = f.all.iter().enumerate().filter_map(|(v, x)| if let (Op::Int(n), true) = (x.op, i < 3 || v > 1) { Some(((x.t, n), v as V)) } else { None }).collect();
        let b = write(&f, &Outer(0)).expect("everything has a name");
        let g = back(&b, &Outer(0)).expect("it's all there");
        let text = |f: &Func| (format!("{:?}{:?}{:?}{:?}{:?}", f.all, f.calls, f.lists, f.slots, f.rets), format!("{:?}{:?}{:?}", f.blocks, (f.abi, f.inline, f.never, f.careful, f.numbered), (f.points, f.only, f.fixed, f.does)));
        assert_eq!(text(&f), text(&g));
        assert_eq!(f.known, g.known);
        // The names lead to whatever has them now.
        let later = back(&b, &Outer(1));
        assert!(later.is_none(), "one of them has no name any more");
        // With an end missing, or something behind it, it's nothing. With another byte in it, it's nothing or another function.
        assert!((0..b.len()).all(|n| back(&b[..n], &Outer(0)).is_none()));
        assert!(back(&[&b[..], &[0]].concat(), &Outer(0)).is_none());
        for i in 0..b.len() {
            for n in [0, 1, 0x7f, 0xff] {
                let mut b = b.clone();
                b[i] = n;
                most = most.max(back(&b, &Outer(0)).map_or(0, |f| f.all.len()));
            }
        }
    }
    assert!(most <= f.all.len());
    // Another number outside, and nothing else changed.
    f.all.retain(|x| !matches!(x.op, Op::Global(7, _)));
    f.known.clear();
    let g = back(&write(&f, &Outer(0)).unwrap(), &Outer(1)).unwrap();
    assert!(g.all.iter().zip(&f.all).all(|(a, b)| matches!((a.op, b.op), (Op::Global(a, x), Op::Global(b, y)) if a == b + 1 && x == y) || !matches!(b.op, Op::Global(..))));
    assert!(matches!((g.calls[0].to, g.calls[0].at), (Callee::Global(4), Span(1235))));
    // What has no name can't be written.
    f.all[0].op = Op::Global(1000, 0);
    assert!(write(&f, &Outer(0)).is_none());
    println!("every function comes back as it was written");
}
