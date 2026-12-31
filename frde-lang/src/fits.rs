use crate::{defs::*, infer::*, mono::{RETURNS_A_TYPE_WITH_ITSELF_IN_IT, type_behind_impl_trait, type_behind_impl_trait_in_own_body, with_unknowns_for_impl_traits}, ty::*, util::*};

fn infer_inside_impl(i: u32) -> Infer {
    let mut cx = Infer::new(impl_preds(i).clone());
    cx.may_be_unsized = impl_(i).generics.unsized_.clone();
    cx.work_out_types_of_traits_in_env();
    cx
}
fn all_have_to_hold(cx: &mut Infer, all: impl IntoIterator<Item = Pred>, at: Span, why: &dyn std::ops::Fn() -> String) {
    for p in all {
        cx.need(p, at);
    }
    let wrong = cx.settle();
    for (p, _) in &wrong {
        error(at, format!("{}, but {}", show_pred(&cx.full_pred(*p)), why()));
    }
    if wrong.is_empty() && !cx.pending.is_empty() {
        error(at, format!("it can't be seen here whether this holds: {}", why()));
    }
    cx.pending.clear();
}
fn types_in_it_have_to_fit(cx: &mut Infer, t: Ty, at: Span) {
    let mut preds = vec![];
    let mut without_a_size = None;
    t.walk(&mut |t| match *t {
        Kind::Adt(a, args) => {
            preds.extend(adt_preds(a).iter().map(|p| p.subst(args)));
            for (x, free) in args.iter().zip(&adt(a).generics.unsized_) {
                if !free && !cx.is_sized(*x) {
                    without_a_size = Some(*x);
                }
            }
        }
        Kind::Array(e, _) | Kind::Slice(e) if !cx.is_sized(e) => without_a_size = Some(e),
        _ => {}
    });
    if let Some(x) = without_a_size {
        error(at, format!("`{x}` can't be used here, because its size isn't known"));
    }
    if !preds.is_empty() {
        all_have_to_hold(cx, preds, at, &|| format!("`{t}` needs that"));
    }
}

pub fn check_adt(a: u32) {
    let it = adt(a);
    let mut names: Set<Sym> = Set::default();
    for v in &it.variants {
        if it.shape == Shape::Enum && !names.insert(v.name.sym) {
            error(v.name.span, format!("there are two variants with the name `{}`", v.name.sym));
        }
        let mut fields: Set<Sym> = Set::default();
        for f in &v.fields {
            if !fields.insert(f.name) {
                error(f.ast.span, format!("there are two fields with the name `{}`", f.name));
            }
        }
    }
    no_name_twice(&it.generics);
    if it.lang.is_some_and(|l| l.str() == "phantom") {
        return;
    }
    let mut cx = Infer::new(adt_preds(a).clone());
    cx.may_be_unsized = it.generics.unsized_.clone();
    cx.work_out_types_of_traits_in_env();
    let mut used = vec![false; it.generics.names.len()];
    let last = it.variants.last().map_or(0, |v| v.fields.len());
    for (v, tys) in it.variants.iter().zip(field_types(a)) {
        for (n, (f, t)) in v.fields.iter().zip(tys).enumerate() {
            t.walk(&mut |t| if let Kind::Param(i, _) = *t { if let Some(u) = used.get_mut(i as usize) { *u = true } });
            types_in_it_have_to_fit(&mut cx, *t, f.ast.span);
            if !cx.is_sized(*t) && (it.shape != Shape::Struct || n + 1 < last) {
                error(f.ast.span, "only the last field of a struct can be of a size that isn't known");
            }
            if it.shape == Shape::Union && !matches!(**t, Kind::Adt(b, _) if adt(b).lang.is_some_and(|l| l.str() == "manually_drop")) {
                let p = Pred::Trait(t_copy(), list(&[*t]));
                all_have_to_hold(&mut cx, [p], f.ast.span, &|| "nobody would know whether to drop it".into());
            }
        }
    }
    for ((n, konst), used) in it.generics.names.iter().zip(used) {
        if !used && !konst {
            error(it.name.span, format!("nothing in here uses `{n}`: a field of the type `PhantomData<{n}>` says what it's for"));
        }
    }
    let me = mk(Kind::Adt(a, it.generics.identity()));
    if stores_another_one(me, a, &mut vec![], 0) {
        error(it.name.span, format!("`{}` would have itself in it, so it would never end: put it in a `Box`", it.name.sym));
    }
}
fn stores_another_one(t: Ty, a: u32, seen: &mut Vec<Ty>, depth: u32) -> bool {
    match *t {
        Kind::Tuple(l) => l.iter().any(|t| stores_another_one(*t, a, seen, depth)),
        Kind::Array(t, _) | Kind::Slice(t) => stores_another_one(t, a, seen, depth),
        Kind::Adt(b, args) => {
            if b == a && depth > 0 || depth > 40 {
                return true;
            }
            if seen.contains(&t) {
                return false;
            }
            seen.push(t);
            field_types(b).iter().flatten().any(|f| stores_another_one(f.subst(args), a, seen, depth + 1))
        }
        _ => false,
    }
}
fn no_name_twice(g: &Generics) {
    for (i, n) in g.names.iter().enumerate() {
        if g.names[..i].iter().any(|m| m.0 == n.0) {
            let at = g.ast.iter().flat_map(|g| g.params).rfind(|p| p.name.sym == n.0).map_or(Span(0), |p| p.name.span);
            error(at, format!("`{}` is already the name of something here", n.0));
        }
    }
}

pub fn check_sig(f: u32) {
    let it = func(f);
    let s = sig(f);
    no_name_twice(&it.generics_without_impl_traits);
    let mut cx = Infer::new(s.preds.clone());
    cx.may_be_unsized = s.generics.unsized_.clone();
    cx.work_out_types_of_traits_in_env();
    for (t, p) in s.params.iter().zip(it.ast.params) {
        types_in_it_have_to_fit(&mut cx, *t, p.ty.span);
        let t = cx.normal(*t, p.ty.span);
        if it.ast.body.is_some() && !cx.is_sized(t) {
            error(p.ty.span, format!("the size of `{t}` isn't known: take a reference to it"));
        }
    }
    if let Some(r) = it.ast.ret {
        types_in_it_have_to_fit(&mut cx, s.ret, r.span);
        let t = cx.normal(s.ret, r.span);
        if it.ast.body.is_some() && !cx.is_sized(t) {
            error(r.span, format!("the size of `{t}` isn't known: return a `Box` of it"));
        }
    }
}

pub fn check_static(c: u32) {
    let it = konst(c);
    if it.is_static && !it.ast.mutable && !it.foreign {
        let ty = const_ty(c);
        all_have_to_hold(&mut Infer::default(), [Pred::Trait(t_sync(), list(&[ty]))], it.ast.ty.span, &|| "every thread can use a static".into());
    }
}
fn how_many_params_are_of_a_trait(f: u32) -> usize {
    if let Owner::Trait(_) = func(f).owner { how_many_params_are_of_what_it_is_in(f) } else { 0 }
}
pub fn check_hidden(f: u32) {
    fn look(t: Ty, of: u32, seen: &mut Vec<Ty>) -> bool {
        let mut found = false;
        t.walk(&mut |t| {
            if let Kind::Opaque(f, n, args) = *t {
                let around = how_many_params_are_of_a_trait(f);
                if f == of && args[..around] == sig(f).generics.identity()[..around] {
                    found = true;
                } else if f != of && around == 0 && !seen.contains(&t) && seen.len() < 200 {
                    seen.push(t);
                    found |= type_behind_impl_trait_in_own_body(f, n).is_some_and(|u| look(u.subst(args), of, seen));
                } else if around > 0 {
                    type_behind_impl_trait(f, n, args);
                }
            }
            if let Kind::Closure(c, args) = *t {
                if !seen.contains(&t) && seen.len() < 200 {
                    seen.push(t);
                    let held = closure(c).holds.get().map_or(&[][..], |l| l);
                    found |= held.iter().any(|u| look(u.subst(args), of, seen));
                }
            }
        });
        found
    }
    let s = sig(f);
    for n in 0..s.returned_impl_traits.len() as u32 {
        if type_behind_impl_trait_in_own_body(f, n).is_some_and(|t| look(t, f, &mut vec![])) {
            error(func(f).name.span, RETURNS_A_TYPE_WITH_ITSELF_IN_IT);
        }
    }
}

pub fn check_impl(i: u32) {
    let it = impl_(i);
    let (me, of) = *impl_head(i);
    no_name_twice(&it.generics);
    if me.has(ERROR) {
        return;
    }
    let mut used = vec![false; it.generics.names.len()];
    let mut see = |t: Ty| {
        t.walk(&mut |t| if let Kind::Param(i, _) = *t { if let Some(u) = used.get_mut(i as usize) { *u = true } });
    };
    see(me);
    of.iter().for_each(|o| o.1.iter().for_each(|t| see(*t)));
    impl_preds(i).iter().for_each(|p| if let Pred::Proj(_, _, _, t) = p { see(*t) });
    impl_preds(i).iter().for_each(|p| if let Pred::Trait(t, l) = p { if is_call(*t) { see(l[1]) } });
    if let Some(n) = used.iter().position(|u| !u) {
        error(it.span, format!("nothing says what `{}` is here", it.generics.names[n].0));
    }
    let mut cx = infer_inside_impl(i);
    types_in_it_have_to_fit(&mut cx, me, it.span);
    let Some((t, args)) = of else {
        return;
    };
    let tr = trait_(t);
    let name = tr.name.sym;
    let lang = tr.lang.map_or("", |l| l.str());
    if it.ast.negative {
        return;
    }
    if tr.ast.is_unsafe && !it.ast.is_unsafe {
        error(it.span, format!("`{name}` promises something that can't be checked, so this has to be an `unsafe impl`"));
    }
    // WHY: `unsafe impl Drop` promises that nothing borrowed is looked at any more.
    if it.ast.is_unsafe && !tr.ast.is_unsafe && lang != "drop" {
        error(it.span, format!("there is nothing unsafe about `{name}`"));
    }
    if !tr.generics.unsized_[0] && !cx.is_sized(me) {
        error(it.span, format!("`{name}` is only for types with a size that is known"));
    }
    let mut preds: Vec<Pred> = supers(t).to_vec();
    preds.extend(&trait_preds(t)[1..]);
    all_have_to_hold(&mut cx, preds.iter().map(|p| p.subst(args)), it.span, &|| format!("`{name}` needs that"));

    for (n, f) in &it.fns {
        if !tr.fns.iter().any(|x| x.0 == *n) {
            error(func(*f).name.span, format!("`{name}` has no function `{n}`"));
        }
    }
    for (n, a, _) in &it.types {
        if !tr.types.iter().any(|x| x.name == *n) {
            error(a.ty.map_or(it.span, |t| t.span), format!("`{name}` has no type `{n}`"));
        }
    }
    for (n, c) in &it.consts {
        let at = konst(*c).name.span;
        let Some((_, d)) = tr.consts.iter().find(|x| x.0 == *n) else {
            error(at, format!("`{name}` has no constant `{n}`"));
            continue;
        };
        let (mine, said) = (cx.normal(const_ty(*c), at), cx.normal(const_ty(*d).subst(args), at));
        if !cx.unify(mine, said) {
            error(at, format!("`{n}` is a `{said}` in `{name}`, and not a `{mine}`"));
        }
    }
    for (n, f) in &tr.fns {
        match it.fns.iter().find(|x| x.0 == *n) {
            Some((_, g)) => has_to_be_as_the_trait_says(*g, *f, i, args),
            None if func(*f).ast.body.is_none() => error(it.span, format!("`{name}` needs a function `{n}`")),
            None => {}
        }
    }
    for (n, c) in &tr.consts {
        if konst(*c).ast.value.is_none() && !it.consts.iter().any(|x| x.0 == *n) {
            error(it.span, format!("`{name}` needs a constant `{n}`"));
        }
    }
    for x in &tr.types {
        let Some((_, a, _)) = it.types.iter().find(|y| y.0 == x.name) else {
            if x.ast.ty.is_none() {
                error(it.span, format!("`{name}` needs a type `{}`", x.name));
            }
            continue;
        };
        let at = a.ty.map_or(it.span, |t| t.span);
        if a.generics.params.len() != x.ast.generics.params.len() {
            error(at, format!("`{}` is generic over something else in `{name}`", x.name));
            continue;
        }
        let Some(ty) = impl_type(i, x.name) else { continue };
        types_in_it_have_to_fit(&mut cx, ty, at);
        if !x.ast.bounds.iter().any(|b| b.has_question_mark) && !cx.is_sized(ty) {
            error(at, format!("the size of `{ty}` isn't known"));
        }
        all_have_to_hold(&mut cx, type_bounds(t, x.name).iter().map(|p| p.subst(args)), at, &|| format!("`{name}` says that of its `{}`", x.name));
    }
    match lang {
        "copy" => {
            if let Kind::Adt(a, with) = *me {
                let all: Vec<Pred> = field_types(a).iter().flatten().map(|f| Pred::Trait(t, list(&[f.subst(with)]))).collect();
                all_have_to_hold(&mut cx, all, it.span, &|| "everything in it has to be".into());
                if impls_for(t_drop(), head_of(me)).next().is_some() {
                    error(it.span, "what does something when it's dropped can't be copied");
                }
            }
        }
        "drop" => {
            // WHY: what a macro declares in a body comes after all impls of `Copy` were checked, so it has to be looked for from this side
            // too.
            if i >= early_impls() && impls_for(t_copy(), head_of(me)).next().is_some() {
                error(it.span, "what can be copied can't do something when it's dropped");
            }
            let Kind::Adt(a, with) = *me else { return error(it.span, "only a struct or an enum can say how it's dropped") };
            let is_for_all = with.iter().enumerate().all(|(i, t)| matches!(**t, Kind::Param(..)) && !with[..i].contains(t));
            if !is_for_all {
                return error(it.span, format!("this has to be for any `{}`, because all are dropped", adt(a).name.sym));
            }
            let mut cx = Infer::new(adt_preds(a).iter().map(|p| p.subst(with)).collect());
            all_have_to_hold(&mut cx, impl_preds(i).iter().copied(), it.span, &|| format!("`{}` doesn't ask for that itself, and all are dropped", adt(a).name.sym));
        }
        _ => {}
    }
}
fn is_call(t: u32) -> bool {
    t == t_fn() || t == t_fn_mut() || t == t_fn_once()
}
fn has_to_be_as_the_trait_says(g: u32, f: u32, i: u32, args: Tys) {
    let (it, said) = (func(g), func(f));
    let (mine, theirs) = (sig(g), sig(f));
    let at = it.name.span;
    let name = it.name.sym;
    if it.ast.first_param_is_self != said.ast.first_param_is_self {
        return error(at, format!("`{name}` {} in the trait", if said.ast.first_param_is_self { "takes a `self`" } else { "takes no `self`" }));
    }
    if mine.params.len() != theirs.params.len() {
        return error(at, format!("`{name}` takes {} in the trait", theirs.params.len()));
    }
    let (outer, around) = (how_many_params_are_of_what_it_is_in(g), how_many_params_are_of_what_it_is_in(f));
    let own = theirs.generics.names.len() - around;
    if mine.generics.names.len() - outer != own {
        return error(at, format!("`{name}` is generic over something else in the trait"));
    }
    if it.ast.is_unsafe && !said.ast.is_unsafe {
        error(at, format!("`{name}` is safe to call in the trait"));
    }
    let args_of_the_traits_fn: Vec<Ty> = args[..around].iter().chain(&mine.generics.identity()[outer..]).copied().collect();
    let mut env = impl_preds(i).clone();
    // WHY: what the trait itself asks for comes first in these, and is left out because the impl has it already.
    let Owner::Trait(t) = said.owner else { return };
    env.extend(theirs.preds[trait_preds(t).len()..].iter().map(|p| p.subst(&args_of_the_traits_fn)));
    let mut cx = Infer::new(env);
    cx.may_be_unsized = impl_(i).generics.unsized_.clone();
    cx.may_be_unsized.extend(theirs.generics.unsized_.get(around..).unwrap_or(&[]));
    cx.work_out_types_of_traits_in_env();
    for (n, (a, b)) in mine.params.iter().zip(theirs.params).enumerate() {
        let (a, b) = (cx.normal(*a, at), cx.normal(b.subst(&args_of_the_traits_fn), at));
        if !cx.unify(a, b) {
            error(it.ast.params[n].ty.span, format!("this is a `{b}` in the trait, and not a `{a}`"));
        }
    }
    let (ret_in_the_trait, _, preds_of_hidden) = with_unknowns_for_impl_traits(&mut cx, f);
    let (a, b) = (cx.normal(mine.ret, at), cx.normal(ret_in_the_trait.subst(&args_of_the_traits_fn), at));
    if cx.unify(a, b) {
        let preds = preds_of_hidden.iter().map(|p| p.subst(&args_of_the_traits_fn));
        all_have_to_hold(&mut cx, preds, it.ast.ret.map_or(at, |r| r.span), &|| format!("the trait says so of what `{name}` returns"));
    } else {
        let b = cx.normal(theirs.ret.subst(&args_of_the_traits_fn), at);
        error(it.ast.ret.map_or(at, |r| r.span), format!("`{name}` returns a `{b}` in the trait, and not a `{a}`"));
    }
    for (n, free) in mine.generics.unsized_.iter().enumerate().skip(outer) {
        if !free && cx.may_be_unsized.get(n) == Some(&true) {
            error(at, format!("`{}` can be without a size in the trait", mine.generics.names[n].0));
        }
    }
    all_have_to_hold(&mut cx, mine.preds.iter().copied(), at, &|| format!("only this `{name}` needs that, and not the one in the trait"));
}

pub fn check_trait(t: u32) {
    no_name_twice(&trait_(t).generics);
    let all: Vec<u32> = impls_for(t, Head::Any).filter(|i| !impl_(*i).ast.negative).collect();
    let mut by: Map<Head, Vec<u32>> = Map::default();
    for i in &all {
        by.entry(head_of(impl_ty(*i))).or_default().push(*i);
    }
    let any = by.get(&Head::Any).cloned().unwrap_or_default();
    for (h, l) in &by {
        for (n, a) in l.iter().enumerate() {
            let rest = if *h == Head::Any { &[][..] } else { &any[..] };
            for b in l[n + 1..].iter().chain(rest) {
                if overlap(*a, *b) {
                    let (x, y) = if impl_(*a).span.0 < impl_(*b).span.0 { (*a, *b) } else { (*b, *a) };
                    error(impl_(y).span, format!("some types would have `{}` twice, because the impl at {} is for them too", trait_(t).name.sym, impl_(x).span));
                }
            }
        }
    }
}
fn overlap(a: u32, b: u32) -> bool {
    let mut cx = Infer::default();
    let x = list(&cx.fresh_args(impl_(a).generics.names.len()));
    let y = list(&cx.fresh_args(impl_(b).generics.names.len()));
    let mut what_it_is_for = |i: u32, with: Tys| list(&impl_trait(i).map_or(&[impl_ty(i)][..], |t| t.1).iter().map(|t| cx.normal(t.subst(with), Span(0))).collect::<Vec<_>>());
    let (p, q) = (what_it_is_for(a, x), what_it_is_for(b, y));
    if !cx.unify_all(p, q) {
        return false;
    }
    for (i, with) in [(a, x), (b, y)] {
        for (t, free) in with.iter().zip(&impl_(i).generics.unsized_) {
            let t = cx.look(*t);
            if !free && !cx.is_sized(t) {
                return false;
            }
        }
        for p in impl_preds(i) {
            if cx.try_and_undo(|c| c.holds(p.subst(with))) == Has::No {
                return false;
            }
        }
    }
    true
}
pub fn check_inherent(h: Head, name: Sym) {
    let all = inherent(h, name);
    for (n, (i, f)) in all.iter().enumerate() {
        for (j, g) in &all[..n] {
            if f != g && overlap(*i, *j) {
                error(func(*f).name.span, format!("there is another `{name}` for this type at {}", func(*g).name.span));
            }
        }
    }
}

pub fn why_there_is_no_dyn(t: u32) -> Option<String> {
    let it = trait_(t);
    if !it.generics.unsized_[0] {
        return Some("it needs a size that is known".into());
    }
    if let Some((n, _)) = it.consts.first() {
        return Some(format!("it has a constant `{n}`"));
    }
    for (n, f) in &it.fns {
        let s = sig(*f);
        if !s.generics.unsized_[0] {
            continue;
        }
        if !func(*f).ast.first_param_is_self {
            return Some(format!("`{n}` has no `self`"));
        }
        if s.generics.names.len() > it.generics.names.len() {
            return Some(format!("`{n}` is generic"));
        }
        if !s.returned_impl_traits.is_empty() {
            return Some(format!("`{n}` returns a type that isn't said"));
        }
        fn names_self_itself(t: Ty) -> bool {
            match *t {
                Kind::Param(0, _) => true,
                Kind::Proj(_, _, args) => args[1..].iter().any(|t| names_self_itself(*t)),
                _ => t.parts().iter().any(|t| names_self_itself(*t)),
            }
        }
        if s.params[1..].iter().chain([&s.ret]).any(|t| names_self_itself(*t)) {
            return Some(format!("`{n}` works with a `Self`, which can be of any type"));
        }
    }
    supers(t).iter().find_map(|p| if let Pred::Trait(s, a) = p { (*a[0] == Kind::Param(0, kw::Self_)).then(|| why_there_is_no_dyn(*s)).flatten() } else { None })
}
fn type_that_a_dyn_has_to_say(t: u32, binds: &[Sym]) -> Option<Sym> {
    let of = supers(t).iter().filter_map(|p| if let Pred::Trait(s, _) = p { Some(*s) } else { None });
    let known: Vec<Sym> = supers(t).iter().filter_map(|p| if let Pred::Proj(_, n, ..) = p { Some(*n) } else { None }).chain(binds.iter().copied()).collect();
    let mine = trait_(t).types.iter().filter(|x| !known.contains(&x.name) && x.ast.generics.params.is_empty()).map(|x| x.name).next();
    mine.or_else(|| of.into_iter().find_map(|s| type_that_a_dyn_has_to_say(s, &known)))
}
pub fn check_dyn(t: u32, binds: &[Sym], at: Span) {
    if let Some(why) = why_there_is_no_dyn(t) {
        return error(at, format!("there is no `dyn {}`, because {why}", trait_(t).name.sym));
    }
    if let Some(n) = type_that_a_dyn_has_to_say(t, binds) {
        error(at, format!("this has to say what `{n}` is: `dyn {}<{n} = ..>`", trait_(t).name.sym));
    }
}
