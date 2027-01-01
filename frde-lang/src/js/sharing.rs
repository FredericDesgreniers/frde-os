use super::*;

// WHY: what a change leaves alone is the same object before and after it. So whoever changes one copies it first, and only what is made by this compiler or the library
// in a way that is known can be there twice.
pub fn may_be_there_twice(t: Ty) -> bool {
    static ALL: Memo<Ty, bool> = Memo::new();
    if let Some(b) = ALL.get(&t) {
        return b;
    }
    ALL.put(t, parts_of(t).is_some())
}
const COPIED_PART_BY_PART: [&str; 9] = ["BTreeMap", "BTreeSet", "VecDeque", "HashMap", "HashSet", "Slot", "Part", "RandomState", "Result"];
fn is_cloned_part_by_part(a: u32) -> bool {
    let it = adt(a);
    if is_from_std(it.module) {
        return matches!(it.lang.map_or("", |l| l.str()), "string" | "option") || COPIED_PART_BY_PART.contains(&it.name.sym.str());
    }
    it.attrs.iter().any(|a| a.name == kw::derive && a.toks.iter().any(|t| t.sym == kw::Clone))
}
fn is_cloned_in_its_own_way(t: Ty) -> bool {
    matches!(*t, Kind::Adt(a, _) if !is_ours(adt(a).module) && !is_cloned_part_by_part(a))
}
// WHY: a clone has no more room than it needs.
pub fn tells_how_much_room(f: u32) -> bool {
    is_from_std(func(f).module) && matches!(func(f).name.sym.str(), "capacity" | "spare_capacity_mut")
}
pub fn is_a_clone_part_by_part(f: u32) -> bool {
    let Owner::Impl(i) = func(f).owner else { return false };
    impl_trait(i).is_some_and(|t| t.0 == t_clone()) && matches!(*impl_ty(i), Kind::Adt(a, _) if is_cloned_part_by_part(a))
}
fn parts_of(t: Ty) -> Option<Set<Ty>> {
    // WHY: whoever goes can change itself as it does.
    if does_something_when_dropped(t) {
        return None;
    }
    let mut seen: Set<Ty> = Set::default();
    let mut todo = vec![t];
    while let Some(t) = todo.pop() {
        if !seen.insert(t) {
            continue;
        }
        match *t {
            _ if is_copy(t) && finds(t, Seen::AsItIs, &|t, how| how == Seen::WhereItCanBeChanged || is_unknown(t) || is_cloned_in_its_own_way(t)) => return None,
            _ if is_copy(t) => todo.extend(if has_to_be_copied(t) { all_fields(t) } else { vec![] }),
            Kind::Str => {}
            Kind::Tuple(l) => todo.extend(l),
            Kind::Array(e, _) | Kind::Slice(e) => todo.push(e),
            Kind::Adt(a, args) => match lang_of(t) {
                "vec" | "box" => todo.push(args[0]),
                _ if !is_cloned_part_by_part(a) => return None,
                _ => todo.extend(all_fields(t)),
            },
            _ => return None,
        }
    }
    Some(seen)
}
fn all_fields(t: Ty) -> Vec<Ty> {
    match *t {
        Kind::Adt(a, _) => (0..adt(a).variants.len() as u32).flat_map(|v| field_types_of(t, v).iter().copied()).collect(),
        Kind::Tuple(_) | Kind::Closure(..) => field_types_of(t, 0).to_vec(),
        Kind::Array(e, _) | Kind::Slice(e) => vec![e],
        _ => vec![],
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Seen {
    AsItIs,
    WhereItCanBeChanged,
}
fn finds(t: Ty, from: Seen, is_one: &dyn std::ops::Fn(Ty, Seen) -> bool) -> bool {
    let mut seen: Set<(Ty, Seen)> = Set::default();
    let mut todo = vec![(t, from)];
    while let Some((t, how)) = todo.pop() {
        if !seen.insert((t, how)) {
            continue;
        }
        if is_one(t, how) {
            return true;
        }
        match *t {
            Kind::Ref(false, u) => todo.push((u, Seen::AsItIs)),
            Kind::Ref(true, u) | Kind::Ptr(_, u) => todo.push((u, Seen::WhereItCanBeChanged)),
            Kind::Adt(_, args) if lang_of(t) == "unsafe_cell" => todo.push((args[0], Seen::WhereItCanBeChanged)),
            Kind::Adt(..) if lang_of(t) == "phantom" => {}
            Kind::Adt(_, args) if matches!(lang_of(t), "vec" | "box") => todo.push((args[0], how)),
            _ => todo.extend(all_fields(t).into_iter().map(|u| (u, how))),
        }
    }
    false
}
pub fn how_to_own_one(t: Ty) -> Option<&'static str> {
    match lang_of(t) {
        _ if !may_be_there_twice(t) => None,
        "vec" => Some("own_list"),
        "box" => Some("own_box"),
        _ => has_to_be_copied(t).then_some("own_object"),
    }
}
// WHY: whoever is given one of them, and isn't made to copy it first, would change it for all.
pub fn gives_one_away(t: Ty) -> bool {
    finds(t, Seen::WhereItCanBeChanged, &|t, how| how == Seen::WhereItCanBeChanged && how_to_own_one(t).is_some())
}
// WHY: nobody knows what a `dyn` from elsewhere keeps.
pub fn can_keep_one(t: Ty) -> bool {
    finds(t, Seen::AsItIs, &|t, how| is_unknown(t) || how == Seen::WhereItCanBeChanged && how_to_own_one(t).is_some())
}
pub fn is_a_raw_one(t: Ty) -> bool {
    match *t {
        Kind::Ref(_, u) => is_a_raw_one(u),
        Kind::Ptr(..) => true,
        Kind::Adt(a, _) => is_from_std(adt(a).module) && matches!(adt(a).name.sym.str(), "NonNull" | "AtomicPtr"),
        _ => false,
    }
}
// WHY: who can tell that a part was copied looks at where it is, so whoever has anything that says so shares nothing. That costs time and is right.
pub fn is_plain_code(t: Ty) -> bool {
    static ALL: Memo<Ty, bool> = Memo::new();
    if let Some(b) = ALL.get(&t) {
        return b;
    }
    let mut seen: Set<Ty> = Set::default();
    let mut todo = vec![t];
    while let Some(t) = todo.pop() {
        if !seen.insert(t) {
            continue;
        }
        match *t {
            _ if is_a_raw_one(t) => return ALL.put(t, false),
            Kind::Ref(_, u) => todo.push(u),
            // WHY: nobody outside of the library sees what it has in there.
            Kind::Adt(a, args) if is_from_std(adt(a).module) => todo.extend(args),
            _ => todo.extend(all_fields(t)),
        }
    }
    ALL.put(t, true)
}
// WHY: what is behind an `Rc` is never a part of anything else, and nobody outside of the library can name it.
fn is_what_counts(t: Ty) -> bool {
    matches!(*t, Kind::Adt(a, _) if is_from_std(adt(a).module) && matches!(adt(a).name.sym.str(), "Inner" | "SharedInner"))
}
// WHY: what is looked at in a signal can't be changed there, so only what can be changed behind a `&` is able to keep one.
pub fn finds_what_can_keep_one(found: Ty) -> bool {
    can_keep_one(if let Kind::Ptr(_, t) = *found { t } else { found })
}
fn is_unknown(t: Ty) -> bool {
    matches!(*t, Kind::Dyn(_))
}
// WHY: one that changes something else as well could keep a part there, and what others are in the middle of changing can't be copied.
fn can_share(t: Ty, change: Ty) -> bool {
    !is_copy(t) && parts_of(t).is_some() && !can_keep_one(change)
}

#[derive(Default)]
pub struct Sharing {
    pub copies_what_it_changes: bool,
    begins: Map<String, (Ty, Ty)>,
    calls: Map<String, Vec<String>>,
    loses_one: Set<String>,
    pub can_not: Set<(Ty, Ty)>,
}
impl Sharing {
    pub fn new(can_not: Set<(Ty, Ty)>) -> Sharing {
        Sharing { can_not, ..Sharing::default() }
    }
    pub fn may_share(&self, t: Ty, by: Ty) -> bool {
        can_share(t, by) && !self.can_not.contains(&(t, by))
    }
    pub fn calls(&mut self, by: &str, n: &str) {
        self.calls.entry(by.to_string()).or_default().push(n.to_string());
    }
    pub fn begins(&mut self, n: String, change: (Ty, Ty)) {
        self.begins.insert(n, change);
    }
    pub fn is_lost_in(&mut self, n: &str) {
        self.loses_one.insert(n.to_string());
    }
    // WHY: what is copied before a write is somewhere else after it, and whoever asks where it is would find out.
    pub fn tells_where(&mut self, n: &str, t: Ty) {
        if !is_what_counts(t) {
            self.loses_one.insert(n.to_string());
        }
    }
    pub fn what_can_not_after_all(&self) -> Option<Set<(Ty, Ty)>> {
        let more: Vec<(Ty, Ty)> = self.begins.iter().filter(|(n, _)| self.reaches_one_that_loses(n)).map(|(_, c)| *c).collect();
        (!more.is_empty()).then(|| self.can_not.iter().copied().chain(more).collect())
    }
    fn reaches_one_that_loses(&self, from: &str) -> bool {
        let mut seen: Set<&str> = Set::default();
        let mut todo = vec![from];
        while let Some(n) = todo.pop() {
            if !seen.insert(n) {
                continue;
            }
            if self.loses_one.contains(n) {
                return true;
            }
            todo.extend(self.calls.get(n).into_iter().flatten().map(|n| n.as_str()).filter(|n| !self.begins.contains_key(*n)));
        }
        false
    }
}
