//! Whether what is declared can be counted on: whoever uses it only sees that.
use crate::{relate::*, *};

/// The lifetimes of something are given here, and so are its types. Returns both, as something generic has them.
pub fn start(look: &mut Look, c: &Contract) -> Vec<Ty> {
    let all: Vec<Ty> = c.names.iter().copied().chain(c.bounds.lives.iter().map(|_| look.given())).collect();
    look.all = all.clone();
    (look.types, look.lives) = (c.names.len() as u32, c.bounds.lives.len() as u32);
    look.assume(c, &all);
    all
}
fn put_all(l: &[Ty], args: &[Ty], n: usize) -> Vec<Ty> {
    l.iter().map(|t| t.put(args, n)).collect()
}
/// The lifetimes and names that are known once a type is. That of a trait can be the same for others.
fn tells(t: Ty) -> Vec<Ty> {
    match *t {
        Kind::Proj(..) => vec![],
        _ if t.is_life() || matches!(*t, Kind::Param(..)) => vec![t],
        _ => t.parts().iter().flat_map(|t| tells(*t)).collect(),
    }
}
/// Whether all holds that was written down.
fn end(look: &mut Look, why: impl Fn() -> String) {
    let wrong = look.wrong();
    if odd() {
        look.tell(&wrong);
    }
    if let Some((_, what)) = look.rules.never.first() {
        error(look.at, format!("{}: {what}", why()));
    } else if !wrong.is_empty() {
        error(look.at, why());
    }
}
/// An impl has what its trait asks for, and its types are what the trait says of them.
pub fn check_impl(i: u32, names: &dyn Names, whys: Whys) {
    let it = names.imp(i);
    let Some((t, args)) = it.of else { return };
    let tr = names.trait_(t);
    let mut look = Look::new(names, whys, it.span);
    let b = &it.contract.bounds;
    let all = start(&mut look, &it.contract);
    if tr.is == Known::Blind {
        check_blind(it, names, whys);
    }
    let args = look.norm_all(&put_all(args, &all, b.types));
    let n = tr.contract.bounds.types;
    // Whoever uses one of its types doesn't see which lifetimes this is for, so those have to be in what it's for.
    // Or in what a type of a trait is said to be, if all is known that this one is for.
    let known = |told: &[Ty], t: Ty| {
        let mut known = true;
        t.walk(&mut |t| known &= !all.contains(&t) || told.contains(&t));
        known
    };
    let mut told: Vec<Ty> = args.iter().flat_map(|t| tells(*t)).collect();
    let mut said: Vec<(Vec<Ty>, Ty)> = b.preds.iter().filter_map(|p| if let Pred::Proj(_, _, w, t) = p { Some((put_all(w, &all, b.types), t.put(&all, b.types))) } else { None }).collect();
    while let Some(i) = said.iter().position(|(w, _)| w.iter().all(|t| known(&told, *t))) {
        told.extend(tells(said.remove(i).1));
    }
    if it.types.iter().any(|(_, t)| !known(&told, t.put(&all, b.types))) {
        look.never("nothing says which lifetime this is in one of its types".into());
    }
    // That it has the trait is what is said here.
    look.show(&tr.asked(), &args);
    for a in &tr.types {
        // Whoever is given one counts on it that it can exist, for any lifetimes of its own that the trait allows.
        look.for_any(a.lives, |look, own| {
            let inside: Vec<Ty> = args.iter().copied().chain(own.iter().copied()).collect();
            // Shown by who names the type: `needs`.
            for (x, l) in &a.asks {
                look.know(x.put(&inside, n), l.put(&inside, n));
            }
            let ty = match (it.types.iter().find(|x| x.0 == a.name), a.usual) {
                (Some((_, ty)), _) => ty.put(&[&all[..], own].concat(), b.types),
                (None, Some(ty)) => ty.put(&inside, n),
                _ => return,
            };
            look.exists(ty);
            for p in &a.preds {
                look.prove(p.with_parts(&put_all(&p.parts(), &inside, n)));
            }
            a.lasts.iter().for_each(|l| look.lasts(ty, l.put(&inside, n)));
        });
    }
    for (x, c) in &it.consts {
        let Some((_, said)) = tr.consts.iter().find(|y| y.0 == *x) else { continue };
        let mine = look.norm(names.konst(*c).ty.put(&all, b.types));
        let said = look.norm(names.konst(*said).ty.put(&args, n));
        look.relate(mine, said, 1);
    }
    end(&mut look, || format!("`{}` asks for something here to last longer than it's said to", tr.name));
}
/// Whether something is copied, dropped or sent is found out without lifetimes. So an impl that says that can't be only for
/// some, and can only ask for what is so anyway for such a type.
fn check_blind(it: &Impl, names: &dyn Names, whys: Whys) {
    let c = &it.contract;
    let mut look = Look::new(names, whys, it.span);
    let is_plain = |p: &Pred| matches!(p, Pred::Trait(t, _) if names.trait_(*t).is == Known::Blind) && !p.has(LIFE);
    let plain: Vec<Pred> = c.bounds.preds.iter().copied().filter(is_plain).collect();
    let bounds = |preds, outlives| Bounds { types: c.bounds.types, lives: c.bounds.lives.clone(), preds, outlives, numbers: c.bounds.numbers.clone() };
    let all = start(&mut look, &Contract { names: c.names, bounds: bounds(vec![], vec![]), exist: vec![] });
    // What the type asks for itself is so for each that there is: shown by who names the type.
    for t in &c.exist {
        if let Kind::Adt(a, args) = *t.put(&all, c.bounds.types) {
            look.assume(&names.adt(a).contract, args);
        }
    }
    // Shown where the impl is chosen: these are only about what a type is, and that is looked at there without lifetimes.
    look.assume(&Contract { names: c.names, bounds: bounds(plain, vec![]), exist: c.exist.clone() }, &all);
    let rest = c.bounds.preds.iter().copied().filter(|p| !is_plain(p)).collect();
    look.show(&Contract { names: c.names, bounds: bounds(rest, c.bounds.outlives.clone()), exist: vec![] }, &all);
    let mut seen: Vec<Ty> = vec![];
    c.exist.iter().for_each(|t| t.walk(&mut |t| if t.is_life() && !t.has(FOR) {
        if seen.contains(&t) || !matches!(*t, Kind::Param(..)) {
            look.never("this has to be for any lifetimes".into());
        }
        seen.push(t);
    }));
    end(&mut look, || "nobody looks at lifetimes to see whether this impl is meant".into());
}
/// A function of an impl can do what its trait says. `whys` knows here what that function counts on in the trait.
pub fn check_does(i: u32, f: u32, names: &dyn Names, whys: Whys) {
    let it = names.imp(i);
    let Some((t, args)) = it.of else { return };
    let tr = names.trait_(t);
    let Some(name) = it.fns.iter().find(|x| x.1 == f).map(|x| x.0) else { return };
    let Some((_, g)) = tr.fns.iter().find(|x| x.0 == name) else { return };
    let (mine, said) = (names.func(f), names.func(*g));
    let mut look = Look::new(names, whys, mine.span);
    // As the trait says it, for this impl: its lifetimes, and then those of the function there.
    let (b, theirs) = (&it.contract.bounds, &said.contract.bounds);
    let types = mine.contract.names;
    let around: Vec<Ty> = it.contract.bounds.lives.iter().map(|_| look.given()).collect();
    let (n, inner) = (tr.contract.bounds.types, tr.contract.bounds.lives.len());
    let own: Vec<Ty> = theirs.lives[inner..].iter().map(|_| look.given()).collect();
    let ours: Vec<Ty> = types[..b.types].iter().chain(&around).copied().collect();
    let args = put_all(args, &ours, b.types);
    let all: Vec<Ty> = args[..n].iter().chain(&types[b.types..]).chain(&args[n..]).chain(&own).copied().collect();
    // Shown by who uses the impl.
    look.assume(&it.contract, &ours);
    // Shown by who calls it, and what the trait asks for itself by `check_impl`.
    look.assume(&said.contract, &all);
    // The one here is used like that.
    let with: Vec<Ty> = types.iter().chain(&around).copied().chain(mine.contract.bounds.lives[around.len()..].iter().map(|_| look.fresh())).collect();
    let (params, ret) = look.call_with(mine, &with);
    let to = look.norm_all(&put_all(said.params, &all, theirs.types));
    to.iter().zip(params).for_each(|(a, b)| look.relate(*a, b, 1));
    let to = look.norm(said.ret.put(&all, theirs.types));
    // If the trait only says which traits it has, then what this returns has to have those.
    look.hides = Some(*g);
    look.relate(ret, to, 1);
    look.show_hidden(*g);
    end(&mut look, || format!("in `{}`, `{name}` is said to work for other lifetimes than this does", tr.name));
}
/// The types in a struct or enum can exist. Whoever uses it counts on that.
pub fn check_adt(a: u32, names: &dyn Names, whys: Whys) {
    let it = names.adt(a);
    let mut look = Look::new(names, whys, it.span);
    let all = start(&mut look, &it.contract);
    for t in it.fields.iter().flatten() {
        look.exists(t.put(&all, it.contract.bounds.types));
    }
    end(&mut look, || "something in this may not last as long as it has to".into());
}
