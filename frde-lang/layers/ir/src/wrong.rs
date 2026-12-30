use crate::*;

pub fn sound(f: &Func) -> Result<(), String> {
    let over = Dominators::new(f);
    let mut home = vec![(NONE, 0); f.all.len()];
    for b in &over.order {
        let x = &f.blocks[*b as usize];
        for (i, v) in x.params.iter().chain(&x.all).enumerate() {
            if home[*v as usize].0 != NONE {
                return Err(format!("v{v} is there twice"));
            }
            home[*v as usize] = (*b, i);
        }
        for (i, p) in x.params.iter().enumerate() {
            if f.op(*p) != Op::Param(i as u32) {
                return Err(format!("v{p} isn't parameter {i} of {b}"));
            }
        }
    }
    for b in &over.order {
        let x = &f.blocks[*b as usize];
        let mut bad = NONE;
        let mut see = |v: V, at: usize| {
            let h = home[v as usize];
            if !f.op(v).has_no_block() && !(h.0 == *b && h.1 < at || h.0 != *b && h.0 != NONE && over.dominates(h.0, *b)) {
                bad = v;
            }
        };
        x.all.iter().enumerate().for_each(|(i, v)| f.uses(*v, &mut |v| see(v, x.params.len() + i)));
        x.end.uses(&mut |v| see(v, usize::MAX));
        if let Some(v) = x.all.iter().find(|v| matches!(f.op(**v), Op::Cmp(c, x, _) if f.t(x).is_float() && !c.is_for_floats())) {
            return Err(format!("v{v} compares fractions as if they were numbers of a kind that has no sign"));
        }
        if bad != NONE {
            return Err(format!("v{bad} isn't known in {b}"));
        }
        for t in x.end.targets() {
            let p = &f.blocks[t.b as usize].params;
            if p.len() != t.args.len() || p.iter().zip(&t.args).any(|(p, a)| f.t(*p) != f.t(*a)) {
                return Err(format!("{b} gives {} the wrong things", t.b));
            }
        }
    }
    Ok(())
}

