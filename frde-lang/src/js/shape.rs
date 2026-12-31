use crate::{defs::*, layout::*, mono::*, ty::*, util::*};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Looks {
    Empty,
    Whole(Int),
    Part(u8),
    Bool,
    Char,
    Pointer(Ty),
    Function,
    List(Ty, u64),
    Object,
    VariantNumber,
    PartOrNull { of: u32, part: Ty },
    Tagged,
    Unsized,
}

fn variants(t: Ty) -> Vec<u32> {
    let Kind::Adt(a, _) = *t else { return vec![0] };
    (0..adt(a).variants.len() as u32).filter(|v| !field_types_of(t, *v).iter().any(|f| layout(*f).impossible)).collect()
}
pub fn is_empty(t: Ty) -> bool {
    pointer_carries(t) == PointerCarries::Nothing && layout(t).size == 0
}
// WHY: whoever sees `RefCell<dyn A>` has to find the same parts as whoever made it with a type that takes no room.
fn may_be_unsized(t: Ty, g: &Generics) -> bool {
    match *t {
        Kind::Param(i, _) => g.unsized_.get(i as usize) == Some(&true),
        Kind::Str | Kind::Slice(_) | Kind::Dyn(_) => true,
        Kind::Adt(a, args) if adt(a).shape == Shape::Struct => field_types(a)[0].last().is_some_and(|l| may_be_unsized(l.subst(args), g)),
        _ => false,
    }
}
pub fn parts_with_room(t: Ty, v: u32) -> Vec<(usize, Ty)> {
    let tys = field_types_of(t, v);
    let last = tys.len().wrapping_sub(1);
    let last_always = matches!(*t, Kind::Adt(a, _) if adt(a).shape == Shape::Struct && !tys.is_empty() && may_be_unsized(field_types(a)[0][last], &adt(a).generics));
    tys.iter().copied().enumerate().filter(|(i, f)| *i == last && last_always || !is_empty(*f)).collect()
}
pub type NameOfPart = String;
// WHY: JavaScript or our own scripts do something with a part of this name. What ends in `_` is ours too. A name with `$` can't be in a program.
const HAVE_A_MEANING: [&str; 6] = ["__proto__", "then", "is", "o", "k", "w"];
pub fn part_name(t: Ty, v: u32, i: usize) -> NameOfPart {
    if let Kind::Adt(a, _) = *t {
        let f = &adt(a).variants[v as usize].fields[i];
        let n = f.name.str();
        // WHY: two that hold the same can differ in it, so `digest` in names.js leaves it out.
        if f.is_beside_what_it_holds {
            return format!("${n}");
        }
        if !n.starts_with(|c: char| c.is_ascii_digit()) {
            let n = n.trim_start_matches("r#");
            return format!("{n}{}", if n.ends_with('_') || HAVE_A_MEANING.contains(&n) { "$" } else { "" });
        }
    }
    format!("_{i}")
}
fn is_union(t: Ty) -> bool {
    matches!(*t, Kind::Adt(a, _) if adt(a).shape == Shape::Union)
}
type Variant = u32;
pub fn only_part(t: Ty) -> Option<(Variant, usize, Ty)> {
    if !matches!(*t, Kind::Tuple(_) | Kind::Closure(..) | Kind::Adt(..)) {
        return None;
    }
    // WHY: what changes behind a `&` has to be one thing for all who look at it, wherever the value goes.
    if matches!(*t, Kind::Adt(a, _) if adt(a).lang.is_some_and(|l| l.str() == "unsafe_cell")) {
        return None;
    }
    let [v] = variants(t)[..] else { return None };
    match parts_with_room(t, v)[..] {
        [(i, f)] => Some((v, i, f)),
        _ => None,
    }
}
pub fn core(mut t: Ty) -> Ty {
    while let Some((_, _, f)) = only_part(t) {
        t = f;
    }
    t
}
#[derive(Clone, Copy, PartialEq)]
pub enum Around {
    Cell,
    List,
}
// WHY: a cell is an object of its own, so whoever takes one thing for another has to find as many of them there, in the same order.
pub fn cells_and_lists(t: Ty) -> Vec<Around> {
    match *core(t) {
        Kind::Adt(a, args) if adt(a).lang.is_some_and(|l| l.str() == "unsafe_cell") => [vec![Around::Cell], cells_and_lists(args[0])].concat(),
        Kind::Slice(e) | Kind::Array(e, _) => [vec![Around::List], cells_and_lists(e)].concat(),
        _ => vec![],
    }
}
fn can_be_null(mut t: Ty) -> bool {
    loop {
        if is_union(t) || matches!(looks(t), Looks::PartOrNull { .. } | Looks::Empty) {
            return true;
        }
        match only_part(t) {
            Some((_, _, f)) => t = f,
            None => return false,
        }
    }
}
pub fn looks(t: Ty) -> Looks {
    static ALL: Memo<Ty, Looks> = Memo::new();
    if let Some(s) = ALL.get(&t) {
        return s;
    }
    let s = make(core(t));
    ALL.put(t, s)
}
fn make(t: Ty) -> Looks {
    match *t {
        Kind::Str | Kind::Slice(_) | Kind::Dyn(_) => return Looks::Unsized,
        Kind::Adt(..) | Kind::Tuple(_) if pointer_carries(t) != PointerCarries::Nothing => return Looks::Object,
        _ if is_empty(t) => return Looks::Empty,
        _ => {}
    }
    match *t {
        Kind::Int(i) => Looks::Whole(i),
        Kind::Float(b) => Looks::Part(b),
        Kind::Bool => Looks::Bool,
        Kind::Char => Looks::Char,
        Kind::Ref(_, u) | Kind::Ptr(_, u) => Looks::Pointer(u),
        Kind::Fn(..) => Looks::Function,
        Kind::Array(e, n) => {
            let Kind::Const(n) = *n else { unreachable!("{t}") };
            Looks::List(e, n as u64)
        }
        Kind::Adt(a, _) if adt(a).shape == Shape::Enum => {
            let all = variants(t);
            let parts: Vec<Vec<(usize, Ty)>> = all.iter().map(|v| parts_with_room(t, *v)).collect();
            if parts.iter().all(|p| p.is_empty()) {
                return Looks::VariantNumber;
            }
            if let ([_, _], Some(n)) = (&all[..], parts.iter().position(|p| p.len() == 1)) {
                let part = parts[n][0].1;
                if parts[1 - n].is_empty() && !can_be_null(part) {
                    return Looks::PartOrNull { of: all[n], part };
                }
            }
            if all.len() == 1 { Looks::Object } else { Looks::Tagged }
        }
        Kind::Adt(..) | Kind::Tuple(_) | Kind::Closure(..) => Looks::Object,
        _ => unreachable!("{t} in JavaScript"),
    }
}
pub fn variants_that_can_be(t: Ty) -> Vec<u32> {
    variants(t)
}
// WHY: numbers, pointers and functions never change, so two may have the same one.
pub fn has_to_be_copied(t: Ty) -> bool {
    match looks(t) {
        Looks::List(..) | Looks::Object | Looks::Tagged => true,
        Looks::PartOrNull { part, .. } => has_to_be_copied(part),
        _ => false,
    }
}

// WHY: JavaScript gives back memory itself, so of all that a program does when something goes only what someone can see is left.
// Nobody knows yet what a type does that's given later.
pub fn does_something_when_dropped(t: Ty) -> bool {
    static ALL: Memo<Ty, bool> = Memo::new();
    if let Some(b) = ALL.get(&t) {
        return b;
    }
    let mut seen: Set<Ty> = Set::default();
    let mut todo = vec![t];
    let mut does = false;
    while let Some(t) = todo.pop() {
        if does || !seen.insert(t) {
            continue;
        }
        match *t {
            Kind::Param(..) | Kind::Proj(..) | Kind::Opaque(..) | Kind::Dyn(_) => does = true,
            Kind::Slice(e) | Kind::Array(e, _) => todo.push(e),
            Kind::Tuple(_) | Kind::Closure(..) => todo.extend(field_types_of(t, 0)),
            Kind::Adt(a, args) => match adt(a).lang.map_or("", |l| l.str()) {
                "manually_drop" => {}
                "vec" | "box" => todo.push(args[0]),
                _ if adt(a).shape == Shape::Union => {}
                _ if has_a_drop_of_its_own(t) => does = true,
                _ => (0..adt(a).variants.len() as u32).for_each(|v| todo.extend(field_types_of(t, v))),
            },
            _ => {}
        }
    }
    ALL.put(t, does)
}
