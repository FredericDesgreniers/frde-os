//! Functions that are broken in every way that `sound` is there for. Each has to be refused, and for that reason.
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
}
