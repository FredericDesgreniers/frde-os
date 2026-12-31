use crate::{ast::Name, defs::*, infer::{as_ctor, closure}, mono::{put, Inst}, ty::*, util::*};
use std::{cell::{Cell, RefCell}, sync::Mutex};

#[derive(Clone, Copy)]
pub enum Step {
    Into(Ty),
    BehindImplTraitOf(u32),
}
const MOST_STEPS: u32 = 2000;
thread_local! {
    static STEPS: RefCell<Vec<Step>> = const { RefCell::new(vec![]) };
    static MOST_STEPS_FROM_HERE: Cell<u32> = const { Cell::new(0) };
}

// WHY: an answer says how many steps it took, because another thread may have remembered it. So whether there are too many never
// depends on who was first.
pub struct Steps<K: 'static, V: 'static>(Memo<K, (V, u32)>);
impl<K: std::hash::Hash + Eq, V: Clone> Steps<K, V> {
    pub const fn new() -> Steps<K, V> {
        Steps(Memo::new())
    }
    pub fn get(&self, k: &K) -> Option<V> {
        let (v, steps) = self.0.get(k)?;
        there_are_more(steps);
        Some(v)
    }
    pub fn get_or_make(&self, k: K, step: Option<Step>, make: impl FnOnce() -> V) -> V {
        self.get_or_try(k, step, || Some(make())).unwrap()
    }
    pub fn get_or_try(&self, k: K, step: Option<Step>, make: impl FnOnce() -> Option<V>) -> Option<V> {
        if let Some(v) = self.get(&k) {
            return Some(v);
        }
        let before = MOST_STEPS_FROM_HERE.replace(0);
        if let Some(s) = step {
            STEPS.with_borrow_mut(|l| l.push(s));
            there_are_more(0);
        }
        let v = make();
        if step.is_some() {
            STEPS.with_borrow_mut(|l| l.pop());
        }
        let steps = MOST_STEPS_FROM_HERE.replace(before) + step.is_some() as u32;
        there_are_more(steps);
        Some(self.0.put(k, (v?, steps)).0)
    }
}
fn there_are_more(steps: u32) {
    MOST_STEPS_FROM_HERE.set(MOST_STEPS_FROM_HERE.get().max(steps));
    STEPS.with_borrow(|l| if l.len() as u32 + steps > MOST_STEPS { stop_because_it_never_ends(l) });
}
fn is_from_std(module_: u32) -> bool {
    crate_named(kw::std) == Some(module(module_).root)
}
fn first_place_in(t: Ty) -> Option<Span> {
    let mut first: Option<Span> = None;
    t.walk(&mut |t| {
        let at = match *t {
            Kind::Closure(c, _) => closure(c).at,
            Kind::FnDef(f, _) if as_ctor(f).is_none() && !is_from_std(func(f).module) => func(f).name.span,
            _ => return,
        };
        first = Some(first.map_or(at, |f| if f.0 <= at.0 { f } else { at }));
    });
    first
}
pub const RETURNS_ITSELF: &str = "what this returns would have itself in it, or always another one, so it would never end: return a `Box<dyn ..>`";
fn stop_because_it_never_ends(steps: &[Step]) -> ! {
    // WHY: how it came to where it goes on without an end says nothing about why, and nor does what it happens to be in at the limit.
    let over_and_over = &steps[steps.len() / 2..=steps.len() * 3 / 4];
    let hides = over_and_over.iter().filter_map(|s| if let Step::BehindImplTraitOf(f) = *s { Some(func(f).name.span) } else { None });
    if let Some(at) = hides.min_by_key(|s| s.0) {
        stop_with_error(at, RETURNS_ITSELF.into());
    }
    let types = || over_and_over.iter().filter_map(|s| if let Step::Into(t) = *s { Some(t) } else { None });
    let own = types().filter_map(|t| if let Kind::Adt(a, _) = *t { Some(adt(a)) } else { None }).filter(|a| !is_from_std(a.module));
    if let Some(a) = own.min_by_key(|a| a.name.span.0) {
        stop_with_error(a.name.span, format!("`{}` would have itself in it, or always another one, so it would never end: put it in a `Box`", a.name.sym));
    }
    let at = types().filter_map(first_place_in).min_by_key(|s| s.0).unwrap_or(Span(0));
    stop_with_error(at, "a type with this in it would have itself in it, or always another one, so it would never end: put it in a `Box`".into())
}

fn in_it(t: Ty) -> Vec<Vec<Ty>> {
    match *t {
        Kind::Tuple(l) => vec![l.to_vec()],
        Kind::Array(e, _) | Kind::Slice(e) => vec![vec![e]],
        Kind::Closure(c, args) => vec![closure(c).holds.get().unwrap().iter().map(|t| put(*t, args)).collect()],
        Kind::Adt(a, args) => field_types(a).iter().map(|l| l.iter().map(|t| put(*t, args)).collect()).collect(),
        _ => vec![],
    }
}
pub fn fields(t: Ty) -> &'static [Vec<Ty>] {
    static ALL: Steps<Ty, &'static [Vec<Ty>]> = Steps::new();
    if !matches!(*t, Kind::Tuple(_) | Kind::Array(..) | Kind::Slice(_) | Kind::Closure(..) | Kind::Adt(..)) {
        return &[];
    }
    ALL.get_or_make(t, Some(Step::Into(t)), || {
        let l = in_it(t);
        l.iter().flatten().for_each(|t| {
            fields(*t);
        });
        keep_all(l)
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum MadeForManyTypes {
    Fn(u32),
    Const(u32),
    Drop(u32),
}
const MOST_TYPES_FOR_ONE: usize = 2000;
type TypesOfEach = Map<MadeForManyTypes, (Name, Set<Tys>)>;
static TYPES_OF_EACH: Mutex<Option<TypesOfEach>> = Mutex::new(None);
pub fn count_the_types_it_is_made_for(i: Inst) {
    let (what, types, module, name) = match i {
        Inst::Fn(f, l) => (MadeForManyTypes::Fn(f), l, func(f).module, func(f).name),
        Inst::ConstOrStartOfStatic(c, l) => (MadeForManyTypes::Const(c), l, konst(c).module, konst(c).name),
        Inst::DropInPlace(t) => {
            let Kind::Adt(a, l) = *t else { return };
            (MadeForManyTypes::Drop(a), l, adt(a).module, adt(a).name)
        }
        _ => return,
    };
    if types.is_empty() || is_from_std(module) {
        return;
    }
    let how_many = {
        let mut all = TYPES_OF_EACH.lock().unwrap();
        let (_, of_this) = all.get_or_insert_with(Map::default).entry(what).or_insert_with(|| (name, Set::default()));
        of_this.insert(types);
        of_this.len()
    };
    if how_many > MOST_TYPES_FOR_ONE {
        stop_because_of_its_many_types(name);
    }
}
fn stop_because_of_its_many_types(name: Name) -> ! {
    stop_with_error(name.span, format!("`{}` is needed for too many different types or numbers: maybe something leads to itself with another one each time", name.sym))
}
pub fn stop_because_there_is_no_room_for_all_it_needs() -> ! {
    let most_types = TYPES_OF_EACH.lock().unwrap().iter().flatten().map(|(_, (name, types))| (types.len(), std::cmp::Reverse(name.span.0), *name)).max_by_key(|(n, at, _)| (*n, *at));
    match most_types {
        Some((_, _, name)) => stop_because_of_its_many_types(name),
        None => stop_with_error(Span(0), "this program needs more functions and data than fit".into()),
    }
}
