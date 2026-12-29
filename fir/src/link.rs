//! Puts all functions and data together into a program: one for Linux, or one that UEFI starts.
use crate::{asm::*, defs::*, emit::{self, Code}, globals::*, ir::Gid, layout::layout, mono::*, util::*, whole};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Linux,
    Efi,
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

pub fn link(roots: &[Gid], target: Target) -> Vec<u8> {
    // Every function that anything leads to.
    static CODE: Memo<Gid, &'static Code> = Memo::new();
    static SEEN: Memo<Gid, ()> = Memo::new();
    let start: Vec<Gid> = roots.iter().copied().filter(|g| SEEN.get(g).is_none()).collect();
    start.iter().for_each(|g| drop(SEEN.put(*g, ())));
    let lock = std::sync::Mutex::new(());
    spread(start, |g, more| {
        let mut to = vec![];
        match get(g) {
            Global::Code(_) => {
                let mut f = whole::optimised(g).unwrap_or_else(|| panic!("`{}` was never made", name(g))).clone();
                crate::opt::settle(&mut f);
                let c = keep(emit::emit(f, g));
                CODE.put(g, c);
                to.extend(c.needs.iter().filter_map(|n| if let Need::Near(g, ..) = n.1 { Some(g) } else { None }));
            }
            _ => whole::leads(g, &mut |h| to.push(h)),
        }
        for h in to {
            if SEEN.get(&h).is_none() {
                let _l = lock.lock().unwrap();
                if SEEN.get(&h).is_none() {
                    SEEN.put(h, ());
                    more.push(h);
                }
            }
        }
    });
    // In the order in which they are found from the start, which is always the same.
    let mut order = vec![];
    let mut seen: Set<Gid> = Set::default();
    let mut todo: Vec<Gid> = roots.iter().rev().copied().collect();
    while let Some(g) = todo.pop() {
        if !seen.insert(g) {
            continue;
        }
        order.push(g);
        let mut next = vec![];
        match CODE.get(&g) {
            Some(c) => next.extend(c.needs.iter().filter_map(|n| if let Need::Near(g, ..) = n.1 { Some(g) } else { None })),
            None => whole::leads(g, &mut |h| next.push(h)),
        }
        next.reverse();
        todo.extend(next.into_iter().filter(|g| !seen.contains(g)));
    }
    let mut parts: [Vec<Part>; 3] = Default::default();
    for g in &order {
        match get(*g) {
            Global::Code(_) => parts[0].push(Part { g: *g, size: CODE.get(g).unwrap().bytes.len() as u64, align: 16, empty: false }),
            Global::Data(b) => parts[1].push(Part { g: *g, size: b.bytes.len() as u64, align: b.align as u64, empty: false }),
            Global::Static(s) => {
                let t = const_ty(s);
                let l = layout(t);
                let b = whole::static_value(s).unwrap();
                let empty = b.links.is_empty() && b.bytes.iter().all(|b| *b == 0);
                let fixed = !konst(s).ast.mutable && crate::run::frozen(t);
                parts[if fixed && !empty { 1 } else { 2 }].push(Part { g: *g, size: l.size, align: l.align.max(b.align as u64), empty });
            }
            Global::Foreign(s) => error(Span(0), format!("nothing here has the name `{s}`")),
        }
    }
    stop_if_failed();
    // What doesn't have to be in the file comes last.
    parts[2].sort_by_key(|p| p.empty);

    let base: u64 = if target == Target::Linux { 0x400000 } else { 0x1_4000_0000 };
    let mut a = Asm::default();
    let check = code(Inst::Fn(lang_fn("check_failed"), &[]));
    let own = own_code(&mut a, target, check);
    let sites: Vec<(u8, Span)> = parts[0].iter().flat_map(|p| CODE.get(&p.g).unwrap().sites.iter().copied()).collect();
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
            let mut names: Vec<&str> = vec![];
            for (_, s) in &sites {
                let n = s.place().0;
                if !names.contains(&n) {
                    names.push(n);
                    next += n.len() as u64;
                }
            }
            full = next;
        }
        places[k] = (first, full, next);
        next = next.next_multiple_of(PAGE);
    }
    let relocs_at = next;

    // Fill in.
    let mut image = vec![0u8; places[2].1.max(places[1].1) as usize];
    let mut relocs: Vec<u32> = vec![];
    image[PAGE as usize..PAGE as usize + a.code.len()].copy_from_slice(&a.code);
    let near = |image: &mut Vec<u8>, p: u64, to: u64, after: u64| {
        let d = (to as i64 - (p + 4 + after) as i64) as i32;
        image[p as usize..p as usize + 4].copy_from_slice(&d.to_le_bytes());
    };
    for (p, n) in &a.needs {
        if let Need::Near(g, off, after) = n {
            // The table of checks isn't a thing of the program.
            let to = if *g == u32::MAX { base_of(*off, table, files) } else { at[*g as usize] + *off as u64 };
            near(&mut image, PAGE + *p as u64, to, *after as u64);
        }
    }
    let mut site = 0u32;
    for p in &parts[0] {
        let c = CODE.get(&p.g).unwrap();
        let s = at[p.g as usize];
        image[s as usize..s as usize + c.bytes.len()].copy_from_slice(&c.bytes);
        for (o, n) in &c.needs {
            let o = s + *o as u64;
            match n {
                Need::Near(g, off, after) => near(&mut image, o, (at[*g as usize] as i64 + *off as i64) as u64, *after as u64),
                Need::Site(n) => image[o as usize..o as usize + 4].copy_from_slice(&(site + n).to_le_bytes()),
                Need::Fail(two) => near(&mut image, o, PAGE + if *two { own.fail_index } else { own.fail } as u64, 0),
            }
        }
        site += c.sites.len() as u32;
        // Nothing should ever run into the next one.
        let end = s as usize + c.bytes.len();
        let to = end.next_multiple_of(16).min(places[0].1 as usize);
        image[end..to].fill(0xcc);
    }
    let mut names: Map<&str, u64> = Map::default();
    let mut end = files;
    for (i, (what, s)) in sites.iter().enumerate() {
        let (n, line, _) = s.place();
        let o = *names.entry(n).or_insert_with(|| {
            image[end as usize..end as usize + n.len()].copy_from_slice(n.as_bytes());
            end += n.len() as u64;
            end - n.len() as u64 - files
        });
        let mut e = [0u8; 16];
        e[..4].copy_from_slice(&(*what as u32).to_le_bytes());
        e[4..8].copy_from_slice(&(o as u32).to_le_bytes());
        e[8..12].copy_from_slice(&(n.len() as u32).to_le_bytes());
        e[12..].copy_from_slice(&line.to_le_bytes());
        let t = table as usize + i * 16;
        image[t..t + 16].copy_from_slice(&e);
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
    if let Ok(p) = std::env::var("FIR_MAP") {
        let mut s = String::new();
        for p in parts.iter().flatten() {
            s += &format!("{:x} {} {}\n", base + at[p.g as usize], p.size, name(p.g));
        }
        std::fs::write(p, s).unwrap();
    }
    match target {
        Target::Linux => elf(image, base, &places, PAGE + own.start as u64),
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
    if target == Target::Linux {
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

struct Out(Vec<u8>);
impl Out {
    fn n(&mut self, size: usize, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes()[..size]);
    }
}
fn elf(mut image: Vec<u8>, base: u64, places: &[(u64, u64, u64); 3], start: u64) -> Vec<u8> {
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
    o.n(2, 4);
    o.n(2, 0);
    o.n(2, 0);
    o.n(2, 0);
    for (k, (first, full, end)) in places.iter().enumerate() {
        o.n(4, 1);
        o.n(4, [5, 4, 6][k]);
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
fn pe(mut image: Vec<u8>, base: u64, places: &[(u64, u64, u64); 3], start: u64, mut relocs: Vec<u32>, relocs_at: u64) -> Vec<u8> {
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
    o.n(2, 4);
    o.n(4, 0);
    o.n(8, 0);
    o.n(2, 240);
    o.n(2, 0x22e);
    let sizes: Vec<u64> = places.iter().map(|p| up(p.1 - p.0)).collect();
    o.n(2, 0x20b);
    o.n(2, 0);
    o.n(4, sizes[0]);
    o.n(4, sizes[1] + sizes[2]);
    o.n(4, places[2].2 - places[2].1);
    o.n(4, start);
    o.n(4, places[0].0);
    o.n(8, base);
    o.n(4, PAGE);
    o.n(4, FILE);
    for _ in 0..4 {
        o.n(4, 0);
    }
    let whole = (relocs_at + list.0.len() as u64).next_multiple_of(PAGE);
    o.n(4, 0);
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
    let names: [(&[u8; 8], u64); 4] = [(b".text\0\0\0", 0x60000020), (b".rdata\0\0", 0x40000040), (b".data\0\0\0", 0xc0000040), (b".reloc\0\0", 0x42000040)];
    for (k, (n, how)) in names.iter().enumerate() {
        let (first, full, end) = if k < 3 { places[k] } else { (relocs_at, relocs_at + list.0.len() as u64, relocs_at + list.0.len() as u64) };
        o.0.extend_from_slice(*n);
        o.n(4, (end - first).max(1));
        o.n(4, first);
        o.n(4, up(full - first));
        o.n(4, if full > first { at } else { 0 });
        o.n(8, 0);
        o.n(4, 0);
        o.n(4, *how);
        let from = body.len();
        if k < 3 { body.extend_from_slice(&image[first as usize..full as usize]) } else { body.extend_from_slice(&list.0) }
        body.resize(from + up(full - first) as usize, 0);
        at += up(full - first);
    }
    o.0.resize(FILE as usize * 2, 0);
    o.0.append(&mut body);
    image.clear();
    o.0
}
