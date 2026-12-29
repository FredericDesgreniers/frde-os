//! For programs that run tests: which functions each test enters, and what each function does, as a number. Whoever
//! knows both can say whether a test still does exactly what it did. `xtask/src/marks.rs` does, and `rt.frde` keeps the marks.
//!
//! Two programs in which a test's functions have the same numbers do the same in it: whatever a function leads to
//! is in its number, by a name that only one thing in a program has. A function that isn't entered can be anything.
use crate::{asm::Need, defs::*, emit::Code, globals::{get, name as name_of, Global}, ir::{Blob, Gid}, layout::layout, link::Piece, mono::Inst, util::*, whole};
use std::sync::atomic::AtomicBool;

/// Whether every function says that it's entered.
pub static ON: AtomicBool = AtomicBool::new(false);
/// What the program calls the marks, and where they end.
pub const HERE: [&str; 2] = ["frde_marks", "frde_marks_end"];
/// The last bytes of a program that has them, after how long the list before it is.
const LAST: &[u8] = b"frde marks";

/// Data that a program is the same without, and what it is: where in the source something panics, because only a panic
/// says that, and then the test isn't one that passed. And the list of all tests, because each has only to do with itself.
pub static ASIDE: Memo<Gid, &'static str> = Memo::new();

/// The FNV hash of 128 bits, one byte after the other.
#[derive(Clone, Copy)]
struct Sum(u128);
impl Sum {
    fn new() -> Sum {
        Sum(0x6c62272e07bb014262b821756295c58d)
    }
    /// How long it is comes first, so that nothing can move from one to the next.
    fn add(&mut self, b: &[u8]) {
        for b in (b.len() as u64).to_le_bytes().iter().chain(b) {
            self.0 = (self.0 ^ *b as u128).wrapping_mul(0x0000000001000000000000000000013b);
        }
    }
    fn n(&mut self, n: i64) {
        self.add(&n.to_le_bytes())
    }
}

/// Names that stay the same when something else changes, and that no two things here share.
fn names(order: &[Gid]) -> Map<Gid, String> {
    let mut out = Map::default();
    let mut used: Map<String, u32> = Map::default();
    let panics: Set<u32> = whole::tests().into_iter().filter(|t| t.1).map(|t| t.0).collect();
    for g in order {
        if matches!(get(*g), Global::Data(_)) {
            continue;
        }
        let mut name = stable(&name_of(*g));
        if let Global::Code(Inst::Fn(f, _)) = get(*g) {
            // It passes when it wouldn't have before.
            let turned = if panics.contains(&f) { " has to panic" } else { "" };
            name = format!("{}{turned}", path_in_crate(func(f).module, sym(&name)));
        }
        let n = used.entry(name.clone()).or_insert(0);
        *n += 1;
        out.insert(*g, if *n == 1 { name } else { format!("{name} {n}") });
    }
    out
}
/// Closures are numbered as they're found, so each is named after the function around it.
fn stable(name: &str) -> String {
    let mut parts = name.split("closure#");
    let mut out = parts.next().unwrap().to_string();
    for p in parts {
        let end = p.find(|c: char| !c.is_ascii_digit()).unwrap_or(p.len());
        out += &closure(p[..end].parse().unwrap());
        out += &p[end..];
    }
    out.replace('\n', " ")
}
fn closure(n: u32) -> String {
    use crate::infer::CLOSURES;
    static ALL: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    let all = ALL.get_or_init(|| {
        let mut fns: Vec<(Span, u32)> = (0..funcs()).map(|f| (func(f).name.span, f)).collect();
        fns.sort_unstable();
        let mut order: Vec<u32> = (0..CLOSURES.len()).collect();
        order.sort_by_key(|c| (CLOSURES.get(*c).at, *c));
        let mut out = vec![String::new(); order.len()];
        let (mut around, mut n) = (usize::MAX, 0);
        for c in order {
            let i = fns.partition_point(|f| f.0 <= CLOSURES.get(c).at);
            n = if i == around { n + 1 } else { 0 };
            around = i;
            let f = i.checked_sub(1).map_or(String::new(), |i| path_in_crate(func(fns[i].1).module, func(fns[i].1).name.sym));
            out[c as usize] = format!("{{{f} {n}}}");
        }
        out
    });
    all[n as usize].clone()
}

struct Look<'a> {
    names: Map<Gid, String>,
    codes: &'a Map<Gid, Code>,
    /// All of what others made.
    with: u128,
    /// What data is by itself, without what it leads to.
    data: Map<Gid, u128>,
}
impl Look<'_> {
    fn own(&mut self, g: Gid) -> u128 {
        if let Some(n) = self.data.get(&g) {
            return *n;
        }
        let mut h = Sum::new();
        let mut blob = |b: &Blob| {
            h.add(&b.bytes);
            h.n(b.align as i64);
        };
        match get(g) {
            Global::Data(_) if ASIDE.get(&g).is_some() => h.add(ASIDE.get(&g).unwrap().as_bytes()),
            Global::Data(b) => blob(b),
            Global::Static(s) => {
                blob(whole::static_value(s).unwrap());
                let t = const_ty(s);
                let l = layout(t);
                h.n(l.size as i64);
                h.n(l.align as i64);
                h.n((konst(s).ast.mutable || !crate::run::frozen(t)) as i64);
                h.add(self.names[&g].as_bytes());
            }
            // Others made it, so nobody knows what is entered in there.
            Global::Foreign(s) => {
                h.add(s.str().as_bytes());
                h.add(&self.with.to_le_bytes());
            }
            Global::Code(_) => h.add(self.names[&g].as_bytes()),
        }
        self.data.insert(g, h.0);
        h.0
    }
    /// All that these places lead to, but only the names of functions, because those have a mark of their own.
    fn leads(&mut self, h: &mut Sum, needs: &[(u32, Need)], sites: &[(u8, Span)]) {
        let mut found: Vec<Gid> = vec![];
        let mut at: Map<Gid, i64> = Map::default();
        let mut number = |g: Gid| {
            *at.entry(g).or_insert_with(|| {
                found.push(g);
                found.len() as i64
            })
        };
        for (o, n) in needs {
            h.n(*o as i64);
            match n {
                Need::Near(u32::MAX, off, _) => h.n(*off as i64),
                Need::Near(g, off, after) => {
                    h.n(number(*g));
                    h.n(*off as i64);
                    h.n(*after as i64);
                }
                // Which line it's in only matters once it fails, and then the test does.
                Need::Site(n) => h.n(sites[*n as usize].0 as i64),
                Need::Fail(two) => h.n(*two as i64),
                Need::Mark => {}
            }
        }
        let mut i = 0;
        while i < found.len() {
            let g = found[i];
            let b = match get(g) {
                Global::Data(b) => Some(b),
                Global::Static(s) => whole::static_value(s),
                _ => None,
            };
            let b = b.filter(|_| ASIDE.get(&g).is_none());
            for (o, to, add) in b.iter().flat_map(|b| &b.links) {
                let n = *at.entry(*to).or_insert_with(|| {
                    found.push(*to);
                    found.len() as i64
                });
                h.n(*o as i64);
                h.n(n);
                h.n(*add);
            }
            h.add(&self.own(g).to_le_bytes());
            i += 1;
        }
    }
}

/// One line for each function, in the order of their marks: its number and its name. The first line is what runs before
/// any of them, and how all of this is put together. It's behind the program, where nothing reads it when it runs.
pub fn list(order: &[Gid], codes: &Map<Gid, Code>, with: &[Piece], start: &crate::asm::Asm) -> Vec<u8> {
    let mut all = Sum::new();
    with.iter().for_each(|p| all.add(&p.file));
    let mut look = Look { names: names(order), codes, with: all.0, data: Map::default() };
    let mut h = Sum::new();
    h.add(include_str!("link.rs").as_bytes());
    h.add(include_str!("marks.rs").as_bytes());
    h.add(&start.code);
    look.leads(&mut h, &start.needs, &[]);
    let mut out = format!("{:032x} the start\n", h.0);
    for g in order.iter().filter(|g| matches!(get(**g), Global::Code(_))) {
        let c = &look.codes[g];
        let mut h = Sum::new();
        h.add(&c.bytes);
        look.leads(&mut h, &c.needs, &c.sites);
        out += &format!("{:032x} {}\n", h.0, look.names[g]);
    }
    let mut out = out.into_bytes();
    out.extend_from_slice(&(out.len() as u64).to_le_bytes());
    out.extend_from_slice(LAST);
    out
}
