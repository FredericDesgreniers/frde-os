use crate::*;

struct Asked {
    bits: Vec<u64>,
    todo: Vec<V>,
}
impl Asked {
    fn ask(&mut self, f: &Func, v: V, bits: u64) {
        let mine = &mut self.bits[v as usize];
        let bits = *mine | cut(bits as i64, f.t(v));
        if bits != *mine {
            *mine = bits;
            self.todo.push(v);
        }
    }
    fn ask_what_it_is_made_of(&mut self, f: &Func, v: V, bits: u64) {
        let t = f.t(v);
        let known = |n: V| f.as_int(n).map(|n| cut(n, t));
        let up_to_the_highest = if bits == 0 { 0 } else { !0 >> bits.leading_zeros() };
        match f.op(v) {
            _ if t.is_float() || t == T::No => f.uses(v, &mut |u| self.ask(f, u, !0)),
            Op::Bin(Bin::And, x, n) if known(n).is_some() => self.ask(f, x, bits & known(n).unwrap()),
            Op::Bin(Bin::Or, x, n) if known(n).is_some() => self.ask(f, x, bits & !known(n).unwrap()),
            Op::Bin(Bin::And | Bin::Or | Bin::Xor, x, y) | Op::Select(_, x, y) => {
                if let Op::Select(c, ..) = f.op(v) {
                    self.ask(f, c, !0);
                }
                self.ask(f, x, bits);
                self.ask(f, y, bits);
            }
            Op::Bin(Bin::Add | Bin::Sub | Bin::Mul, x, y) => {
                self.ask(f, x, up_to_the_highest);
                self.ask(f, y, up_to_the_highest);
            }
            Op::Bin(Bin::Shl, x, n) if known(n).is_some_and(|n| n < t.size() * 8) => self.ask(f, x, bits >> known(n).unwrap()),
            Op::Bin(Bin::ShrU, x, n) if known(n).is_some_and(|n| n < t.size() * 8) => self.ask(f, x, bits << known(n).unwrap()),
            Op::Un(Un::Not, x) => self.ask(f, x, bits),
            Op::Conv(Conv::Cut | Conv::ZeroExtend, x) => self.ask(f, x, bits),
            _ => f.uses(v, &mut |u| self.ask(f, u, !0)),
        }
    }
}
pub fn leave_out_bits_that_nobody_asks_for(f: &mut Watched) -> bool {
    let some_bits_stay_as_they_are = |i: &V| matches!(f.op(*i), Op::Bin(Bin::And | Bin::Or | Bin::Xor, _, n) if f.as_int(n).is_some());
    if !f.all.iter().any(|i| matches!(i.op, Op::Bin(Bin::And | Bin::Or, ..))) || !f.blocks.iter().any(|b| b.all.iter().any(some_bits_stay_as_they_are)) {
        return false;
    }
    let over = f.over();
    let (order, before) = (&over.order, &over.before);
    let mut asked = Asked { bits: vec![0; f.all.len()], todo: vec![] };
    let mut home = vec![NONE; f.all.len()];
    for b in order {
        let x = &f.blocks[*b as usize];
        x.params.iter().for_each(|p| home[*p as usize] = *b);
        for i in x.all.iter().filter(|i| !f.op(**i).can_go_if_unused()) {
            f.uses(*i, &mut |u| asked.ask(f, u, !0));
        }
        match &x.end {
            End::If(v, ..) | End::Switch(v, ..) => asked.ask(f, *v, !0),
            End::Return(l) => l.iter().for_each(|v| asked.ask(f, *v, !0)),
            _ => {}
        }
    }
    while let Some(v) = asked.todo.pop() {
        let bits = asked.bits[v as usize];
        match (f.op(v), home[v as usize]) {
            (Op::Param(_), NONE | 0) => {}
            (Op::Param(k), b) => {
                for q in &before[b as usize] {
                    f.blocks[*q as usize].end.targets().filter(|t| t.b == b).for_each(|t| asked.ask(f, t.args[k as usize], bits));
                }
            }
            _ => asked.ask_what_it_is_made_of(f, v, bits),
        }
    }
    let mut instead = vec![NONE; f.all.len()];
    let mut some = false;
    for b in order {
        for k in 0..f.blocks[*b as usize].all.len() {
            let i = f.blocks[*b as usize].all[k];
            let Op::Bin(b @ (Bin::And | Bin::Or | Bin::Xor), x, n) = f.op(i) else { continue };
            let t = f.t(i);
            let Some(n) = f.as_int(n).map(|n| cut(n, t)) else { continue };
            let bits = asked.bits[i as usize];
            let to = match b {
                _ if bits == 0 => continue,
                Bin::And if bits & n == 0 => f.to_change().int(t, 0),
                Bin::And if bits & !n == 0 => x,
                Bin::Or if bits & !n == 0 => f.to_change().int(t, n as i64),
                Bin::Or | Bin::Xor if bits & n == 0 => x,
                _ => continue,
            };
            instead[i as usize] = to;
            some = true;
        }
    }
    if some {
        let f = f.to_change();
        instead.resize(f.all.len(), NONE);
        for b in order {
            replace_values(f, *b, &mut |v| *v = look(&instead, *v));
        }
    }
    some
}
