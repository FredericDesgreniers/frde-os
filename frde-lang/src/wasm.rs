use frde_code::seldom::{self, Part, ROOM_FOR_ONE};
use crate::{defs::*, globals::*, ir::*, layout::layout, link, mono::*, ty::{Abi, Int, Kind}, util::*, whole};
pub use frde_code::web::*;

// WHY: the stack is the first thing in memory, so going too deep ends below 0 and stops the program, and writes over nothing.
const BYTES_FOR_THE_STACK: u64 = 2 << 20;

// WHY: in both directions, a whole number has to fit in the 32 bits that the page has for one. A smaller one can have anything above its
// own bits here, and the page would read that too. `Help::Outside` checks a `usize`.
fn check_border(f: u32) {
    let s = sig(f);
    for t in s.params.iter().chain([&s.ret]) {
        let fits = match **t {
            Kind::Int(i) => matches!(i, Int::I32 | Int::U32 | Int::Usize),
            Kind::Tuple(all) => all.is_empty(),
            Kind::Float(_) | Kind::Never => true,
            // WHY: an address of a slice is two numbers, with its length.
            Kind::Ref(..) | Kind::Ptr(..) => layout(*t).size == 8,
            _ => false,
        };
        if !fits {
            error(func(f).name.span, format!("a `{t}` doesn't fit between the program and a web page: a number there is an `i32`, `u32`, `usize`, `f32` or `f64`"));
        }
    }
}

/// Its place in the order in which they are found, which is always the same for the same source. A name isn't: closures are only numbered.
type WhichFunction = usize;
/// How a program for a page is put into files.
#[derive(Default)]
pub enum Files {
    #[default]
    One,
    /// Each block of each function notes in memory that it ran, from what is exported as `ran` on. The section `blocks` has a line for
    /// each function, with how many it has and its name.
    OneThatTellsWhatRan,
    /// The first has these blocks of these functions, and all data that they can reach. The second has everything else, and goes on where one of
    /// these functions leaves them.
    FirstWith(Map<WhichFunction, Set<B>>),
}
pub struct Made {
    pub first: Vec<u8>,
    pub rest: Option<Vec<u8>>,
}

pub fn link(roots: &[Gid], room: Option<u32>, files: &Files) -> Made {
    let (order, codes) = link::gather(roots, |f, _| emit_and_tell(link::settled(f), matches!(files, Files::OneThatTellsWhatRan)), |c| c.leads().collect());
    let own = |f| code(Inst::Fn(f, &[]));
    let borders = whole::exports().into_iter().map(|(f, n)| {
        check_border(f);
        (own(f), n)
    }).collect();
    let main = whole::main_fn().map(|m| [lang_fn("begin"), m, lang_fn("end")].map(own));
    put_together(&order, &codes, own(lang_fn("check_failed")), borders, main, room, files)
}
// WHY: each is found by its place in the list, by the others, and by the page if it gives nothing back.
pub fn program_of_only_these(all: Vec<Func>) -> Vec<u8> {
    let n = all.len() as u32;
    let order: Vec<Gid> = (0..n + 1).map(|k| global(Global::Static(k))).collect();
    assert!(order.iter().copied().eq(0..n + 1), "they are the first that have an address");
    let mut codes: Map<Gid, Code> = all.into_iter().map(emit).enumerate().map(|(k, c)| (k as Gid, c)).collect();
    let sig_of_failed = (vec![I32, I64, I64, I64, I64, I32], vec![]);
    codes.insert(n, Code { sig: sig_of_failed, locals: vec![], bytes: vec![0, 0x0b], needs: vec![], sites: vec![], imports: vec![], blocks: 0 });
    let borders = (0..n).filter(|k| codes[k].sig.1.is_empty()).map(|k| (k, sym(&k.to_string()))).collect();
    put_together(&order, &codes, n, borders, None, None, &Files::One).first
}
const MOST_FUNCTIONS_ADDED_WHILE_IT_RUNS: u64 = 1 << 16;
const BYTES_OF_A_SITE: usize = 16;

/// A function without what is only called from it now.
struct Cut {
    often: Code,
    seldom: Vec<(Gid, Code)>,
    leaves: u32,
}
impl Cut {
    fn all(first: &[(Gid, &Set<B>)], codes: &Map<Gid, Code>) -> Map<Gid, Cut> {
        let left = global(Global::LeftBySeldom);
        let parts: Vec<Option<(Func, Vec<Part>)>> = each(first, |(g, ran)| {
            let made = whole::made(*g)?;
            let mut f = link::settled(&made);
            ways_of_switches_bring_nothing(&mut f);
            let parts = seldom::parts(&f, ran);
            Some((f, parts))
        });
        let todo: Vec<(Gid, Func, Vec<Part>, Vec<Gid>)> = first.iter().zip(parts).filter_map(|((g, _), x)| {
            let (f, parts) = x?;
            let numbers = (0..parts.len() as u32).map(|k| global(Global::Seldom(*g, k))).collect();
            Some((*g, f, parts, numbers))
        }).collect();
        each(&todo, |(g, f, parts, numbers)| {
            let often = emit(seldom::without(f, parts, numbers, left));
            (often.bytes.len() < codes[g].bytes.len()).then(|| (*g, Cut {
                often,
                seldom: numbers.iter().copied().zip(parts.iter().map(|p| emit(seldom::alone(f, p, left)))).collect(),
                leaves: parts.iter().map(|p| p.leaves()).max().unwrap_or(0),
            }))
        }).into_iter().flatten().collect()
    }
}

/// One file while it's made. What it calls has a number here, or else it's called through its place in the table.
#[derive(Default)]
struct File {
    types: Vec<Wants>,
    number: Map<Gid, u64>,
    imports: Vec<(String, String, usize)>,
    helps_from: u64,
    ran_from: u64,
    sigs: Vec<usize>,
    bodies: Vec<u8>,
}
impl File {
    fn type_of(&mut self, s: &Wants) -> usize {
        self.types.iter().position(|t| t == s).unwrap_or_else(|| {
            self.types.push(s.clone());
            self.types.len() - 1
        })
    }
    fn import(&mut self, from: &str, name: &str, s: &Wants) -> u64 {
        let t = self.type_of(s);
        self.imports.push((from.into(), name.into(), t));
        self.imports.len() as u64 - 1
    }
    fn next(&self) -> u64 {
        (self.imports.len() + self.sigs.len()) as u64
    }
    fn fill(&mut self, s: &Wants, locals: &[u8], bytes: &[u8], needs: &[(u32, Need)], site: u32, sigs: &Map<Gid, &Wants>, place: &mut dyn FnMut(Gid) -> u64) {
        let t = self.type_of(s);
        self.sigs.push(t);
        let (mut b, mut from) = (Vec::with_capacity(bytes.len() + needs.len() * 3), 0);
        for (o, n) in needs {
            b.extend(&bytes[from..*o as usize]);
            from = *o as usize;
            match n {
                Need::Fn(g) => match self.number.get(g) {
                    Some(n) => leb(&mut b, *n),
                    None => {
                        assert_eq!(b.pop(), Some(CALL), "nothing else needs a function");
                        b.push(0x41);
                        sleb(&mut b, place(*g) as i64);
                        b.push(CALL_BY_PLACE);
                        leb(&mut b, self.type_of(sigs[g]) as u64);
                        b.push(0);
                    }
                },
                Need::Own(h) => leb(&mut b, self.helps_from + HELP.iter().position(|x| x == h).unwrap() as u64),
                Need::Type(s) => leb(&mut b, self.type_of(s) as u64),
                Need::At(g, o) => sleb(&mut b, place(*g) as i64 + o),
                Need::Site(n) => sleb(&mut b, (site + n) as i64),
                Need::Ran(block) => sleb(&mut b, self.ran_from as i64 + *block as i64),
            }
        }
        b.extend(&bytes[from..]);
        body(&mut self.bodies, locals, b);
    }
}
const CALL: u8 = 0x10;
const CALL_BY_PLACE: u8 = 0x11;

/// All data that these functions, and that data itself, have the address of. A function that they only have the address of can wait.
fn data_within_reach(from: &[(Gid, &Code)], codes: &Map<Gid, Code>) -> Set<Gid> {
    let mut seen: Set<Gid> = Set::default();
    let mut todo: Vec<Gid> = from.iter().flat_map(|(_, c)| &c.needs).filter_map(|n| if let Need::At(g, _) = n.1 { Some(g) } else { None }).collect();
    while let Some(g) = todo.pop() {
        let links = match get(g) {
            _ if codes.contains_key(&g) || !seen.insert(g) => continue,
            Global::Data(b) => &b.links,
            Global::Static(s) => &whole::static_value(s).unwrap().links,
            _ => continue,
        };
        todo.extend(links.iter().map(|l| l.1));
    }
    seen
}

fn put_together(order: &[Gid], codes: &Map<Gid, Code>, failed_check: Gid, for_the_page: Vec<(Gid, Sym)>, main_runs_in_order: Option<[Gid; 3]>, room: Option<u32>, files: &Files) -> Made {
    let mut fns: Vec<Gid> = order.iter().copied().filter(|g| codes.contains_key(g)).collect();
    let mut later_fns: Vec<Gid> = vec![];
    let mut cuts: Map<Gid, Cut> = Map::default();
    if let Files::FirstWith(wanted) = files {
        let first: Vec<(Gid, &Set<B>)> = fns.iter().enumerate().filter_map(|(i, g)| Some((*g, wanted.get(&i)?))).collect();
        cuts = Cut::all(&first, codes);
        later_fns = fns.iter().enumerate().filter(|(i, _)| !wanted.contains_key(i)).map(|(_, g)| *g).collect();
        fns = first.into_iter().map(|(g, _)| g).collect();
    }
    let first_fns = &fns[..];
    let mut codes_of_the_rest: Vec<(Gid, &Code)> = later_fns.iter().map(|g| (*g, &codes[g])).collect();
    codes_of_the_rest.extend(first_fns.iter().filter_map(|g| cuts.get(g)).flat_map(|c| &c.seldom).map(|(g, c)| (*g, c)));
    let codes_of_the_first: Vec<(Gid, &Code)> = first_fns.iter().map(|g| (*g, cuts.get(g).map_or(&codes[g], |c| &c.often))).collect();
    let is_split = !codes_of_the_rest.is_empty();
    let [mut first, mut later] = [File::default(), File::default()];

    let mut foreign: Set<Gid> = Set::default();
    for (file, all) in [(&mut first, &codes_of_the_first), (&mut later, &codes_of_the_rest)] {
        for (g, s) in all.iter().flat_map(|(_, c)| &c.imports) {
            if !file.number.contains_key(g) {
                let Global::Foreign(name) = get(*g) else { unreachable!() };
                let n = file.import(import_from(name).map_or("env", |m| m.str()), name.str(), s);
                file.number.insert(*g, n);
                foreign.insert(*g);
            }
        }
    }
    for g in order {
        let Global::Foreign(s) = get(*g) else { continue };
        (0..funcs()).filter(|f| func(*f).foreign && func(*f).abi != Abi::Own && func(*f).name.sym == s).for_each(check_border);
        if !foreign.contains(g) || codes.values().any(|c| c.needs.iter().any(|n| matches!(n.1, Need::At(a, _) if a == *g))) {
            error(Span(0), format!("`{s}` can only be called"));
        }
    }
    let waits_for_the_rest = is_split.then(|| first.import("rest", "wait", &(vec![], vec![])));
    let after_the_imports = first.imports.len() as u64;
    let number_in_the_first: Map<Gid, u64> = first_fns.iter().enumerate().map(|(i, g)| (*g, after_the_imports + i as u64)).collect();
    first.number.extend(number_in_the_first.iter().map(|(g, n)| (*g, *n)));
    first.helps_from = after_the_imports + first_fns.len() as u64;
    let helps: Vec<(Wants, Vec<u8>, Asm)> = HELP.iter().map(|h| help(*h, failed_check)).collect();
    let mut lent: Vec<Gid> = vec![];
    if is_split {
        let calls = codes_of_the_rest.iter().flat_map(|(_, c)| &c.needs).chain(helps.iter().flat_map(|h| &h.2.needs)).filter_map(|n| if let Need::Fn(g) = n.1 { Some(g) } else { None });
        for g in calls {
            if number_in_the_first.contains_key(&g) && !later.number.contains_key(&g) {
                let n = later.import("first", &format!(".{}", first.number[&g]), &codes[&g].sig);
                later.number.insert(g, n);
                lent.push(g);
            }
        }
        let after_the_imports = later.imports.len() as u64;
        codes_of_the_rest.iter().enumerate().for_each(|(i, (g, _))| { later.number.insert(*g, after_the_imports + i as u64); });
        later.helps_from = after_the_imports + codes_of_the_rest.len() as u64;
    }

    let mut at: Map<Gid, u64> = Map::default();
    let mut next = BYTES_FOR_THE_STACK;
    let mut image: Vec<u8> = vec![];
    let sites: Vec<(u8, Span)> = codes_of_the_first.iter().chain(&codes_of_the_rest).flat_map(|(_, c)| c.sites.iter().copied()).collect();
    let (table, names_of_files) = link::site_table(&sites);
    let sites_of_the_first = codes_of_the_first.iter().map(|(_, c)| c.sites.len()).sum::<usize>() * BYTES_OF_A_SITE;
    let all_sites = table.len();
    at.insert(TABLE, next);
    image.extend(&table);
    at.insert(SAID, next + table.len() as u64);
    image.extend(&names_of_files);
    let mut blobs: Vec<(u64, &Blob)> = vec![];
    let mut empty = vec![];
    next += image.len() as u64;
    let within_reach = if is_split { data_within_reach(&codes_of_the_first, codes) } else { Set::default() };
    let (data_of_the_first, data_of_the_rest): (Vec<Gid>, Vec<Gid>) = order.iter().filter(|g| !codes.contains_key(g)).partition(|g| !is_split || within_reach.contains(g));
    let (mut blobs_of_the_first, mut image_of_the_first) = (0, 0);
    for (g, is_the_last_of_the_first) in data_of_the_first.iter().map(|g| (Some(g), false)).chain([(None, true)]).chain(data_of_the_rest.iter().map(|g| (Some(g), false))) {
        if is_the_last_of_the_first {
            (blobs_of_the_first, image_of_the_first) = (blobs.len(), image.len());
        }
        let Some(g) = g else { continue };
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
        image.resize((next - BYTES_FOR_THE_STACK) as usize, 0);
        image.extend(&b.bytes);
        blobs.push((next, b));
        next += size;
    }
    empty.extend(cuts.values().map(|c| c.leaves).max().map(|most| (global(Global::LeftBySeldom), (most * ROOM_FOR_ONE) as u64, ROOM_FOR_ONE as u64)));
    for (g, size, align) in empty {
        next = next.next_multiple_of(align.max(1));
        at.insert(g, next);
        next += size;
    }
    // WHY: no function is at place 0, so that none has an address that is null.
    let mut placed: Vec<Gid> = vec![];
    let mut place = |g: Gid| at.get(&g).copied().unwrap_or_else(|| {
        let i = placed.iter().position(|p| *p == g).unwrap_or_else(|| {
            placed.push(g);
            placed.len() - 1
        });
        i as u64 + 1
    });
    let mut lead_to_their_places = |blobs: &[(u64, &Blob)], place: &mut dyn FnMut(Gid) -> u64| {
        for (to, b) in blobs {
            for (o, g, add) in &b.links {
                let o = (to - BYTES_FOR_THE_STACK) as usize + *o as usize;
                let v = (place(*g) as i64 + add) as u64;
                image[o..o + 8].copy_from_slice(&v.to_le_bytes());
            }
        }
    };
    lead_to_their_places(&blobs[..blobs_of_the_first], &mut place);

    let tells = matches!(files, Files::OneThatTellsWhatRan);
    let ran_from = next;
    let mut site = 0;
    let sigs: Map<Gid, &Wants> = codes.iter().map(|(g, c)| (*g, &c.sig)).chain(codes_of_the_rest.iter().map(|(g, c)| (*g, &c.sig))).collect();
    for (_, c) in &codes_of_the_first {
        first.ran_from = next;
        if tells {
            next += c.blocks as u64;
        }
        first.fill(&c.sig, &c.locals, &c.bytes, &c.needs, site, &sigs, &mut place);
        site += c.sites.len() as u32;
    }
    for (s, l, a) in &helps {
        first.fill(s, l, &a.b, &a.needs, 0, &sigs, &mut place);
    }
    let borders_from = first.next();
    // WHY: the page has 32 bits for an address, and calls these through a function that makes 64 of them.
    for (g, _) in &for_the_page {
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
        first.fill(&outside(s), &[], &a.b, &a.needs, 0, &sigs, &mut place);
    }
    let main_at = first.next();
    if let Some(all) = main_runs_in_order {
        let mut a = Asm::default();
        a.i64(0);
        for f in all {
            a.call(Need::Fn(f));
        }
        a.op(0);
        a.op(0x0b);
        first.fill(&(vec![], vec![]), &[], &a.b, &a.needs, 0, &sigs, &mut place);
    }
    if is_split {
        lead_to_their_places(&blobs[blobs_of_the_first..], &mut place);
        for (_, c) in &codes_of_the_rest {
            later.fill(&c.sig, &c.locals, &c.bytes, &c.needs, site, &sigs, &mut place);
            site += c.sites.len() as u32;
        }
        for (s, l, a) in &helps {
            later.fill(s, l, &a.b, &a.needs, 0, &sigs, &mut place);
        }
    }
    // WHY: the first file has something at every place that it knows, as the rest may be needed before it's there. Then this gets it, and
    // the real one is at that place afterwards.
    let mut in_the_table: Vec<u64> = vec![];
    let mut stand_in: Vec<(u64, Gid)> = vec![];
    for (i, g) in placed.iter().enumerate() {
        if let Some(n) = number_in_the_first.get(g) {
            in_the_table.push(*n);
            continue;
        }
        in_the_table.push(first.next());
        stand_in.push((first.next(), *g));
        let s = sigs[g];
        let mut b = vec![CALL];
        leb(&mut b, waits_for_the_rest.expect("only if there is a rest"));
        for k in 0..s.0.len() {
            b.push(0x20);
            leb(&mut b, k as u64);
        }
        b.push(0x41);
        sleb(&mut b, i as i64 + 1);
        b.push(CALL_BY_PLACE);
        leb(&mut b, first.type_of(s) as u64);
        b.extend([0, 0x0b]);
        first.fill(s, &[], &b, &[], 0, &sigs, &mut |_| unreachable!());
    }

    let mut exports = vec![("memory".to_string(), 2, 0)];
    exports.extend(for_the_page.iter().enumerate().map(|(i, (_, n))| (n.str().to_string(), 0, borders_from + i as u64)));
    exports.extend(main_runs_in_order.map(|_| ("main".to_string(), 0, main_at)));
    // WHY: `add_to_this_program` puts compiled apps into a program that runs, and needs these.
    exports.extend([("table".to_string(), 1, 0), ("stack".to_string(), 3, 0)]);
    exports.extend(lent.iter().map(|g| (format!(".{}", first.number[g]), 0, first.number[g])));
    if tells {
        exports.push(("ran".into(), 3, 1));
    }
    let has = Has { places: placed.len() as u64 + 1, bytes: next, room, ran_from: tells.then_some(ran_from), exports };
    let parts = |[one, two]: [(usize, usize); 2]| {
        let all = if one.1 == two.0 { vec![(one.0, two.1)] } else { vec![one, two] };
        all.into_iter().filter(|(a, b)| a < b).map(|(a, b)| (BYTES_FOR_THE_STACK + a as u64, image[a..b].to_vec())).collect::<Vec<_>>()
    };
    let image_of_the_first = if is_split { image_of_the_first } else { image.len() };
    let mut made = Made {
        first: first.written(Some(has), &[(1, in_the_table)], &parts([(0, sites_of_the_first), (all_sites, image_of_the_first)])),
        rest: is_split.then(|| {
            let mut theirs: Vec<(u64, Vec<u64>)> = vec![];
            for (i, g) in placed.iter().enumerate().filter(|(_, g)| !number_in_the_first.contains_key(g)) {
                match theirs.last_mut() {
                    Some((from, all)) if *from + all.len() as u64 == i as u64 + 1 => all.push(later.number[g]),
                    _ => theirs.push((i as u64 + 1, vec![later.number[g]])),
                }
            }
            later.written(None, &theirs, &parts([(sites_of_the_first, all_sites), (image_of_the_first, image.len())]))
        }),
    };
    if tells {
        let mut b = vec![];
        words(&mut b, "blocks");
        fns.iter().for_each(|g| b.extend(format!("{} {}\n", codes[g].blocks, name(*g)).as_bytes()));
        section(&mut made.first, 0, None, b);
    }
    if std::env::var("FRDE_NAMES").is_ok() {
        let named = |number: &Map<Gid, u64>, all: &[(Gid, &Code)]| all.iter().map(|c| (number[&c.0], name(c.0))).collect::<Vec<_>>();
        let waits = stand_in.iter().map(|(n, g)| (*n, format!("waits for {}", name(*g))));
        for (o, all) in [(Some(&mut made.first), named(&number_in_the_first, &codes_of_the_first).into_iter().chain(waits).collect()), (made.rest.as_mut(), named(&later.number, &codes_of_the_rest))] {
            let Some(o) = o else { continue };
            let mut l = vec![];
            leb(&mut l, all.len() as u64);
            for (n, name) in &all {
                leb(&mut l, *n);
                words(&mut l, name);
            }
            let mut b = vec![];
            words(&mut b, "name");
            b.push(1);
            leb(&mut b, l.len() as u64);
            b.extend(l);
            section(o, 0, None, b);
        }
    }
    made
}

/// What only the first file has. The rest takes it from there.
struct Has {
    places: u64,
    bytes: u64,
    room: Option<u32>,
    ran_from: Option<u64>,
    exports: Vec<(String, u8, u64)>,
}
impl File {
    fn written(&self, has: Option<Has>, table: &[(u64, Vec<u64>)], data: &[(u64, Vec<u8>)]) -> Vec<u8> {
        let mut o = b"\0asm\x01\0\0\0".to_vec();
        signatures(&mut o, &self.types);
        let mut b = vec![];
        for (from, name, t) in &self.imports {
            words(&mut b, from);
            words(&mut b, name);
            b.push(0);
            leb(&mut b, *t as u64);
        }
        let from_the_first = [("memory", &[2, 0, 0][..]), ("table", &[1, 0x70, 0, 0]), ("stack", &[3, I32, 1])];
        let more = if has.is_some() { &from_the_first[..0] } else { &from_the_first };
        for (name, what) in more {
            words(&mut b, "first");
            words(&mut b, name);
            b.extend(*what);
        }
        section(&mut o, 2, Some(self.imports.len() + more.len()), b);
        let mut b = vec![];
        self.sigs.iter().for_each(|s| leb(&mut b, *s as u64));
        section(&mut o, 3, Some(self.sigs.len()), b);
        if let Some(has) = has {
            let size = |b: &mut Vec<u8>, now: u64, most: Option<u64>| {
                b.push(most.is_some() as u8);
                leb(b, now);
                most.into_iter().for_each(|m| leb(b, m));
            };
            let mut b = vec![0x70];
            size(&mut b, has.places, has.room.map(|_| has.places + MOST_FUNCTIONS_ADDED_WHILE_IT_RUNS));
            section(&mut o, 4, Some(1), b);
            let mut b = vec![];
            size(&mut b, has.bytes.div_ceil(65536), has.room.map(|mb| mb as u64 * 16));
            section(&mut o, 5, Some(1), b);
            let mut b = vec![I32, 1, 0x41];
            sleb(&mut b, BYTES_FOR_THE_STACK as i64);
            b.push(0x0b);
            if let Some(at) = has.ran_from {
                b.extend([I32, 0, 0x41]);
                sleb(&mut b, at as i64);
                b.push(0x0b);
            }
            section(&mut o, 6, Some(1 + has.ran_from.is_some() as usize), b);
            let mut b = vec![];
            for (name, kind, n) in &has.exports {
                words(&mut b, name);
                b.push(*kind);
                leb(&mut b, *n);
            }
            section(&mut o, 7, Some(has.exports.len()), b);
        }
        let from = |b: &mut Vec<u8>, at: u64| {
            b.extend([0, 0x41]);
            sleb(b, at as i64);
            b.push(0x0b);
        };
        let table: Vec<_> = table.iter().filter(|(_, all)| !all.is_empty()).collect();
        if !table.is_empty() {
            let mut b = vec![];
            for (at, all) in &table {
                from(&mut b, *at);
                leb(&mut b, all.len() as u64);
                all.iter().for_each(|n| leb(&mut b, *n));
            }
            section(&mut o, 9, Some(table.len()), b);
        }
        section(&mut o, 10, Some(self.sigs.len()), self.bodies.clone());
        let mut b = vec![];
        for (at, all) in data {
            from(&mut b, *at);
            leb(&mut b, all.len() as u64);
            b.extend(all);
        }
        section(&mut o, 11, Some(data.len()), b);
        o
    }
}
