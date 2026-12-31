//! Puts all functions and data together into a program: one for Linux, or one that UEFI starts.
use crate::{asm::*, defs::*, emit, globals::*, ir::Gid, layout::layout, marks, mono::*, util::*, whole};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    /// Where it is in memory.
    Linux(u64),
    Efi,
    /// WebAssembly, which `wasm.rs` puts together, with at most so many MB of memory.
    Web(Option<u32>),
}
/// Where the start is, where a check that failed ends, and the list of all checks.
struct Own {
    start: u32,
    fail: u32,
    fail_index: u32,
}
const PAGE: u64 = 4096;

struct Part {
    g: Gid,
    size: u64,
    align: u64,
    /// It's zero, so it doesn't have to be in the file.
    empty: bool,
}

/// Something that others compiled and put together, such as the vault. It only needs an address.
pub struct Piece {
    /// Its parts: from where to where, how much of that is there, what may be done with it (4 read, 2 write, 1 run).
    parts: Vec<(u64, u64, u64, u32)>,
    bytes: Vec<u8>,
    names: Map<String, u64>,
    /// Where it holds addresses within itself, and which.
    links: Vec<(u64, u64)>,
    /// The file that it was read from.
    pub file: Vec<u8>,
}
impl Piece {
    /// Reads a program in the ELF format that can be anywhere in memory.
    pub fn read(f: &[u8]) -> Option<Piece> {
        let n = |at: u64, size: usize| -> Option<u64> {
            let mut b = [0; 8];
            b[..size].copy_from_slice(f.get(at as usize..(at as usize).checked_add(size)?)?);
            Some(u64::from_le_bytes(b))
        };
        if f.get(..4)? != b"\x7fELF" {
            return None;
        }
        let mut me = Piece { parts: vec![], bytes: vec![], names: Map::default(), links: vec![], file: f.to_vec() };
        for i in 0..n(56, 2)? {
            let h = n(32, 8)? + i * 56;
            if n(h, 4)? != 1 {
                continue;
            }
            let (how, from, at, there, size) = (n(h + 4, 4)?, n(h + 8, 8)?, n(h + 16, 8)?, n(h + 32, 8)?, n(h + 40, 8)?);
            let how = (how & 4 | how & 2 | how & 1) as u32;
            me.bytes.resize(me.bytes.len().max((at + there) as usize), 0);
            me.bytes[at as usize..(at + there) as usize].copy_from_slice(f.get(from as usize..(from + there) as usize)?);
            me.parts.push((at, at + there, at + size, how));
        }
        for i in 0..n(60, 2)? {
            let h = n(40, 8)? + i * 64;
            let (kind, from, size, link) = (n(h + 4, 4)?, n(h + 24, 8)?, n(h + 32, 8)?, n(h + 40, 4)?);
            if kind == 2 {
                let texts = n(n(40, 8)? + link * 64 + 24, 8)?;
                for e in (from..from + size).step_by(24) {
                    // Only what it offers to others.
                    if n(e + 4, 1)? >> 4 == 1 && n(e + 6, 2)? != 0 {
                        let t = f.get((texts + n(e, 4)?) as usize..)?;
                        let t = &t[..t.iter().position(|b| *b == 0)?];
                        me.names.insert(String::from_utf8_lossy(t).into(), n(e + 8, 8)?);
                    }
                }
            }
            if kind == 4 {
                for e in (from..from + size).step_by(24) {
                    // Addresses of its own are the only kind it may need.
                    if n(e + 8, 8)? != 8 {
                        return None;
                    }
                    me.links.push((n(e, 8)?, n(e + 16, 8)?));
                }
            }
        }
        Some(me)
    }
}

/// How a function is right before it becomes instructions.
pub fn settled(f: &crate::ir::Func) -> crate::ir::Func {
    let mut f = f.clone();
    crate::opt::settle_well(&mut f, &World::default());
    f
}
/// Makes the code of every function that anything leads to, and says what there is, in the order in which it's found from
/// the start. That's always the same.
pub fn gather<C: Send + Sync + 'static>(roots: &[Gid], emit: impl std::ops::Fn(&crate::ir::Func, Gid) -> C + Sync, leads: impl std::ops::Fn(&C) -> Vec<Gid> + Sync) -> (Vec<Gid>, Map<Gid, C>) {
    let codes: std::sync::Mutex<Map<Gid, C>> = Default::default();
    let to: std::sync::Mutex<Map<Gid, Vec<Gid>>> = Default::default();
    let seen: std::sync::Mutex<Set<Gid>> = Default::default();
    let mut start = vec![];
    for g in roots {
        if seen.lock().unwrap().insert(*g) {
            start.push(*g);
        }
    }
    spread(start, |g, more| {
        let mut next = vec![];
        if let Global::Code(_) = get(g) {
            let c = emit(&whole::made(g).unwrap_or_else(|| panic!("`{}` was never made", name(g))), g);
            next.extend(leads(&c));
            codes.lock().unwrap().insert(g, c);
        } else {
            whole::each_that_it_leads_to(g, &mut |h| next.push(h));
        }
        let mut seen = seen.lock().unwrap();
        more.extend(next.iter().copied().filter(|h| seen.insert(*h)));
        drop(seen);
        to.lock().unwrap().insert(g, next);
    });
    let to = to.into_inner().unwrap();
    let mut order = vec![];
    let mut seen: Set<Gid> = Set::default();
    let mut todo: Vec<Gid> = roots.iter().rev().copied().collect();
    while let Some(g) = todo.pop() {
        if seen.insert(g) {
            order.push(g);
            todo.extend(to[&g].iter().rev().copied().filter(|g| !seen.contains(g)));
        }
    }
    (order, codes.into_inner().unwrap())
}
/// Each check: what, where in the text of its file's name, how long that is, and the line. And then those names.
pub fn site_table(sites: &[(u8, Span)]) -> (Vec<u8>, Vec<u8>) {
    let (mut table, mut text) = (Vec::with_capacity(sites.len() * 16), vec![]);
    let mut names: Map<&str, u32> = Map::default();
    for (what, s) in sites {
        let (n, line, _) = s.place();
        let n = short(n);
        let at = *names.entry(n).or_insert_with(|| {
            text.extend_from_slice(n.as_bytes());
            (text.len() - n.len()) as u32
        });
        for x in [*what as u32, at, n.len() as u32, line] {
            table.extend_from_slice(&x.to_le_bytes());
        }
    }
    (table, text)
}

pub fn link(roots: &[Gid], target: Target, with: &[Piece], kept: &crate::keep::Kept) -> Vec<u8> {
    if let Target::Web(_) = target {
        unreachable!("`wasm::link` makes these, which can be several files");
    }
    let (order, codes) = gather(roots, |f, g| kept.code(f, || emit::emit(settled(f), g)), |c| c.needs.iter().filter_map(|n| if let Need::Near(g, ..) = n.1 { Some(g) } else { None }).collect());
    let mut parts: [Vec<Part>; 3] = Default::default();
    let mut foreign: Vec<(Gid, usize, u64)> = vec![];
    for g in &order {
        match get(*g) {
            Global::Code(_) => parts[0].push(Part { g: *g, size: codes[g].bytes.len() as u64, align: 16, empty: false }),
            Global::Data(b) => parts[1].push(Part { g: *g, size: b.bytes.len() as u64, align: b.align as u64, empty: false }),
            Global::Static(s) => {
                let t = const_ty(s);
                let l = layout(t);
                let b = whole::static_value(s).unwrap();
                let empty = b.links.is_empty() && b.bytes.iter().all(|b| *b == 0);
                let fixed = !konst(s).ast.mutable && crate::run::never_changes_even_behind_a_ref(t);
                parts[if fixed && !empty { 1 } else { 2 }].push(Part { g: *g, size: l.size, align: l.align.max(b.align as u64), empty });
            }
            Global::Seldom(..) | Global::LeftBySeldom => unreachable!("only a page is split"),
            Global::Foreign(s) => match with.iter().position(|p| p.names.contains_key(s.str())) {
                Some(p) => foreign.push((*g, p, with[p].names[s.str()])),
                None => error(Span(0), format!("nothing here has the name `{s}`")),
            },
        }
    }
    if failed() {
        return vec![];
    }
    // What doesn't have to be in the file comes last.
    parts[2].sort_by_key(|p| p.empty);

    let base: u64 = if let Target::Linux(at) = target { at } else { 0x1_4000_0000 };
    let mut a = Asm::default();
    let check = code(Inst::Fn(lang_fn("check_failed"), &[]));
    let own = own_code(&mut a, target, check);
    let sites: Vec<(u8, Span)> = parts[0].iter().flat_map(|p| codes[&p.g].sites.iter().copied()).collect();
    let (checks, file_names) = site_table(&sites);
    // The addresses of everything.
    let mut at: Vec<u64> = vec![0; order.iter().max().map_or(0, |g| *g as usize + 1)];
    let mut places = [(0u64, 0u64, 0u64); 3];
    let mut next = PAGE;
    let mut table = 0;
    let mut files = 0;
    for (k, l) in parts.iter().enumerate() {
        let first = next;
        if k == 0 {
            next += a.code.len() as u64;
        }
        if k == 1 {
            // Each check: what, where in the text of its file's name, how long that is, and the line.
            table = next;
            next += sites.len() as u64 * 16;
        }
        let mut full = next;
        for p in l {
            next = next.next_multiple_of(p.align.max(1));
            at[p.g as usize] = next;
            next += p.size;
            if !p.empty {
                full = next;
            }
        }
        if k == 1 {
            files = next;
            next += file_names.len() as u64;
            full = next;
        }
        places[k] = (first, full, next);
        next = next.next_multiple_of(PAGE);
    }
    let mut places: Vec<Place> = places.iter().zip([5, 4, 6]).map(|(p, how)| Place { first: p.0, full: p.1, end: p.2, how }).collect();
    let ends = places[2].full.max(places[1].full);
    // What others made comes after it, but only what this program calls.
    let mut with_at = vec![];
    let called = |k: usize| foreign.iter().any(|f| f.1 == k);
    for (k, p) in with.iter().enumerate() {
        with_at.push(next);
        if !called(k) {
            continue;
        }
        for (first, full, end, how) in &p.parts {
            places.push(Place { first: next + first, full: next + full, end: next + end, how: *how });
        }
        next = places.last().unwrap().end.next_multiple_of(PAGE);
    }
    for (g, p, v) in &foreign {
        at[*g as usize] = with_at[*p] + v;
    }
    let relocs_at = next;
    let marked = marks::ON.load(std::sync::atomic::Ordering::Relaxed);
    if marked {
        // Where `rt.frde` knows them.
        let (first, room) = (marks::HERE - base, parts[0].len() as u64);
        assert!(next <= first, "there is no place for the marks");
        places.push(Place { first, full: first, end: first + room.next_multiple_of(PAGE), how: 6 });
    }

    // Fill in.
    let mut image = vec![0u8; ends as usize];
    let mut relocs: Vec<u32> = vec![];
    for (_, (p, a)) in with.iter().zip(&with_at).enumerate().filter(|(k, _)| called(*k)) {
        image.resize(*a as usize, 0);
        image.extend_from_slice(&p.bytes);
        for (o, to) in &p.links {
            let o = (a + o) as usize;
            image[o..o + 8].copy_from_slice(&(base + a + to).to_le_bytes());
            relocs.push(o as u32);
        }
    }
    image[PAGE as usize..PAGE as usize + a.code.len()].copy_from_slice(&a.code);
    let near = |image: &mut Vec<u8>, p: u64, to: u64, after: u64| {
        let d = (to as i64 - (p + 4 + after) as i64) as i32;
        image[p as usize..p as usize + 4].copy_from_slice(&d.to_le_bytes());
    };
    for (p, n) in &a.needs {
        if let Need::Near(g, off, CountedFrom::BytesAfterThese(after)) = n {
            // The table of checks isn't a thing of the program.
            let to = if *g == u32::MAX { base_of(*off, table, files) } else { at[*g as usize] + *off as u64 };
            near(&mut image, PAGE + *p as u64, to, *after as u64);
        }
    }
    let mut site = 0u32;
    for (i, p) in parts[0].iter().enumerate() {
        let c = &codes[&p.g];
        let s = at[p.g as usize];
        image[s as usize..s as usize + c.bytes.len()].copy_from_slice(&c.bytes);
        for (o, n) in &c.needs {
            let o = s + *o as u64;
            match n {
                Need::Near(g, off, CountedFrom::BytesAfterThese(after)) => near(&mut image, o, (at[*g as usize] as i64 + *off as i64) as u64, *after as u64),
                Need::Near(g, off, CountedFrom::Zero) => {
                    let to = i32::try_from((base + at[*g as usize]) as i64 + *off as i64).expect("the program is where all addresses fit in 31 bits");
                    image[o as usize..o as usize + 4].copy_from_slice(&to.to_le_bytes());
                }
                Need::Site(n) => image[o as usize..o as usize + 4].copy_from_slice(&(site + n).to_le_bytes()),
                Need::Fail(two) => near(&mut image, o, PAGE + if *two { own.fail_index } else { own.fail } as u64, 0),
                Need::Mark => near(&mut image, o, marks::HERE - base + i as u64, 1),
                Need::Line => {}
            }
        }
        site += c.sites.len() as u32;
        // Nothing should ever run into the next one.
        let end = s as usize + c.bytes.len();
        let to = end.next_multiple_of(16).min(places[0].full as usize);
        image[end..to].fill(0xcc);
    }
    for (at, b) in [(table, &checks), (files, &file_names)] {
        image[at as usize..at as usize + b.len()].copy_from_slice(b);
    }
    for p in parts[1].iter().chain(&parts[2]).filter(|p| !p.empty) {
        let b = match get(p.g) {
            Global::Data(b) => b,
            Global::Static(s) => whole::static_value(s).unwrap(),
            _ => unreachable!(),
        };
        let s = at[p.g as usize] as usize;
        image[s..s + b.bytes.len()].copy_from_slice(&b.bytes);
        for (o, g, add) in &b.links {
            let to = base as i64 + at[*g as usize] as i64 + add;
            let o = s + *o as usize;
            image[o..o + 8].copy_from_slice(&to.to_le_bytes());
            relocs.push(o as u32);
        }
    }
    if let Ok(p) = std::env::var("FRDE_MAP") {
        let mut s = String::new();
        for p in parts.iter().flatten() {
            s += &format!("{:x} {} {}\n", base + at[p.g as usize], p.size, name(p.g));
        }
        std::fs::write(p, s).unwrap();
    }
    match target {
        Target::Web(_) => unreachable!(),
        Target::Linux(_) => {
            let mut out = elf(image, base, &places, PAGE + own.start as u64);
            if marked {
                out.extend(marks::list(&order, &codes, with, &a));
            }
            out
        }
        Target::Efi => {
            let f = roots.iter().find(|g| matches!(get(**g), Global::Code(Inst::Fn(f, _)) if func(f).name.sym.str() == "efi_main")).copied();
            let Some(f) = f else {
                error(Span(0), "a program for UEFI starts with a function named `efi_main`");
                stop_if_failed();
                unreachable!()
            };
            pe(image, base, &places, at[f as usize], relocs, relocs_at)
        }
    }
}
fn base_of(n: i32, table: u64, files: u64) -> u64 {
    if n == 0 { table } else { files }
}
/// The few steps that no function of the program can be: the start, and the end of every check that fails.
fn own_code(a: &mut Asm, target: Target, check: Gid) -> Own {
    let start = a.code.len() as u32;
    if let Target::Linux(_) = target {
        a.set(RBP, 0);
        a.mov(8, RDI, RSP);
        a.alu_int(Alu::And, 8, RSP, -16);
        let main = whole::main_fn().map(|m| code(Inst::Fn(m, &[])));
        let begin = code(Inst::Fn(lang_fn("begin"), &[]));
        a.push(RAX);
        a.push(RAX);
        a.call(begin);
        if let Some(m) = main {
            a.call(m);
        }
        let end = code(Inst::Fn(lang_fn("end"), &[]));
        a.call(end);
        a.b(0x0f);
        a.b(0x0b);
    }
    let rest = |a: &mut Asm| {
        // What, a, b, the name of the file, how long that is, and the line.
        a.pop(RAX);
        a.shift_int(4, 8, RAX, 4);
        a.lea(RCX, M { base: Base::G(u32::MAX), index: None, off: 0 });
        a.alu(Alu::Add, 8, RAX, RCX);
        a.load(4, RDI, M::at(RAX, 0));
        a.lea(RCX, M { base: Base::G(u32::MAX), index: None, off: 1 });
        a.load(4, 8, M::at(RAX, 4));
        a.alu(Alu::Add, 8, RCX, 8);
        a.load(4, 8, M::at(RAX, 8));
        a.load(4, 9, M::at(RAX, 12));
    };
    let fail = a.code.len() as u32;
    rest(a);
    a.set(RSI, 0);
    a.set(RDX, 0);
    a.alu_int(Alu::And, 8, RSP, -16);
    a.call(check);
    a.b(0x0f);
    a.b(0x0b);
    let fail_index = a.code.len() as u32;
    rest(a);
    a.pop(RDX);
    a.pop(RSI);
    a.alu_int(Alu::And, 8, RSP, -16);
    a.call(check);
    a.b(0x0f);
    a.b(0x0b);
    Own { start, fail, fail_index }
}

/// A part of the program in memory: from where to where, how much of it is in the file, and what may be done with it.
struct Place {
    first: u64,
    full: u64,
    end: u64,
    how: u32,
}
struct Out(Vec<u8>);
impl Out {
    fn n(&mut self, size: usize, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes()[..size]);
    }
}
fn elf(mut image: Vec<u8>, base: u64, places: &[Place], start: u64) -> Vec<u8> {
    let mut o = Out(vec![0x7f, b'E', b'L', b'F', 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    o.n(2, 2);
    o.n(2, 62);
    o.n(4, 1);
    o.n(8, base + start);
    o.n(8, 64);
    o.n(8, 0);
    o.n(4, 0);
    o.n(2, 64);
    o.n(2, 56);
    o.n(2, places.len() as u64 + 1);
    o.n(2, 0);
    o.n(2, 0);
    o.n(2, 0);
    for Place { first, full, end, how } in places {
        o.n(4, 1);
        o.n(4, *how as u64);
        o.n(8, *first);
        o.n(8, base + first);
        o.n(8, base + first);
        o.n(8, full - first);
        o.n(8, end - first);
        o.n(8, PAGE);
    }
    // Nothing on the stack can be run.
    o.n(4, 0x6474e551);
    o.n(4, 6);
    for _ in 0..5 {
        o.n(8, 0);
    }
    o.n(8, 16);
    image[..o.0.len()].copy_from_slice(&o.0);
    image
}
fn pe(mut image: Vec<u8>, base: u64, places: &[Place], start: u64, mut relocs: Vec<u32>, relocs_at: u64) -> Vec<u8> {
    // The list of addresses that change with where the program is put, by page.
    relocs.sort_unstable();
    let mut list = Out(vec![]);
    let mut i = 0;
    while i < relocs.len() {
        let page = relocs[i] & !4095;
        let n = relocs[i..].iter().take_while(|r| **r & !4095 == page).count();
        list.n(4, page as u64);
        list.n(4, (8 + (n + n % 2) * 2) as u64);
        for r in &relocs[i..i + n] {
            list.n(2, (10 << 12 | r & 4095) as u64);
        }
        if n % 2 == 1 {
            list.n(2, 0);
        }
        i += n;
    }
    if list.0.is_empty() {
        list.n(4, 0);
        list.n(4, 8);
    }
    const FILE: u64 = 512;
    let up = |n: u64| n.next_multiple_of(FILE);
    let mut o = Out(vec![b'M', b'Z']);
    o.0.resize(60, 0);
    o.n(4, 64);
    o.0.extend(b"PE\0\0");
    o.n(2, 0x8664);
    o.n(2, places.len() as u64 + 1);
    o.n(4, 0);
    o.n(8, 0);
    o.n(2, 240);
    o.n(2, 0x22e);
    let sizes = |run: bool| places.iter().filter(|p| (p.how & 1 == 1) == run).map(|p| up(p.full - p.first)).sum::<u64>();
    o.n(2, 0x20b);
    o.n(2, 0);
    o.n(4, sizes(true));
    o.n(4, sizes(false));
    o.n(4, places.iter().map(|p| p.end - p.full).sum());
    o.n(4, start);
    o.n(4, places[0].first);
    o.n(8, base);
    o.n(4, PAGE);
    o.n(4, FILE);
    for _ in 0..4 {
        o.n(4, 0);
    }
    let whole = (relocs_at + list.0.len() as u64).next_multiple_of(PAGE);
    o.n(4, whole);
    o.n(4, FILE * 2);
    o.n(4, 0);
    o.n(2, 10);
    o.n(2, 0x160);
    for n in [1u64 << 20, 1 << 12, 1 << 20, 1 << 12] {
        o.n(8, n);
    }
    o.n(4, 0);
    o.n(4, 16);
    for k in 0..16 {
        if k == 5 {
            o.n(4, relocs_at);
            o.n(4, list.0.len() as u64);
        } else {
            o.n(8, 0);
        }
    }
    let mut at = FILE * 2;
    let mut body = vec![];
    let own = Place { first: relocs_at, full: relocs_at + list.0.len() as u64, end: relocs_at + list.0.len() as u64, how: 0 };
    for Place { first, full, end, how } in places.iter().chain([&own]) {
        let (first, full, end) = (*first, *full, *end);
        let (n, how) = match how {
            0 => (b".reloc\0\0", 0x42000040),
            5 => (b".text\0\0\0", 0x60000020),
            4 => (b".rdata\0\0", 0x40000040),
            _ => (b".data\0\0\0", 0xc0000040u64),
        };
        o.0.extend_from_slice(n);
        o.n(4, (end - first).max(1));
        o.n(4, first);
        o.n(4, up(full - first));
        o.n(4, if full > first { at } else { 0 });
        o.n(8, 0);
        o.n(4, 0);
        o.n(4, how);
        let from = body.len();
        body.extend_from_slice(if first < relocs_at { &image[first as usize..full as usize] } else { &list.0 });
        body.resize(from + up(full - first) as usize, 0);
        at += up(full - first);
    }
    o.0.resize(FILE as usize * 2, 0);
    o.0.append(&mut body);
    image.clear();
    o.0
}
