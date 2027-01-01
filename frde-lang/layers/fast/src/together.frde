use crate::*;

struct Byte {
    from: V,
    at: i32,
}
struct Uses {
    of: Vec<u32>,
}
impl Uses {
    fn new(f: &Func, order: &[B]) -> Uses {
        let mut of = vec![0; f.all.len()];
        for b in order {
            f.blocks[*b as usize].all.iter().for_each(|i| f.uses(*i, &mut |v| of[v as usize] += 1));
            f.blocks[*b as usize].end.uses(&mut |v| of[v as usize] += 1);
        }
        Uses { of }
    }
    fn only_here(&self, v: V) -> bool {
        self.of.get(v as usize) == Some(&1)
    }
}

fn bytes_put_together(f: &Func, uses: &Uses, v: V, shift: i64, bytes: &mut [Option<Byte>; 8], loads: &mut Vec<V>) -> bool {
    match f.op(v) {
        Op::Bin(Bin::Or, x, y) => uses.only_here(v) && bytes_put_together(f, uses, x, shift, bytes, loads) && bytes_put_together(f, uses, y, shift, bytes, loads),
        Op::Bin(Bin::Shl, x, n) => uses.only_here(v) && f.as_int(n).is_some_and(|n| n % 8 == 0 && bytes_put_together(f, uses, x, shift + n / 8, bytes, loads)),
        Op::Conv(Conv::ZeroExtend, x) => uses.only_here(v) && bytes_put_together(f, uses, x, shift, bytes, loads),
        Op::Load(p, o) if !f.t(v).is_float() => {
            loads.push(v);
            uses.only_here(v) && (0..f.t(v).size() as i64).all(|k| match bytes.get_mut((shift + k) as usize) {
                Some(place @ None) => {
                    *place = Some(Byte { from: p, at: o + k as i32 });
                    true
                }
                _ => false,
            })
        }
        _ => false,
    }
}
fn read_at_once(f: &mut Func, uses: &Uses, b: B, k: usize, new: &mut Vec<(usize, V)>) -> Option<()> {
    let i = f.blocks[b as usize].all[k];
    let (Op::Bin(Bin::Or, x, y), t) = (f.op(i), f.t(i)) else { return None };
    let (mut bytes, mut loads) = ([const { None }; 8], vec![]);
    if ![x, y].into_iter().all(|v| bytes_put_together(f, uses, v, 0, &mut bytes, &mut loads)) {
        return None;
    }
    let n = bytes.iter().take_while(|b| b.is_some()).count();
    if !matches!(n, 2 | 4 | 8) || n as u64 > t.size() || bytes[n..].iter().any(|b| b.is_some()) {
        return None;
    }
    let all: Vec<&Byte> = bytes.iter().flatten().collect();
    let first = all.iter().map(|b| b.at).min()?;
    let from = all[0].from;
    let in_order = all.iter().enumerate().all(|(k, b)| b.from == from && b.at == first + k as i32);
    let turned = all.iter().enumerate().all(|(k, b)| b.from == from && b.at == first + (n - 1 - k) as i32);
    if !in_order && !turned {
        return None;
    }
    let block = &f.blocks[b as usize].all;
    let places: Vec<usize> = loads.iter().map(|l| block[..k].iter().rposition(|x| x == l)).collect::<Option<_>>()?;
    let (start, last) = (*places.iter().min()?, *places.iter().max()?);
    let nothing_is_written_meanwhile = block[start..last].iter().all(|i| f.op(*i).can_go_if_unused() || matches!(f.op(*i), Op::StopIf(..) | Op::StopUnlessLess(..) | Op::CheckedBin(..) | Op::Note(..)));
    if !nothing_is_written_meanwhile {
        return None;
    }
    let small = T::int(n as u64);
    let mut v = f.add(Op::Load(from, first), small);
    new.push((last, v));
    if turned {
        v = f.add(Op::Un(Un::Swap, v), small);
        new.push((k, v));
    }
    f.all[i as usize].op = if small == t { Op::Conv(Conv::SameBits, v) } else { Op::Conv(Conv::ZeroExtend, v) };
    Some(())
}

fn choose_with_fewer_steps(f: &mut Func, uses: &Uses, i: V) -> Option<Vec<V>> {
    let (Op::Bin(b @ (Bin::Or | Bin::Xor), p, q), t) = (f.op(i), f.t(i)) else { return None };
    if t.is_float() {
        return None;
    }
    let both = |f: &Func, v: V| if let (Op::Bin(Bin::And, x, y), true) = (f.op(v), uses.only_here(v)) { Some((x, y)) } else { None };
    let is_not = |f: &Func, x: V, y: V| f.op(x) == Op::Un(Un::Not, y);
    let pairs = |(x, y): (V, V)| [(x, y), (y, x)];
    if let (Some(l), Some(r)) = (both(f, p), both(f, q)) {
        for (x, y) in pairs(l) {
            for (z, w) in pairs(r) {
                if f.as_int(y).is_some() || f.as_int(w).is_some() || f.as_int(x).is_some() {
                    continue;
                }
                let (so, first, second) = if is_not(f, z, x) { (x, y, w) } else if is_not(f, x, z) { (z, w, y) } else if x == z {
                    let one = f.add(Op::Bin(b, y, w), t);
                    f.all[i as usize].op = Op::Bin(Bin::And, one, x);
                    return Some(vec![one]);
                } else { continue };
                let differs = f.add(Op::Bin(Bin::Xor, first, second), t);
                let taken = f.add(Op::Bin(Bin::And, differs, so), t);
                f.all[i as usize].op = Op::Bin(Bin::Xor, taken, second);
                return Some(vec![differs, taken]);
            }
        }
    }
    None
}

pub fn fewer_steps_for_the_same(f: &mut Watched) -> bool {
    let may_take_fewer = |i: &V| matches!(f.op(*i), Op::Bin(Bin::Or | Bin::Xor, ..));
    if !f.blocks.iter().any(|b| b.all.iter().any(may_take_fewer)) {
        return false;
    }
    let over = f.over();
    let uses = Uses::new(f, &over.order);
    let f = f.to_change();
    let mut more = false;
    for b in over.order.iter().copied() {
        let mut new: Vec<(usize, V)> = vec![];
        for k in (0..f.blocks[b as usize].all.len()).rev() {
            let i = f.blocks[b as usize].all[k];
            if read_at_once(f, &uses, b, k, &mut new).is_none() {
                new.extend(choose_with_fewer_steps(f, &uses, i).into_iter().flatten().map(|v| (k, v)));
            }
        }
        if new.is_empty() {
            continue;
        }
        more = true;
        new.sort_by_key(|n| n.0);
        let old = std::mem::take(&mut f.blocks[b as usize].all);
        let mut new = new.into_iter().peekable();
        let mut all = Vec::with_capacity(old.len() + new.len());
        for (k, i) in old.into_iter().enumerate() {
            while let Some((_, v)) = new.next_if(|n| n.0 == k) {
                all.push(v);
            }
            all.push(i);
        }
        f.blocks[b as usize].all = all;
    }
    more
}
