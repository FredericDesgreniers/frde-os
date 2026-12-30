//! Puts a program for web pages together, from the WebAssembly that `code` makes of each function.
use crate::{defs::*, globals::*, ir::*, layout::layout, link, mono::*, ty::{Abi, Int, Kind}, util::*, whole};
pub use frde_code::web::*;

/// The memory for the stack comes first, so that one that is too deep stops the program.
const STACK: u64 = 2 << 20;


/// What goes through a function on the border, in or out, has to fit through it. Smaller numbers don't either, because
/// what is above their own bits doesn't mean anything here, and it would there. `Help::Outside` looks at a `usize`.
fn check_border(f: u32) {
    let s = sig(f);
    for t in s.params.iter().chain([&s.ret]) {
        let fits = match **t {
            Kind::Int(i) => matches!(i, Int::I32 | Int::U32 | Int::Usize),
            Kind::Tuple(all) => all.is_empty(),
            Kind::Float(_) | Kind::Never => true,
            // One to a slice also has its length.
            Kind::Ref(..) | Kind::Ptr(..) => layout(*t).size == 8,
            _ => false,
        };
        if !fits {
            error(func(f).name.span, format!("a `{t}` doesn't fit between the program and a web page: a number there is an `i32`, `u32`, `usize`, `f32` or `f64`"));
        }
    }
}

pub fn link(roots: &[Gid], room: Option<u32>) -> Vec<u8> {
    let (order, codes) = link::gather(roots, |f, _| emit(link::settled(f)), |c| c.leads().collect());
    let own = |f| code(Inst::Fn(f, &[]));
    let borders = whole::exports().into_iter().map(|(f, n)| {
        check_border(f);
        (own(f), n)
    }).collect();
    let main = whole::main_fn().map(|m| [lang_fn("begin"), m, lang_fn("end")].map(own));
    put_together(&order, &codes, own(lang_fn("check_failed")), borders, main, room)
}
/// A program of nothing but these, for tests: each is found by its place in the list, by the others, and by the page if it gives nothing back.
pub fn alone(all: Vec<Func>) -> Vec<u8> {
    let n = all.len() as u32;
    let order: Vec<Gid> = (0..n + 1).map(|k| global(Global::Static(k))).collect();
    assert!(order.iter().copied().eq(0..n + 1), "they are the first that have an address");
    let mut codes: Map<Gid, Code> = all.into_iter().map(emit).enumerate().map(|(k, c)| (k as Gid, c)).collect();
    // What is called when a check fails.
    let sig = (vec![I32, I64, I64, I64, I64, I32], vec![]);
    codes.insert(n, Code { sig, locals: vec![], bytes: vec![0, 0x0b], needs: vec![], sites: vec![], imports: vec![] });
    let borders = (0..n).filter(|k| codes[k].sig.1.is_empty()).map(|k| (k, sym(&k.to_string()))).collect();
    put_together(&order, &codes, n, borders, None, None)
}
/// `failed` is called when a check fails, `borders` are for the page, and `main` runs one after the other.
/// Functions that can be added to a program with a limit while it runs.
const ADDED: u64 = 1 << 16;
fn put_together(order: &[Gid], codes: &Map<Gid, Code>, failed: Gid, borders: Vec<(Gid, Sym)>, main: Option<[Gid; 3]>, room: Option<u32>) -> Vec<u8> {
    let mut types: Vec<Wants> = vec![];
    let mut type_of = |s: &Wants| types.iter().position(|t| t == s).unwrap_or_else(|| {
        types.push(s.clone());
        types.len() - 1
    });
    // Imports have the first numbers, then the functions, then our own.
    let mut number: Map<Gid, u64> = Map::default();
    let mut imports: Vec<(Gid, usize)> = vec![];
    let fns: Vec<Gid> = order.iter().copied().filter(|g| codes.contains_key(g)).collect();
    for (g, s) in fns.iter().flat_map(|g| &codes[g].imports) {
        if !number.contains_key(g) {
            number.insert(*g, imports.len() as u64);
            imports.push((*g, type_of(s)));
        }
    }
    for g in order {
        let Global::Foreign(s) = get(*g) else { continue };
        (0..funcs()).filter(|f| func(*f).foreign && func(*f).abi != Abi::Own && func(*f).name.sym == s).for_each(check_border);
        if !number.contains_key(g) || codes.values().any(|c| c.needs.iter().any(|n| matches!(n.1, Need::At(a, _) if a == *g))) {
            error(Span(0), format!("`{s}` can only be called"));
        }
    }
    let first = imports.len() as u64;
    fns.iter().enumerate().for_each(|(i, g)| { number.insert(*g, first + i as u64); });
    let own = first + fns.len() as u64;
    let helps: Vec<(Wants, Vec<u8>, Asm)> = HELP.iter().map(|h| help(*h, failed)).collect();

    // The addresses of everything.
    let mut at: Map<Gid, u64> = Map::default();
    let mut next = STACK;
    let mut image: Vec<u8> = vec![];
    let sites: Vec<(u8, Span)> = fns.iter().flat_map(|g| codes[g].sites.iter().copied()).collect();
    let (table, names) = link::site_table(&sites);
    at.insert(TABLE, next);
    image.extend(&table);
    at.insert(SAID, next + table.len() as u64);
    image.extend(&names);
    let mut blobs: Vec<(u64, &Blob)> = vec![];
    let mut empty = vec![];
    next += image.len() as u64;
    for g in order.iter().filter(|g| !codes.contains_key(g)) {
        let (b, size, align) = match get(*g) {
            Global::Data(b) => (b, b.bytes.len() as u64, b.align as u64),
            Global::Static(s) => {
                let (l, b) = (layout(const_ty(s)), whole::static_value(s).unwrap());
                if b.links.is_empty() && b.bytes.iter().all(|b| *b == 0) {
                    empty.push((*g, l.size, l.align));
                    continue;
                }
                (b, l.size, l.align.max(b.align as u64))
            }
            _ => continue,
        };
        next = next.next_multiple_of(align.max(1));
        at.insert(*g, next);
        image.resize((next - STACK) as usize, 0);
        image.extend(&b.bytes);
        blobs.push((next, b));
        next += size;
    }
    for (g, size, align) in empty {
        next = next.next_multiple_of(align.max(1));
        at.insert(g, next);
        next += size;
    }
    // Functions with an address have a place in the table, where the first one is never used.
    let mut placed: Vec<Gid> = vec![];
    let mut place = |g: Gid| at.get(&g).copied().unwrap_or_else(|| {
        let i = placed.iter().position(|p| *p == g).unwrap_or_else(|| {
            placed.push(g);
            placed.len() - 1
        });
        i as u64 + 1
    });
    for (to, b) in &blobs {
        for (o, g, add) in &b.links {
            let o = (to - STACK) as usize + *o as usize;
            let v = (place(*g) as i64 + add) as u64;
            image[o..o + 8].copy_from_slice(&v.to_le_bytes());
        }
    }

    let mut site = 0;
    let mut bodies = vec![];
    let mut sigs = vec![];
    let mut fill = |s: &Wants, locals: &[u8], bytes: &[u8], needs: &[(u32, Need)], site: u32| {
        sigs.push(type_of(s));
        let (mut b, mut from) = (Vec::with_capacity(bytes.len() + needs.len() * 3), 0);
        for (o, n) in needs {
            b.extend(&bytes[from..*o as usize]);
            from = *o as usize;
            match n {
                Need::Fn(g) => leb(&mut b, number[g]),
                Need::Own(h) => leb(&mut b, own + HELP.iter().position(|x| x == h).unwrap() as u64),
                Need::Type(s) => leb(&mut b, type_of(s) as u64),
                Need::At(g, o) => sleb(&mut b, place(*g) as i64 + o),
                Need::Site(n) => sleb(&mut b, (site + n) as i64),
            }
        }
        b.extend(&bytes[from..]);
        body(&mut bodies, locals, b);
    };
    for g in &fns {
        let c = &codes[g];
        fill(&c.sig, &c.locals, &c.bytes, &c.needs, site);
        site += c.sites.len() as u32;
    }
    for (s, l, a) in &helps {
        fill(s, l, &a.b, &a.needs, 0);
    }
    // The page has 32 bits for an address, and calls these through a function that makes 64 of them.
    for (g, _) in &borders {
        let s = &codes[g].sig;
        let mut a = Asm::default();
        for (i, k) in s.0.iter().enumerate() {
            a.get(i as u32);
            if *k == I64 {
                a.op(0xad);
            }
        }
        a.call(Need::Fn(*g));
        if s.1 == [I64] {
            a.call(Need::Own(Help::Outside));
        }
        a.op(0x0b);
        fill(&outside(s), &[], &a.b, &a.needs, 0);
    }
    if let Some(all) = main {
        let mut a = Asm::default();
        a.i64(0);
        for f in all {
            a.call(Need::Fn(f));
        }
        a.op(0);
        a.op(0x0b);
        fill(&(vec![], vec![]), &[], &a.b, &a.needs, 0);
    }
    let count = sigs.len();

    let mut o = b"\0asm\x01\0\0\0".to_vec();
    signatures(&mut o, &types);
    let mut b = vec![];
    for (g, t) in &imports {
        let Global::Foreign(s) = get(*g) else { unreachable!() };
        words(&mut b, import_from(s).map_or("env", |m| m.str()));
        words(&mut b, s.str());
        b.push(0);
        leb(&mut b, *t as u64);
    }
    section(&mut o, 2, Some(imports.len()), b);
    let mut b = vec![];
    sigs.iter().for_each(|s| leb(&mut b, *s as u64));
    section(&mut o, 3, Some(count), b);
    // How many there are, and with a limit, how many there can be.
    let size = |b: &mut Vec<u8>, now: u64, most: Option<u64>| {
        b.push(most.is_some() as u8);
        leb(b, now);
        most.into_iter().for_each(|m| leb(b, m));
    };
    let mut b = vec![0x70];
    let places = placed.len() as u64 + 1;
    size(&mut b, places, room.map(|_| places + ADDED));
    section(&mut o, 4, Some(1), b);
    let mut b = vec![];
    size(&mut b, next.div_ceil(65536), room.map(|mb| mb as u64 * 16));
    section(&mut o, 5, Some(1), b);
    let mut b = vec![I32, 1, 0x41];
    sleb(&mut b, STACK as i64);
    b.push(0x0b);
    section(&mut o, 6, Some(1), b);
    let mut b = vec![];
    words(&mut b, "memory");
    b.extend([2, 0]);
    for (i, (_, n)) in borders.iter().enumerate() {
        words(&mut b, n.str());
        b.push(0);
        leb(&mut b, own + (HELP.len() + i) as u64);
    }
    if main.is_some() {
        words(&mut b, "main");
        b.push(0);
        leb(&mut b, first + count as u64 - 1);
    }
    // Whoever adds functions while the program runs needs these.
    words(&mut b, "table");
    b.extend([1, 0]);
    words(&mut b, "stack");
    b.extend([3, 0]);
    section(&mut o, 7, Some(borders.len() + 3 + main.is_some() as usize), b);
    if !placed.is_empty() {
        let mut b = vec![0, 0x41, 1, 0x0b];
        leb(&mut b, placed.len() as u64);
        placed.iter().for_each(|g| leb(&mut b, number[g]));
        section(&mut o, 9, Some(1), b);
    }
    section(&mut o, 10, Some(count), bodies);
    let mut b = vec![0, 0x41];
    sleb(&mut b, STACK as i64);
    b.push(0x0b);
    leb(&mut b, image.len() as u64);
    b.extend(image);
    section(&mut o, 11, Some(1), b);
    // What the functions are called, for whoever looks for a mistake.
    if std::env::var("FRDE_NAMES").is_ok() {
        let mut l = vec![];
        leb(&mut l, fns.len() as u64);
        for g in &fns {
            leb(&mut l, number[g]);
            words(&mut l, &name(*g));
        }
        let mut b = vec![];
        words(&mut b, "name");
        b.push(1);
        leb(&mut b, l.len() as u64);
        b.extend(l);
        section(&mut o, 0, None, b);
    }
    o
}
