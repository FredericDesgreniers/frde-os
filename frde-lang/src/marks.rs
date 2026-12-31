//! For programs that run tests: which functions each test enters, and what each function does, as a number. Whoever
//! knows both can say whether a test still does exactly what it did. `xtask/src/marks.rs` does, and `rt.frde` keeps the marks.
//!
//! What a function leads to is in its number: all data, however far away, and other functions by a name that only one
//! thing in a program has. So where all functions that a test enters have the same numbers, it does the same.
use crate::{asm::*, defs::*, emit::Code, globals::{get, Global}, ir::Gid, layout::layout, link::Piece, mono::Inst, util::*, whole};
use std::sync::OnceLock;

pub use frde_code::MARKS as ON;
/// Where the marks are: one byte for each function, in pages that nothing else is in.
pub const HERE: u64 = 0x1000_0000;
/// The list of all tests, which is another one with every new test. Each has only to do with itself.
pub static TESTS: OnceLock<Gid> = OnceLock::new();
/// Whether this tells the line that it's given last. That's in no number, because where a test passed, nobody was told.
pub fn panics(g: Gid) -> bool {
    matches!(get(g), Global::Code(Inst::Fn(f, _)) if matches!(func(f).name.sym.str(), "panic_at" | "assert_failed") && module(module(func(f).module).root).name.str() == "std")
}

/// The FNV hash of 128 bits.
struct Sum(u128);
impl Sum {
    /// How long it is comes first, so that nothing can move from one to the next.
    fn add(&mut self, b: &[u8]) -> &mut Sum {
        for b in (b.len() as u64).to_le_bytes().iter().chain(b) {
            self.0 = (self.0 ^ *b as u128).wrapping_mul(0x0000000001000000000000000000013b);
        }
        self
    }
    fn n(&mut self, n: i64) -> &mut Sum {
        self.add(&n.to_le_bytes())
    }
}
fn sum() -> Sum {
    Sum(0x6c62272e07bb014262b821756295c58d)
}

/// Names that no two things here share, and that stay the same when something else changes.
fn names(order: &[Gid]) -> Map<Gid, String> {
    // Closures are numbered as they're found, so each is named after the function around it.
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
    // One that has to panic from now on passes when it didn't before.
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
    /// All of what others made. Nobody knows what is entered in there.
    with: u128,
    /// What everything is by itself, without what it leads to.
    own: Map<Gid, u128>,
}
impl Look {
    fn own(&mut self, g: Gid) -> u128 {
        if let Some(n) = self.own.get(&g) {
            return *n;
        }
        let mut h = sum();
        // Functions only by their names, because each has a mark of its own.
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
            Global::Code(_) | Global::Seldom(..) | Global::LeftBySeldom => {}
        }
        self.own.insert(g, h.0);
        h.0
    }
    /// The number of this code.
    fn of(&mut self, h: &mut Sum, bytes: &[u8], needs: &[(u32, Need)], sites: &[(u8, Span)]) -> u128 {
        let mut bytes = bytes.to_vec();
        // All that it leads to, in the order in which it's found, and where in there that is.
        let mut found: Vec<Gid> = vec![];
        let mut places: Map<Gid, i64> = Map::default();
        let mut place = |g: Gid, found: &mut Vec<Gid>| *places.entry(g).or_insert_with(|| {
            found.push(g);
            found.len() as i64
        });
        for (at, n) in needs {
            h.n(*at as i64);
            match n {
                // The list of checks, in the few steps that no function is.
                Need::Near(u32::MAX, off, _) => h.n(*off as i64),
                Need::Near(g, off, after) => h.n(place(*g, &mut found)).n(*off as i64).n(after.to_byte() as i64),
                Need::Site(n) => h.n(sites[*n as usize].0 as i64),
                Need::Fail(two) => h.n(*two as i64),
                Need::Mark => &mut *h,
                Need::Line => {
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

/// What stands behind the program, where nothing reads it when it runs. One line for each function, in the order of
/// their marks: its number and its name. Before them what runs before any of them, and how all of this is put together.
pub fn list(order: &[Gid], codes: &Map<Gid, Code>, with: &[Piece], start: &Asm) -> Vec<u8> {
    let mut all = sum();
    with.iter().for_each(|p| drop(all.add(&p.file)));
    let mut look = Look { names: names(order), with: all.0, own: Map::default() };
    let mut h = sum();
    h.add(include_bytes!("link.rs")).add(include_bytes!("marks.rs"));
    let mut out = format!("{:032x} the start\n", look.of(&mut h, &start.code, &start.needs, &[]));
    for (g, c) in order.iter().filter_map(|g| Some((g, codes.get(g)?))) {
        out += &format!("{:032x} {}\n", look.of(&mut sum(), &c.bytes, &c.needs, &c.sites), look.names[g]);
    }
    let size = out.len() as u64;
    [out.as_bytes(), &size.to_le_bytes(), b"frde marks"].concat()
}
