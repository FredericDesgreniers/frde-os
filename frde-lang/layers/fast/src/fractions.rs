use crate::*;

pub fn stay_in_registers_for_fractions(f: &mut Func) {
    let mut only_copied_or_a_fraction = vec![true; f.all.len()];
    let mut is_a_fraction = vec![false; f.all.len()];
    let order = f.reachable_in_order();
    for b in &order {
        for i in &f.blocks[*b as usize].all {
            match f.op(*i) {
                Op::Conv(Conv::SameBits, x) if f.t(*i).is_float() => is_a_fraction[x as usize] = true,
                Op::Store(p, _, _) => only_copied_or_a_fraction[p as usize] = false,
                _ => f.uses(*i, &mut |v| only_copied_or_a_fraction[v as usize] = false),
            }
        }
        f.blocks[*b as usize].end.uses(&mut |v| only_copied_or_a_fraction[v as usize] = false);
    }
    let mut instead: Map<V, V> = Map::default();
    for b in &order {
        for i in f.blocks[*b as usize].all.clone() {
            match f.op(i) {
                Op::Load(..) if is_a_fraction[i as usize] && only_copied_or_a_fraction[i as usize] => {
                    f.all[i as usize].t = if f.t(i).size() == 8 { T::F64 } else { T::F32 };
                }
                Op::Conv(Conv::SameBits, x) if f.t(i) == f.t(x) => {
                    instead.insert(i, x);
                }
                _ => {}
            }
        }
    }
    for b in &order {
        for i in &f.blocks[*b as usize].all {
            if let Op::Store(p, o, v) = f.op(*i) {
                if let Op::Conv(Conv::SameBits, x) = f.op(v) {
                    f.all[*i as usize].op = Op::Store(p, o, x);
                }
            }
        }
    }
    for b in order {
        replace_values(f, b, &mut |v| while let Some(n) = instead.get(v) { *v = *n });
        f.blocks[b as usize].all.retain(|i| !instead.contains_key(i));
    }
    drop_unused_once(f);
}
