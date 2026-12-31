use crate::{asm::*, defs::*, emit::Code, globals::{get, Global}, ir::Gid, layout::layout, link::MadeByOthers, mono::Inst, util::*, whole};
use std::sync::OnceLock;

pub use frde_code::EVERY_FUNCTION_MARKS_THAT_IT_WAS_ENTERED as ON;
// WHY: one byte for each function, in pages that nothing else is in.
pub const MARKS_ARE_AT: u64 = 0x1000_0000;
// WHY: it's another one with every new test, and each test has only to do with itself, so it's in no number.
pub static TESTS: OnceLock<Gid> = OnceLock::new();
// WHY: the line that this is given last is in no number, because where a test passed, nobody was told.
pub fn tells_the_line_that_it_is_given_last(g: Gid) -> bool {
    matches!(get(g), Global::Code(Inst::Fn(f, _)) if matches!(func(f).name.sym.str(), "panic_at" | "assert_failed") && module(module(func(f).module).root).name.str() == "std")
}

struct Fnv128(u128);
impl Fnv128 {
    // WHY: how long it is comes first, so that nothing can move from one to the next.
    fn add(&mut self, b: &[u8]) -> &mut Fnv128 {
        for b in (b.len() as u64).to_le_bytes().iter().chain(b) {
            self.0 = (self.0 ^ *b as u128).wrapping_mul(0x0000000001000000000000000000013b);
        }
        self
    }
    fn n(&mut self, n: i64) -> &mut Fnv128 {
        self.add(&n.to_le_bytes())
    }
}
fn sum() -> Fnv128 {
    Fnv128(0x6c62272e07bb014262b821756295c58d)
}

fn different_names_that_stay_when_others_change(order: &[Gid]) -> Map<Gid, String> {
    // WHY: closures are numbered as they're found, so each is named after the function around it.
    let mut fns: Vec<_> = (0..funcs()).map(|f| (func(f).name.span, f)).collect();
    fns.sort_unstable();
    let mut closures: Vec<_> = (0..crate::infer::CLOSURES.len()).map(|c| (crate::infer::CLOSURES.get(c).at, c)).collect();
    closures.sort_unstable();
    let mut inside: Map<usize, u32> = Map::default();
    let closures: Map<u32, String> = closures.into_iter().map(|(at, c)| {
        let around = fns.partition_point(|f| f.0 <= at);
        let n = inside.entry(around).or_default();
        *n += 1;
        (c, format!("{{{n} in {}}}", around.checked_sub(1).map_or(String::new(), |i| path_without_the_crate(func(fns[i].1).module, func(fns[i].1).name.sym))))
    }).collect();
    // WHY: one that has to panic from now on passes when it didn't before.
    let panics: Set<u32> = whole::tests().into_iter().filter(|t| t.1).map(|t| t.0).collect();
    let mut used: Map<String, u32> = Map::default();
    order.iter().filter(|g| !matches!(get(**g), Global::Data(_))).map(|g| {
        let long = crate::globals::name(*g).replace('\n', " ");
        let mut parts = long.split("closure#");
        let mut name = parts.next().unwrap().to_string();
        for p in parts {
            let end = p.find(|c: char| !c.is_ascii_digit()).unwrap_or(p.len());
            name = name + &closures[&p[..end].parse().unwrap()] + &p[end..];
        }
        if let Global::Code(Inst::Fn(f, _)) = get(*g) {
            name = path_without_the_crate(func(f).module, sym(&name)) + if panics.contains(&f) { " has to panic" } else { "" };
        }
        let n = used.entry(name.clone()).or_default();
        *n += 1;
        (*g, if *n == 1 { name } else { format!("{name} {n}") })
    }).collect()
}

struct Look {
    names: Map<Gid, String>,
    // WHY: nobody knows what is entered in what others made, so all of it counts.
    with: u128,
    without_what_it_leads_to: Map<Gid, u128>,
}
impl Look {
    fn own(&mut self, g: Gid) -> u128 {
        if let Some(n) = self.without_what_it_leads_to.get(&g) {
            return *n;
        }
        let mut h = sum();
        // WHY: functions are here only by their names, because each has a mark of its own.
        self.names.get(&g).inspect(|n| drop(h.add(n.as_bytes())));
        match get(g) {
            Global::Data(_) if TESTS.get() == Some(&g) => {}
            Global::Data(b) => drop(h.add(&b.bytes).n(b.align as i64)),
            Global::Static(s) => {
                let l = layout(const_ty(s));
                let changes = konst(s).ast.mutable || !crate::run::never_changes_even_behind_a_ref(const_ty(s));
                h.add(&whole::static_value(s).unwrap().bytes).n(l.size as i64).n(l.align as i64).n(changes as i64);
            }
            Global::Foreign(_) => drop(h.add(&self.with.to_le_bytes())),
            Global::Code(_) | Global::PartOfAFunction(..) | Global::LeftByAPartOfAFunction => {}
        }
        self.without_what_it_leads_to.insert(g, h.0);
        h.0
    }
    fn number_of_the_code(&mut self, h: &mut Fnv128, bytes: &[u8], needs: &[(u32, Need)], sites: &[(u8, Span)]) -> u128 {
        let mut bytes = bytes.to_vec();
        // WHY: it's in the order in which it's found, with where in there that is.
        let mut found: Vec<Gid> = vec![];
        let mut places: Map<Gid, i64> = Map::default();
        let mut place = |g: Gid, found: &mut Vec<Gid>| *places.entry(g).or_insert_with(|| {
            found.push(g);
            found.len() as i64
        });
        for (at, n) in needs {
            h.n(*at as i64);
            match n {
                // WHY: this is the list of checks, in the few steps that no function is.
                Need::Near(u32::MAX, off, _) => h.n(*off as i64),
                Need::Near(g, off, after) => h.n(place(*g, &mut found)).n(*off as i64).n(after.to_byte() as i64),
                Need::NumberOfACheck(n) => h.n(sites[*n as usize].0 as i64),
                Need::WhereChecksFail { with_two_numbers } => h.n(*with_two_numbers as i64),
                Need::MarkOfThisFunction => &mut *h,
                Need::LineOfAPanic => {
                    bytes[*at as usize..*at as usize + 4].fill(0);
                    &mut *h
                }
            };
        }
        h.add(&bytes);
        let mut i = 0;
        while let Some(g) = found.get(i).copied() {
            h.add(&self.own(g).to_le_bytes());
            let b = match get(g) {
                Global::Data(b) if TESTS.get() != Some(&g) => Some(b),
                Global::Static(s) => whole::static_value(s),
                _ => None,
            };
            for (at, to, add) in b.iter().flat_map(|b| &b.links) {
                h.n(*at as i64).n(place(*to, &mut found)).n(*add);
            }
            i += 1;
        }
        h.0
    }
}

// WHY: it stands behind the program, where nothing reads it when it runs. One line for each function, in the order of their marks: its
// number and its name. Before them what runs before any of them, and how all of this is put together. `xtask/src/marks.rs` reads it: where
// all functions that a test enters have the same numbers, the test does the same.
pub fn list(order: &[Gid], codes: &Map<Gid, Code>, with: &[MadeByOthers], start: &Asm) -> Vec<u8> {
    let mut all = sum();
    with.iter().for_each(|p| drop(all.add(&p.file)));
    let mut look = Look { names: different_names_that_stay_when_others_change(order), with: all.0, without_what_it_leads_to: Map::default() };
    let mut h = sum();
    h.add(include_bytes!("link.rs")).add(include_bytes!("marks.rs"));
    let mut out = format!("{:032x} the start\n", look.number_of_the_code(&mut h, &start.code, &start.needs, &[]));
    for (g, c) in order.iter().filter_map(|g| Some((g, codes.get(g)?))) {
        out += &format!("{:032x} {}\n", look.number_of_the_code(&mut sum(), &c.bytes, &c.needs, &c.sites), look.names[g]);
    }
    let size = out.len() as u64;
    [out.as_bytes(), &size.to_le_bytes(), b"frde marks"].concat()
}
