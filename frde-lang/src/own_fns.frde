use crate::pieces::steady;
use crate::{
    ast::BinOp,
    defs::*,
    globals::*,
    ir::*,
    layout::*,
    lower::*,
    mono::*,
    ty::*,
    util::*,
};

fn two(v: Vl) -> (V, V) {
    match v {
        Vl::Two(a, b) => (a, b),
        _ => unreachable!(),
    }
}
pub fn call(b: &mut Build, name: &str, args: Tys, vals: &[Vl], tys: &[Ty], ret: Ty) -> Vl {
    let one = |i: usize| match vals[i] {
        Vl::One(x) => x,
        Vl::Two(x, _) => x,
        v => unreachable!("{name}: {v:?}"),
    };
    let t = args.first().copied().unwrap_or(Ty::unit());
    let sized = || layout(t);
    let int = || match *t {
        Kind::Int(i) => (i.signed(), i.size() == 16),
        _ => (false, false),
    };
    let no = Vl::No;
    macro_rules! put {
        ($op:expr) => {{ let op = $op; b.put(op, T::No); no }};
        ($op:expr, $t:expr) => {{ let op = $op; Vl::One(b.put(op, $t)) }};
    }
    let special = |b: &mut Build, x: X86, args: Vec<V>, t: T| {
        b.f.args_of_special.push(args);
        let v = b.put(Op::Special(x, b.f.args_of_special.len() as u32 - 1), t);
        if t == T::No { Vl::No } else { Vl::One(v) }
    };
    match name {
        "size_of" => Vl::One(b.f.int(T::I64, sized().size as i64)),
        "align_of" => Vl::One(b.f.int(T::I64, sized().align as i64)),
        "size_of_val" | "align_of_val" => {
            let meta = if let Vl::Two(_, m) = vals[0] { m } else { NONE };
            let (s, a) = b.size_align(t, meta);
            Vl::One(if name == "size_of_val" { s } else { a })
        }
        "needs_drop" => Vl::One(b.f.int(T::I8, drops(t) as i64)),
        "is_int_char_or_bool" => Vl::One(b.f.int(T::I8, matches!(*t, Kind::Int(_) | Kind::Bool | Kind::Char) as i64)),
        "is_the_same_if_its_number_is" => Vl::One(b.f.int(T::I8, crate::mono::same_when_one_number_is(t) as i64)),
        "is_cloned_by_copying" => Vl::One(b.f.int(T::I8, crate::mono::is_plain(t) as i64)),
        "is_copy" => Vl::One(b.f.int(T::I8, crate::mono::is_copy(t) as i64)),
        "type_name" => {
            let s = name_that_a_program_sees(t);
            let g = b.f.add(Op::Global(text(s.as_bytes()), 0), T::I64);
            Vl::Two(g, b.f.int(T::I64, s.len() as i64))
        }
        "type_id" => Vl::One({
            let n = b.heard.asked_for_type_id(t);
            b.f.int(T::I64, n as i64)
        }),
        "drop_in_place" => {
            if drops(t) {
                let mut args = vec![one(0)];
                if let Vl::Two(_, m) = vals[0] {
                    args.push(m);
                }
                b.f.calls.push(Call { to: Callee::Global(code(Inst::DropInPlace(t))), args, rets: (T::No, T::No), abi: Abi::Own, never_returns: false, effect: EffectOnMemory::ALL, at: b.at });
                b.put(Op::Call(b.f.calls.len() as u32 - 1), T::No);
            }
            no
        }
        "read" | "copy_of" => {
            let l = sized();
            match b.load_as(one(0), 0, l) {
                Vl::Mem(at, off, _) => {
                    // WHY: what is read stays as it was, whatever happens there later.
                    let r = b.room(l);
                    b.store_as(r, 0, l, Vl::Mem(at, off, l));
                    Vl::Mem(r, 0, l)
                }
                v => v,
            }
        }
        "write" => {
            b.store_as(one(0), 0, sized(), vals[1]);
            no
        }
        "volatile_read" => match sized().shape {
            Shape_::One(t) => put!(Op::VolatileLoad(one(0)), t),
            _ => {
                let r = b.room(sized());
                for_each_largest_aligned_piece(b, sized(), |b, t, o| {
                    let p = b.bin(Bin::Add, one(0), o);
                    let v = b.put(Op::VolatileLoad(p), t);
                    let q = b.bin(Bin::Add, r, o);
                    b.put(Op::Store(q, 0, v), T::No);
                });
                b.load_as(r, 0, sized())
            }
        },
        "volatile_write" => match vals[1] {
            Vl::One(x) => put!(Op::VolatileStore(one(0), x)),
            v => {
                let r = b.room(sized());
                b.store_as(r, 0, sized(), v);
                for_each_largest_aligned_piece(b, sized(), |b, t, o| {
                    let q = b.bin(Bin::Add, r, o);
                    let v = b.put(Op::Load(q, 0), t);
                    let p = b.bin(Bin::Add, one(0), o);
                    b.put(Op::VolatileStore(p, v), T::No);
                });
                no
            }
        },
        "copy" | "copy_apart" => {
            let s = b.word(sized().size);
            let n = b.bin(Bin::Mul, one(2), s);
            if name == "copy_apart" {
                if let Some(n) = b.f.as_int(n).filter(|n| *n < 1 << 31) {
                    return put!(Op::CopyApartOrSame(one(1), one(0), n as u32));
                }
            }
            put!(Op::CopyOverlapping(one(1), one(0), n))
        }
        "fill_bytes" => {
            b.heard.comes_from_somewhere_else(t);
            let s = b.word(sized().size);
            let n = b.bin(Bin::Mul, one(2), s);
            put!(Op::Fill(one(0), one(1), n))
        }
        "compare_bytes" => put!(Op::Compare(one(0), one(1), one(2)), T::I32),
        "offset" => {
            let s = b.word(sized().size);
            let n = b.bin(Bin::Mul, one(1), s);
            Vl::One(b.bin(Bin::Add, one(0), n))
        }
        "transmute" => {
            let (from, to) = (layout(t), layout(args[1]));
            if from.size != to.size {
                error(b.at, format!("`{t}` and `{}` aren't as large", args[1]));
                return b.anything_after_a_mistake(to);
            }
            b.heard.becomes(t, args[1]);
            if from.shape == to.shape && from.shape != Shape_::Memory {
                return vals[0];
            }
            let r = if from.align > to.align { b.room(from) } else { b.room(to) };
            b.store_as(r, 0, from, vals[0]);
            b.load_as(r, 0, to)
        }
        "uninit" => match sized().shape {
            Shape_::Nothing => no,
            Shape_::One(t) => Vl::One(b.f.add(Op::Undef, t)),
            Shape_::Two(t, u, _) => Vl::Two(b.f.add(Op::Undef, t), b.f.add(Op::Undef, u)),
            _ => Vl::Mem(b.room(sized()), 0, sized()),
        },
        "discriminant" => {
            let l = sized();
            let v = b.load_as(one(0), 0, l);
            Vl::One(b.declared_number_of_its_variant(t, v))
        }
        "slice_parts" => vals_two(vals),
        "slice_len" => Vl::One(two(vals[0]).1),

        "add_wrap" | "sub_wrap" | "mul_wrap" => {
            if int().1 {
                let (x, y) = (two(vals[0]), two(vals[1]));
                let r = match name { "add_wrap" => b.add_wide(x, y), "sub_wrap" => b.sub_wide(x, y), _ => b.mul_wide(x, y) };
                return Vl::Two(r.0, r.1);
            }
            let op = match name { "add_wrap" => Bin::Add, "sub_wrap" => Bin::Sub, _ => Bin::Mul };
            Vl::One(b.bin(op, one(0), one(1)))
        }
        "add_over" | "sub_over" | "mul_over" => {
            let (signed, wide) = int();
            if wide {
                let (x, y) = (two(vals[0]), two(vals[1]));
                let (op, r) = match name {
                    "add_over" => (BinOp::Add, b.add_wide(x, y)),
                    "sub_over" => (BinOp::Sub, b.sub_wide(x, y)),
                    _ => (BinOp::Mul, (NONE, NONE)),
                };
                return Vl::One(b.does_not_fit_in_128_bits(op, signed, x, y, r));
            }
            let op = match name { "add_over" => Bin::Add, "sub_over" => Bin::Sub, _ => Bin::Mul };
            put!(Op::Overflows(op, signed, one(0), one(1)), T::I8)
        }
        "shl_wrap" | "shr_wrap" => {
            let (signed, wide) = int();
            let left = name == "shl_wrap";
            let bits = b.f.int(T::I32, if wide { 127 } else { sized().size as i64 * 8 - 1 });
            let n = b.bin(Bin::And, one(1), bits);
            if wide {
                let n = b.resize(n, false, T::I64);
                return b.wide_shift(left, signed, two(vals[0]), n);
            }
            let x = one(0);
            let n = b.resize(n, false, b.f.t(x));
            Vl::One(b.bin(if left { Bin::Shl } else if signed { Bin::ShrS } else { Bin::ShrU }, x, n))
        }
        "rotate_left_32_or_64" => {
            let x = one(0);
            let n = b.resize(one(1), false, b.f.t(x));
            Vl::One(b.bin(Bin::Rol, x, n))
        }
        "mul_wide" => {
            let lo = b.bin(Bin::Mul, one(0), one(1));
            Vl::Two(lo, b.bin(Bin::HighU, one(0), one(1)))
        }
        "count_ones" | "leading_zeros" | "trailing_zeros" => {
            let u = match name { "count_ones" => Un::Ones, "leading_zeros" => Un::Leading, _ => Un::Trailing };
            if let Vl::Two(lo, hi) = vals[0] {
                let (p, q) = (b.put(Op::Un(u, lo), T::I64), b.put(Op::Un(u, hi), T::I64));
                let sum = b.bin(Bin::Add, p, q);
                let zero = b.word(0);
                let r = match u {
                    Un::Ones => sum,
                    Un::Leading => {
                        let c = b.cmp(Cc::Eq, hi, zero);
                        b.select(c, sum, q)
                    }
                    _ => {
                        let c = b.cmp(Cc::Eq, lo, zero);
                        b.select(c, sum, p)
                    }
                };
                return Vl::One(b.resize(r, false, T::I32));
            }
            let v = b.put(Op::Un(u, one(0)), b.f.t(one(0)));
            Vl::One(b.resize(v, false, T::I32))
        }
        "swap_bytes" => {
            if let Vl::Two(lo, hi) = vals[0] {
                let p = b.put(Op::Un(Un::Swap, hi), T::I64);
                return Vl::Two(p, b.put(Op::Un(Un::Swap, lo), T::I64));
            }
            let t = b.f.t(one(0));
            if t == T::I8 { vals[0] } else { put!(Op::Un(Un::Swap, one(0)), t) }
        }
        "sqrt64" => put!(Op::Un(Un::Sqrt, one(0)), T::F64),
        "sqrt32" => put!(Op::Un(Un::Sqrt, one(0)), T::F32),
        "round64" | "round32" => {
            let Kind::Const(h) = *t else { unreachable!() };
            put!(Op::Un(Un::Round(h as u8), one(0)), if name == "round64" { T::F64 } else { T::F32 })
        }

        "atomic_load" | "atomic_swap" | "atomic_add" | "atomic_swap_if" | "atomic_store" => {
            let Shape_::One(at) = sized().shape else {
                error(b.at, format!("`{t}` can't be changed in one step"));
                return b.anything_after_a_mistake(layout(ret));
            };
            match name {
                "atomic_load" => put!(Op::Atomic(At::Load, one(0), NONE, NONE), at),
                "atomic_store" => put!(Op::Atomic(At::Store, one(0), one(1), NONE)),
                "atomic_swap" => put!(Op::Atomic(At::Swap, one(0), one(1), NONE), at),
                "atomic_add" => put!(Op::Atomic(At::Add, one(0), one(1), NONE), at),
                _ => put!(Op::Atomic(At::Cas, one(0), one(1), one(2)), at),
            }
        }
        "atomic_fence" => put!(Op::Fence),
        // WHY: there is no step yet that only holds back the compiler. So this holds back nothing, and none of our programs asks for it.
        "compiler_fence" => no,
        "abort" => {
            special(b, X86::Trap, vec![], T::No);
            b.never_goes_on_from_here();
            no
        }
        "unreachable_unchecked" => {
            b.never_goes_on_from_here();
            no
        }
        "hide" => match vals[0] {
            Vl::One(x) => put!(Op::HideWhatIsKnown(x), b.f.t(x)),
            Vl::Two(x, y) => {
                let x = b.put(Op::HideWhatIsKnown(x), b.f.t(x));
                Vl::Two(x, b.put(Op::HideWhatIsKnown(y), b.f.t(y)))
            }
            v => v,
        },
        "the_alloc" | "the_alloc_zeroed" | "the_dealloc" | "the_realloc" => {
            let s = allocator();
            let n = sym(match name { "the_alloc" => "alloc", "the_alloc_zeroed" => "alloc_zeroed", "the_dealloc" => "dealloc", _ => "realloc" });
            let Def::Trait(tr) = lang("global_alloc") else { unreachable!() };
            let f = trait_(tr).fns.iter().find(|f| f.0 == n).unwrap().1;
            let me = Vl::One(b.global(global(Global::Static(s))));
            let Reach::Inst(i) = reach(f, list(&[const_ty(s)])) else { unreachable!() };
            let mut all = vec![me];
            all.extend_from_slice(vals);
            b.call_inst(i, &all, ret, None)
        }
        "the_tests" => {
            let all = crate::whole::tests();
            let mut blob = Blob { bytes: vec![0; all.len() * 32], links: vec![], align: 8 };
            for (i, (f, fails)) in all.iter().enumerate() {
                let (at, name) = (i * 32, crate::defs::path_without_the_crate(func(*f).module, func(*f).name.sym));
                blob.links.push((at as u32, text(name.as_bytes()), 0));
                blob.bytes[at + 8..at + 16].copy_from_slice(&(name.len() as u64).to_le_bytes());
                blob.links.push((at as u32 + 16, code(Inst::Fn(*f, &[])), 0));
                blob.bytes[at + 24] = *fails as u8;
            }
            // WHY: how many there are isn't in the code, or every new test would change it.
            let mut list = Blob { bytes: vec![0; 16], links: vec![(0, data(blob), 0)], align: 8 };
            list.bytes[8..].copy_from_slice(&(all.len() as u64).to_le_bytes());
            let list = data(list);
            crate::marks::TESTS.get_or_init(|| list);
            let list = b.global(list);
            Vl::One(b.put(Op::HideWhatIsKnown(list), T::I64))
        }
        "the_calls" => {
            let all = crate::whole::calls_from_outside();
            let mut blob = Blob { bytes: vec![0; all.len() * 32], links: vec![], align: 8 };
            for (i, (name, answers, what)) in all.iter().enumerate() {
                let at = i * 32;
                blob.links.push((at as u32, text(name.as_bytes()), 0));
                blob.bytes[at + 8..at + 16].copy_from_slice(&(name.len() as u64).to_le_bytes());
                blob.links.push((at as u32 + 16, code(*answers), 0));
                blob.bytes[at + 24] = *what;
            }
            let mut list = Blob { bytes: vec![0; 16], links: vec![(0, data(blob), 0)], align: 8 };
            list.bytes[8..].copy_from_slice(&(all.len() as u64).to_le_bytes());
            let list = b.global(data(list));
            Vl::One(b.put(Op::HideWhatIsKnown(list), T::I64))
        }
        "the_panic" => {
            let f = panic_fn();
            b.call_inst(Inst::Fn(f, &[]), vals, Ty::never(), None)
        }

        "x86_pause" => special(b, X86::Pause, vec![], T::No),
        "x86_rdtsc" => special(b, X86::Rdtsc, vec![], T::I64),
        "x86_in8" => special(b, X86::In(T::I8), vec![one(0)], T::I8),
        "x86_in16" => special(b, X86::In(T::I16), vec![one(0)], T::I16),
        "x86_in32" => special(b, X86::In(T::I32), vec![one(0)], T::I32),
        "x86_out8" => special(b, X86::Out(T::I8), vec![one(0), one(1)], T::No),
        "x86_out16" => special(b, X86::Out(T::I16), vec![one(0), one(1)], T::No),
        "x86_out32" => special(b, X86::Out(T::I32), vec![one(0), one(1)], T::No),
        "x86_cli" => special(b, X86::Cli, vec![], T::No),
        "x86_sti" => special(b, X86::Sti, vec![], T::No),
        "x86_hlt" => special(b, X86::Hlt, vec![], T::No),
        "x86_sti_hlt" => special(b, X86::StiHlt, vec![], T::No),
        "x86_flags" => special(b, X86::Flags, vec![], T::I64),
        "x86_read_cr0" => special(b, X86::ReadCr(0), vec![], T::I64),
        "x86_read_cr2" => special(b, X86::ReadCr(2), vec![], T::I64),
        "x86_read_cr3" => special(b, X86::ReadCr(3), vec![], T::I64),
        "x86_read_cr4" => special(b, X86::ReadCr(4), vec![], T::I64),
        "x86_write_cr0" => special(b, X86::WriteCr(0), vec![one(0)], T::No),
        "x86_write_cr3" => special(b, X86::WriteCr(3), vec![one(0)], T::No),
        "x86_write_cr4" => special(b, X86::WriteCr(4), vec![one(0)], T::No),
        "x86_rdmsr" => special(b, X86::Rdmsr, vec![one(0)], T::I64),
        "x86_wrmsr" => special(b, X86::Wrmsr, vec![one(0), one(1)], T::No),
        "x86_lgdt_and_use" => special(b, X86::Lgdt, vec![one(0), one(1), one(2)], T::No),
        "x86_lidt" => special(b, X86::Lidt, vec![one(0)], T::No),
        "x86_ltr" => special(b, X86::Ltr, vec![one(0)], T::No),
        "x86_invlpg" => special(b, X86::Invlpg, vec![one(0)], T::No),
        "x86_wbinvd" => special(b, X86::Wbinvd, vec![], T::No),
        "x86_cpuid" => special(b, X86::Cpuid, vec![one(0), one(1), one(2)], T::No),
        "x86_rdrand" => special(b, X86::Rdrand, vec![one(0)], T::I8),
        "x86_enter" => {
            special(b, X86::Enter, vec![one(0), one(1), one(2)], T::No);
            b.never_goes_on_from_here();
            no
        }
        "x86_switch" => special(b, X86::Switch, vec![one(0), one(1)], T::No),
        "x86_run_untrusted_with_empty_registers" => {
            special(b, X86::Outer, (0..4).map(one).collect(), T::No);
            b.never_goes_on_from_here();
            no
        }
        "x86_rep_movs" => special(b, X86::RepMovs, (0..3).map(one).collect(), T::No),
        "x86_rep_stos" => special(b, X86::RepStos, (0..3).map(one).collect(), T::No),
        "x86_not_ascii_in_64" => special(b, X86::AnyHighBitOf64, vec![one(0)], T::I8),
        "x86_are_64_same" => special(b, X86::Are64Same, (0..2).map(one).collect(), T::I8),
        "x86_bit_for_each_same_of_16" => special(b, X86::WhichOf16AreSame, (0..2).map(one).collect(), T::I32),
        "wasm_grow" => special(b, X86::GrowWebMemory, vec![one(0)], T::I64),
        "x86_first_word_of_this_thread" => {
            put!(Op::SpecialThatStays(X86SameAllThroughAFunction::FirstWordOfThisThread), T::I64)
        }
        "x86_clone" => special(b, X86::Clone, (0..6).map(one).collect(), T::I64),
        "x86_syscall" => special(b, X86::Syscall, (0..7).map(one).collect(), T::I64),
        _ => {
            let _ = tys;
            error(b.at, format!("the compiler doesn't know `{name}`"));
            b.anything_after_a_mistake(layout(ret))
        }
    }
}
fn vals_two(vals: &[Vl]) -> Vl {
    match vals {
        [Vl::One(a), Vl::One(b)] => Vl::Two(*a, *b),
        _ => unreachable!(),
    }
}
// WHY: which number a closure has here is luck, so it's called by its place among those that are written in the same body.
pub fn name_that_a_program_sees(t: Ty) -> String {
    let text = t.to_string();
    let mut parts = text.split("closure#");
    let mut out = parts.next().unwrap_or_default().to_string();
    for p in parts {
        let (n, rest) = p.split_at(p.find(|c: char| !c.is_ascii_digit()).unwrap_or(p.len()));
        out.push_str(&format!("closure#{}{rest}", crate::infer::closure(n.parse().unwrap()).of.map_or(0, |o| o.1)));
    }
    out
}
// WHY: it's the same for the same type in every build, and different for every other type, which `said::Known` looks over.
pub fn type_id(t: Ty) -> u64 {
    static ALL: Memo<Ty, u64> = Memo::new();
    if let Some(n) = ALL.get(&t) {
        return n;
    }
    let mut s = name_that_a_program_sees(t);
    // WHY: two types can have the same name in different places.
    t.walk(&mut |t| match *t {
        Kind::Adt(a, _) => s.push_str(&steady(adt(a).name.span)),
        Kind::Closure(c, _) => {
            let it = crate::infer::closure(c);
            s.push_str(&it.of.map_or_else(|| steady(it.at), |(w, nth)| format!(" {} {nth}", crate::noted::words(w))))
        }
        Kind::FnDef(f, _) if crate::infer::as_ctor(f).is_none() => s.push_str(&steady(func(f).name.span)),
        _ => {}
    });
    ALL.put(t, hash_of(s.as_str()))
}

fn for_each_largest_aligned_piece(b: &mut Build, l: La, mut f: impl FnMut(&mut Build, T, V)) {
    let t = T::int(l.align.min(8));
    let n = l.size / t.size();
    if n <= 8 {
        for i in 0..n {
            let o = b.word(i * t.size());
            f(b, t, o);
        }
        return;
    }
    let n = b.word(n);
    b.loop_over(n, |b, i| {
        let s = b.word(t.size());
        let o = b.bin(Bin::Mul, i, s);
        f(b, t, o)
    });
}
