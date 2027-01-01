use crate::{arm, asm::*, defs::*, emit, globals::*, ir::Gid, layout::layout, macho, marks, mono::*, util::*, whole};

type AddressInMemory = u64;
type MostMegabytes = u32;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Linux(AddressInMemory),
    Efi,
    Mac,
    Web(Option<MostMegabytes>),
}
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
    is_zero_so_not_in_the_file: bool,
}

pub struct MadeByOthers {
    parts: Vec<Place>,
    bytes: Vec<u8>,
    names: Map<String, u64>,
    addresses_within_itself: Vec<(u64, u64)>,
    pub file: Vec<u8>,
}
impl MadeByOthers {
    pub fn read_elf_that_can_be_anywhere(f: &[u8]) -> Option<MadeByOthers> {
        let n = |at: u64, size: usize| -> Option<u64> {
            let mut b = [0; 8];
            b[..size].copy_from_slice(f.get(at as usize..(at as usize).checked_add(size)?)?);
            Some(u64::from_le_bytes(b))
        };
        if f.get(..4)? != b"\x7fELF" {
            return None;
        }
        let mut me = MadeByOthers { parts: vec![], bytes: vec![], names: Map::default(), addresses_within_itself: vec![], file: f.to_vec() };
        for i in 0..n(56, 2)? {
            let h = n(32, 8)? + i * 56;
            if n(h, 4)? != 1 {
                continue;
            }
            let (how, from, at, there, size) = (n(h + 4, 4)?, n(h + 8, 8)?, n(h + 16, 8)?, n(h + 32, 8)?, n(h + 40, 8)?);
            let may = how as u32 & (MAY_READ | MAY_WRITE | MAY_RUN);
            me.bytes.resize(me.bytes.len().max((at + there) as usize), 0);
            me.bytes[at as usize..(at + there) as usize].copy_from_slice(f.get(from as usize..(from + there) as usize)?);
            me.parts.push(Place { first: at, in_the_file_until: at + there, end: at + size, may });
        }
        for i in 0..n(60, 2)? {
            let h = n(40, 8)? + i * 64;
            let (kind, from, size, link) = (n(h + 4, 4)?, n(h + 24, 8)?, n(h + 32, 8)?, n(h + 40, 4)?);
            if kind == 2 {
                let texts = n(n(40, 8)? + link * 64 + 24, 8)?;
                for e in (from..from + size).step_by(24) {
                    // WHY: only what it offers to others (1), and has itself (not 0).
                    if n(e + 4, 1)? >> 4 == 1 && n(e + 6, 2)? != 0 {
                        let t = f.get((texts + n(e, 4)?) as usize..)?;
                        let t = &t[..t.iter().position(|b| *b == 0)?];
                        me.names.insert(String::from_utf8_lossy(t).into(), n(e + 8, 8)?);
                    }
                }
            }
            if kind == 4 {
                for e in (from..from + size).step_by(24) {
                    // WHY: addresses of its own are the only kind it may need.
                    if n(e + 8, 8)? != 8 {
                        return None;
                    }
                    me.addresses_within_itself.push((n(e, 8)?, n(e + 16, 8)?));
                }
            }
        }
        Some(me)
    }
}

pub fn settled(f: &crate::ir::Func) -> crate::ir::Func {
    let mut f = f.clone();
    crate::opt::settle_well(&mut f, &World::default());
    f
}
// WHY: what there is comes in the order in which it's found from the start, which is always the same.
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
// WHY: each check is what it was, where in the text of its file's name, how long that is, and the line, in 4 bytes each.
// `start_and_end_of_failed_checks` and `own_function` in `layers/code/src/web.rs` make the steps that read it.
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

pub fn link(roots: &[Gid], target: Target, with: &[MadeByOthers], kept: &crate::keep::Kept) -> Vec<u8> {
    if let Target::Web(_) = target {
        unreachable!("`wasm::link` makes these, which can be several files");
    }
    let (order, codes) = gather(roots, |f, g| kept.code(f, || emit::emit(settled(f), g)), |c| c.needs.iter().filter_map(|n| if let Need::Near(g, ..) = n.1 { Some(g) } else { None }).collect());
    let mut parts: [Vec<Part>; 3] = Default::default();
    let mut foreign: Vec<(Gid, usize, u64)> = vec![];
    let mut from_libraries: Vec<(Gid, Sym)> = vec![];
    let page = if target == Target::Mac { macho::PAGE } else { PAGE };
    for g in &order {
        match get(*g) {
            Global::Code(_) => parts[0].push(Part { g: *g, size: codes[g].bytes.len() as u64, align: 16, is_zero_so_not_in_the_file: false }),
            Global::Data(b) => parts[1].push(Part { g: *g, size: b.bytes.len() as u64, align: b.align as u64, is_zero_so_not_in_the_file: false }),
            Global::Static(s) => {
                let t = const_ty(s);
                let l = layout(t);
                let b = whole::static_value(s).unwrap();
                let empty = b.links.is_empty() && b.bytes.iter().all(|b| *b == 0);
                let fixed = !konst(s).ast.mutable && crate::run::never_changes_even_behind_a_ref(t);
                parts[if fixed && !empty { 1 } else { 2 }].push(Part { g: *g, size: l.size, align: l.align.max(b.align as u64), is_zero_so_not_in_the_file: empty });
            }
            Global::PartOfAFunction(..) | Global::LeftByAPartOfAFunction => unreachable!("only a page is split"),
            Global::Foreign(s) => match with.iter().position(|p| p.names.contains_key(s.str())) {
                Some(p) => foreign.push((*g, p, with[p].names[s.str()])),
                None if target == Target::Mac => from_libraries.push((*g, s)),
                None => error(Span(0), format!("nothing here has the name `{s}`")),
            },
        }
    }
    if failed() {
        return vec![];
    }
    // WHY: the file can end before what doesn't have to be in it, if that comes last.
    parts[2].sort_by_key(|p| p.is_zero_so_not_in_the_file);

    let base: u64 = match target {
        Target::Linux(at) => at,
        Target::Mac => macho::BASE,
        _ => 0x1_4000_0000,
    };
    let mut a = Asm::default();
    let check = code(Inst::Fn(lang_fn("check_failed"), &[]));
    let own = if target == Target::Mac {
        let one = |name| code(Inst::Fn(lang_fn(name), &[]));
        let made = arm::start_and_end_of_failed_checks(one("begin"), whole::main_fn().map(|m| code(Inst::Fn(m, &[]))), one("end"), check);
        (a.code, a.needs) = (made.bytes, made.needs);
        Own { start: made.start, fail: made.fail, fail_index: made.fail_index }
    } else {
        start_and_end_of_failed_checks(&mut a, target, check)
    };
    let sites: Vec<(u8, Span)> = parts[0].iter().flat_map(|p| codes[&p.g].sites.iter().copied()).collect();
    let (checks, file_names) = site_table(&sites);
    let mut at: Vec<u64> = vec![0; order.iter().max().map_or(0, |g| *g as usize + 1)];
    let mut places = [(0u64, 0u64, 0u64); 3];
    let mut next = page;
    let mut table = 0;
    let mut files = 0;
    let (mut ways_out, mut table_of_libraries) = (0, 0);
    for (k, l) in parts.iter().enumerate() {
        let first = next;
        if k == 0 {
            next += a.code.len() as u64;
        }
        if k == 1 {
            table = next;
            next += sites.len() as u64 * 16;
        }
        let mut in_the_file_until = next;
        for p in l {
            next = next.next_multiple_of(p.align.max(1));
            at[p.g as usize] = next;
            next += p.size;
            if !p.is_zero_so_not_in_the_file {
                in_the_file_until = next;
            }
        }
        if k == 0 && !from_libraries.is_empty() {
            next = next.next_multiple_of(4);
            ways_out = next;
            for (i, (g, _)) in from_libraries.iter().enumerate() {
                at[*g as usize] = ways_out + i as u64 * arm::SIZE_OF_A_WAY_OUT;
            }
            next += from_libraries.len() as u64 * arm::SIZE_OF_A_WAY_OUT;
            in_the_file_until = next;
        }
        if k == 1 {
            files = next;
            next += file_names.len() as u64;
            table_of_libraries = next.next_multiple_of(8);
            if !from_libraries.is_empty() {
                next = table_of_libraries + from_libraries.len() as u64 * 8;
            }
            in_the_file_until = next;
        }
        places[k] = (first, in_the_file_until, next);
        next = next.next_multiple_of(page);
    }
    let mut places: Vec<Place> = places.iter().zip([MAY_READ_AND_RUN, MAY_READ, MAY_READ | MAY_WRITE]).map(|(p, may)| Place { first: p.0, in_the_file_until: p.1, end: p.2, may }).collect();
    let ends = places[2].in_the_file_until.max(places[1].in_the_file_until);
    // WHY: what others made comes after it, but only what this program calls.
    let mut with_at = vec![];
    let called = |k: usize| foreign.iter().any(|f| f.1 == k);
    for (k, p) in with.iter().enumerate() {
        with_at.push(next);
        if !called(k) {
            continue;
        }
        for Place { first, in_the_file_until, end, may } in &p.parts {
            places.push(Place { first: next + first, in_the_file_until: next + in_the_file_until, end: next + end, may: *may });
        }
        next = places.last().unwrap().end.next_multiple_of(PAGE);
    }
    for (g, p, v) in &foreign {
        at[*g as usize] = with_at[*p] + v;
    }
    let relocs_at = next;
    let marked = marks::ON.load(std::sync::atomic::Ordering::Relaxed);
    if marked {
        // WHY: `rt.frde` knows this place.
        let (first, room) = (marks::MARKS_ARE_AT - base, parts[0].len() as u64);
        assert!(next <= first, "there is no place for the marks");
        places.push(Place { first, in_the_file_until: first, end: first + room.next_multiple_of(PAGE), may: MAY_READ | MAY_WRITE });
    }

    let mut image = vec![0u8; ends as usize];
    let mut relocs: Vec<u32> = vec![];
    for (_, (p, a)) in with.iter().zip(&with_at).enumerate().filter(|(k, _)| called(*k)) {
        image.resize(*a as usize, 0);
        image.extend_from_slice(&p.bytes);
        for (o, to) in &p.addresses_within_itself {
            let o = (a + o) as usize;
            image[o..o + 8].copy_from_slice(&(base + a + to).to_le_bytes());
            relocs.push(o as u32);
        }
    }
    image[page as usize..page as usize + a.code.len()].copy_from_slice(&a.code);
    let near = |image: &mut Vec<u8>, p: u64, to: u64, after: u64| {
        let d = (to as i64 - (p + 4 + after) as i64) as i32;
        image[p as usize..p as usize + 4].copy_from_slice(&d.to_le_bytes());
    };
    for (p, n) in &a.needs {
        if let Need::Near(g, off, CountedFrom::BytesAfterThese(after)) = n {
            // WHY: the table of checks isn't a thing of the program.
            let to = if *g == u32::MAX { base_of(*off, table, files) } else { at[*g as usize] + *off as u64 };
            near(&mut image, page + *p as u64, to, *after as u64);
        }
        if let Need::Near(g, off, how @ (CountedFrom::JumpOnArm | CountedFrom::PageAndPlaceOnArm)) = n {
            let to = if *g == arm::NUMBER_FOR_THE_TABLE_OF_CHECKS { base_of(*off, table, files) } else { at[*g as usize] + *off as u64 };
            put_on_arm(&mut image, *how, page + *p as u64, to);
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
                Need::Near(g, off, how) => put_on_arm(&mut image, *how, o, (at[*g as usize] as i64 + *off as i64) as u64),
                Need::NumberOfACheck(n) if target == Target::Mac => arm::put_number(&mut image, o, site + n),
                Need::WhereChecksFail { with_two_numbers } if target == Target::Mac => arm::put_jump(&mut image, o, page + if *with_two_numbers { own.fail_index } else { own.fail } as u64),
                Need::NumberOfACheck(n) => image[o as usize..o as usize + 4].copy_from_slice(&(site + n).to_le_bytes()),
                Need::WhereChecksFail { with_two_numbers } => near(&mut image, o, PAGE + if *with_two_numbers { own.fail_index } else { own.fail } as u64, 0),
                Need::MarkOfThisFunction => near(&mut image, o, marks::MARKS_ARE_AT - base + i as u64, 1),
                Need::LineOfAPanic => {}
            }
        }
        site += c.sites.len() as u32;
        // WHY: this instruction stops the program, should one ever run past its end.
        let end = s as usize + c.bytes.len();
        let to = end.next_multiple_of(16).min(places[0].in_the_file_until as usize);
        image[end..to].fill(if target == Target::Mac { 0 } else { 0xcc });
    }
    for i in 0..from_libraries.len() as u64 {
        let at = ways_out + i * arm::SIZE_OF_A_WAY_OUT;
        image[at as usize..(at + arm::SIZE_OF_A_WAY_OUT) as usize].copy_from_slice(&arm::way_out(at, table_of_libraries + i * 8));
    }
    for (at, b) in [(table, &checks), (files, &file_names)] {
        image[at as usize..at as usize + b.len()].copy_from_slice(b);
    }
    for p in parts[1].iter().chain(&parts[2]).filter(|p| !p.is_zero_so_not_in_the_file) {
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
        Target::Mac => {
            let mut libraries = vec!["/usr/lib/libSystem.B.dylib".to_string()];
            for (_, name) in &from_libraries {
                if let Some(l) = library_that_has(*name).filter(|l| !libraries.contains(l)) {
                    libraries.push(l);
                }
            }
            let from_libraries = from_libraries.iter().zip(0..).map(|((_, name), i)| macho::FromALibrary { name: name.to_string(), is_written_at: table_of_libraries + i * 8 }).collect();
            places.retain(|p| p.end > p.first);
            macho::write(macho::Program { image, places, start: page + own.start as u64, own_addresses_are_at: relocs, from_libraries, libraries })
        }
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
fn put_on_arm(image: &mut [u8], how: CountedFrom, at: u64, to: u64) {
    if how == CountedFrom::JumpOnArm { arm::put_jump(image, at, to) } else { arm::put_page_and_place(image, at, to) }
}
fn base_of(n: i32, table: u64, files: u64) -> u64 {
    if n == 0 { table } else { files }
}
fn start_and_end_of_failed_checks(a: &mut Asm, target: Target, check: Gid) -> Own {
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
        // WHY: these are what it was, a, b, the name of the file, how long that is, and the line.
        a.pop(RAX);
        a.shift_int(shifts::LEFT, 8, RAX, 4);
        a.lea(RCX, M { base: Base::ThingOfTheProgram(u32::MAX), index: None, off: 0 });
        a.alu(Alu::Add, 8, RAX, RCX);
        a.load_with_zeros_above(4, RDI, M::at(RAX, 0));
        a.lea(RCX, M { base: Base::ThingOfTheProgram(u32::MAX), index: None, off: 1 });
        a.load_with_zeros_above(4, 8, M::at(RAX, 4));
        a.alu(Alu::Add, 8, RCX, 8);
        a.load_with_zeros_above(4, 8, M::at(RAX, 8));
        a.load_with_zeros_above(4, 9, M::at(RAX, 12));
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

pub const MAY_READ: u32 = 4;
const MAY_WRITE: u32 = 2;
const MAY_RUN: u32 = 1;
pub const MAY_READ_AND_RUN: u32 = MAY_READ | MAY_RUN;
pub struct Place {
    pub first: u64,
    pub in_the_file_until: u64,
    pub end: u64,
    pub may: u32,
}
pub struct Out(pub Vec<u8>);
impl Out {
    pub fn n(&mut self, size: usize, v: u64) {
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
    for Place { first, in_the_file_until, end, may } in places {
        o.n(4, 1);
        o.n(4, *may as u64);
        o.n(8, *first);
        o.n(8, base + first);
        o.n(8, base + first);
        o.n(8, in_the_file_until - first);
        o.n(8, end - first);
        o.n(8, PAGE);
    }
    // WHY: nothing on the stack can be run.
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
    let sizes = |run: bool| places.iter().filter(|p| (p.may & MAY_RUN != 0) == run).map(|p| up(p.in_the_file_until - p.first)).sum::<u64>();
    o.n(2, 0x20b);
    o.n(2, 0);
    o.n(4, sizes(true));
    o.n(4, sizes(false));
    o.n(4, places.iter().map(|p| p.end - p.in_the_file_until).sum());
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
    let own = Place { first: relocs_at, in_the_file_until: relocs_at + list.0.len() as u64, end: relocs_at + list.0.len() as u64, may: 0 };
    for Place { first, in_the_file_until, end, may } in places.iter().chain([&own]) {
        let (first, in_the_file_until, end) = (*first, *in_the_file_until, *end);
        let (n, how) = match *may {
            0 => (b".reloc\0\0", 0x42000040),
            MAY_READ_AND_RUN => (b".text\0\0\0", 0x60000020),
            MAY_READ => (b".rdata\0\0", 0x40000040),
            _ => (b".data\0\0\0", 0xc0000040u64),
        };
        o.0.extend_from_slice(n);
        o.n(4, (end - first).max(1));
        o.n(4, first);
        o.n(4, up(in_the_file_until - first));
        o.n(4, if in_the_file_until > first { at } else { 0 });
        o.n(8, 0);
        o.n(4, 0);
        o.n(4, how);
        let from = body.len();
        body.extend_from_slice(if first < relocs_at { &image[first as usize..in_the_file_until as usize] } else { &list.0 });
        body.resize(from + up(in_the_file_until - first) as usize, 0);
        at += up(in_the_file_until - first);
    }
    o.0.resize(FILE as usize * 2, 0);
    o.0.append(&mut body);
    image.clear();
    o.0
}
