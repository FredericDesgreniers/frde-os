use crate::{relate::*, *};

pub fn start_with_params_given(look: &mut Look, c: &Contract) -> Vec<Ty> {
    let all: Vec<Ty> = c.type_params.iter().copied().chain(c.bounds.lives.iter().map(|_| look.given())).collect();
    look.types_then_lives = all.clone();
    (look.type_count, look.life_count) = (c.type_params.len() as u32, c.bounds.lives.len() as u32);
    look.assume(c, &all);
    all
}
fn put_all(l: &[Ty], args: &[Ty], n: usize) -> Vec<Ty> {
    l.iter().map(|t| t.put(args, n)).collect()
}
fn report(look: &mut Look, why: impl Fn() -> String) {
    let wrong = look.all_wrong();
    if prints_what_it_knows() {
        look.print(&wrong);
    }
    if let Some((_, what)) = look.rules.impossible.first() {
        error(look.at, format!("{}: {what}", why()));
    } else if !wrong.is_empty() {
        error(look.at, why());
    }
}
pub fn check_impl(i: u32, names: &dyn Names, whys: Whys) {
    let it = names.imp(i);
    let Some((t, args)) = it.of else { return };
    let tr = names.trait_(t);
    let mut look = Look::new(names, whys, it.span);
    let b = &it.contract.bounds;
    let all = start_with_params_given(&mut look, &it.contract);
    if tr.is == KnownTrait::LookedUpWithoutLives {
        check_impl_looked_up_without_lives(it, names, whys);
    }
    let args = look.norm_all(&put_all(args, &all, b.type_count));
    let n = tr.contract.bounds.type_count;
    let mut told_by_what_it_is_for = vec![];
    args.iter().for_each(|t| tells(*t, &mut told_by_what_it_is_for));
    let said: Vec<(Vec<Ty>, Ty)> = b.preds.iter().filter_map(|p| if let Pred::Proj(_, _, w, t) = p { Some((put_all(w, &all, b.type_count), t.put(&all, b.type_count))) } else { None }).collect();
    told(&mut told_by_what_it_is_for, said.iter().map(|(w, t)| (&w[..], *t)).collect());
    let any_of_its_own = |name: Sym| vec![mk(Kind::At(Life::Static)); tr.types.iter().find(|a| a.name == name).map_or(0, |a| a.own_lives)];
    if it.types.iter().any(|(n, t)| !is_told(t.put(&[&all[..], &any_of_its_own(*n)].concat(), b.type_count), &told_by_what_it_is_for)) {
        look.impossible("nothing says which lifetime this is in one of its types".into());
    }
    look.show(&tr.asked_of_all_that_have_it(), &args);
    for a in &tr.types {
        look.for_arbitrary_lives(a.own_lives, |look, own| {
            let inside: Vec<Ty> = args.iter().copied().chain(own.iter().copied()).collect();
            for (x, l) in &a.asked_of_its_user {
                // WHY: whoever names the type shows it, by `asked_of_user_of_assoc`.
                look.know(x.put(&inside, n), l.put(&inside, n));
            }
            let ty = match (it.types.iter().find(|x| x.0 == a.name), a.default) {
                (Some((_, ty)), _) => ty.put(&[&all[..], own].concat(), b.type_count),
                (None, Some(ty)) => ty.put(&inside, n),
                _ => return,
            };
            look.show_exists(ty);
            for p in &a.preds {
                look.prove(p.with_parts(&put_all(&p.parts(), &inside, n)));
            }
            a.outlives.iter().for_each(|l| look.must_outlive(ty, l.put(&inside, n)));
        });
    }
    for (x, c) in &it.consts {
        let Some((_, said)) = tr.consts.iter().find(|y| y.0 == *x) else { continue };
        let mine = look.norm(names.konst(*c).ty.put(&all, b.type_count));
        let said = look.norm(names.konst(*said).ty.put(&args, n));
        look.relate(mine, said, LONGER_FITS);
    }
    report(&mut look, || format!("`{}` asks for something here to last longer than it's said to", tr.name));
}
fn check_impl_looked_up_without_lives(it: &Impl, names: &dyn Names, whys: Whys) {
    let c = &it.contract;
    let mut look = Look::new(names, whys, it.span);
    let is_plain = |p: &Pred| matches!(p, Pred::Trait(t, _) if names.trait_(*t).is == KnownTrait::LookedUpWithoutLives) && !p.has(LIFE);
    let plain: Vec<Pred> = c.bounds.preds.iter().copied().filter(is_plain).collect();
    let bounds = |preds, outlives| Bounds { type_count: c.bounds.type_count, lives: c.bounds.lives.clone(), preds, outlives, const_params: c.bounds.const_params.clone() };
    let all = start_with_params_given(&mut look, &Contract { type_params: c.type_params, bounds: bounds(vec![], vec![]), must_exist: vec![] });
    for t in &c.must_exist {
        if let Kind::Adt(a, args) = *t.put(&all, c.bounds.type_count) {
            // WHY: whoever names the type shows it.
            look.assume(&names.adt(a).contract, args);
        }
    }
    // WHY: what a type is gets looked at without lifetimes where the impl is chosen, so it's shown there.
    look.assume(&Contract { type_params: c.type_params, bounds: bounds(plain, vec![]), must_exist: c.must_exist.clone() }, &all);
    let rest = c.bounds.preds.iter().copied().filter(|p| !is_plain(p)).collect();
    look.show(&Contract { type_params: c.type_params, bounds: bounds(rest, c.bounds.outlives.clone()), must_exist: vec![] }, &all);
    let mut seen: Vec<Ty> = vec![];
    c.must_exist.iter().for_each(|t| t.walk(&mut |t| if t.is_life() && !t.has(FOR) {
        if seen.contains(&t) || !matches!(*t, Kind::Param(..)) {
            look.impossible("this has to be for any lifetimes".into());
        }
        seen.push(t);
    }));
    report(&mut look, || "nobody looks at lifetimes to see whether this impl is meant".into());
}
pub fn check_fn_of_impl(i: u32, f: u32, names: &dyn Names, whys: Whys) {
    let it = names.imp(i);
    let Some((t, args)) = it.of else { return };
    let tr = names.trait_(t);
    let Some(name) = it.fns.iter().find(|x| x.1 == f).map(|x| x.0) else { return };
    let Some((_, g)) = tr.fns.iter().find(|x| x.0 == name) else { return };
    let (mine, said) = (names.func_or_constructor(f), names.func_or_constructor(*g));
    let mut look = Look::new(names, whys, mine.span);
    let (b, theirs) = (&it.contract.bounds, &said.contract.bounds);
    let types = mine.contract.type_params;
    let around: Vec<Ty> = it.contract.bounds.lives.iter().map(|_| look.given()).collect();
    let (n, inner) = (tr.contract.bounds.type_count, tr.contract.bounds.lives.len());
    let own: Vec<Ty> = theirs.lives[inner..].iter().map(|_| look.given()).collect();
    let ours: Vec<Ty> = types[..b.type_count].iter().chain(&around).copied().collect();
    let args = put_all(args, &ours, b.type_count);
    let all: Vec<Ty> = args[..n].iter().chain(&types[b.type_count..]).chain(&args[n..]).chain(&own).copied().collect();
    // WHY: whoever uses the impl shows the first, and whoever calls the function the second.
    look.assume(&it.contract, &ours);
    look.assume(&said.contract, &all);
    let with: Vec<Ty> = types.iter().chain(&around).copied().chain(mine.contract.bounds.lives[around.len()..].iter().map(|_| look.fresh())).collect();
    let (params, ret) = look.call_with(mine, &with);
    let to = look.norm_all(&put_all(said.params, &all, theirs.type_count));
    to.iter().zip(params).for_each(|(a, b)| look.relate(*a, b, LONGER_FITS));
    let to = look.norm(said.ret.put(&all, theirs.type_count));
    look.returns_impl_traits_of = Some(*g);
    look.relate(ret, to, LONGER_FITS);
    look.show_hidden(*g);
    report(&mut look, || format!("in `{}`, `{name}` is said to work for other lifetimes than this does", tr.name));
}
pub fn check_adt(a: u32, names: &dyn Names, whys: Whys) {
    let it = names.adt(a);
    let mut look = Look::new(names, whys, it.span);
    let all = start_with_params_given(&mut look, &it.contract);
    for t in it.fields.iter().flatten() {
        look.show_exists(t.put(&all, it.contract.bounds.type_count));
    }
    report(&mut look, || "something in this may not last as long as it has to".into());
}
