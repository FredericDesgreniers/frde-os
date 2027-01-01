mod both;
mod sharing;
mod small;
mod shape;
mod tidy;
use crate::{
    ast,
    defs::*,
    ends::is_from_std,
    globals::*,
    infer::{FnTrait, closure},
    layout::*,
    lower::{const_that_is_meant, real, sig_of},
    mir::{self, Agg, BinOp, Con, End, Pj, Rv, Step, Val},
    mono::*,
    ty::*,
    util::*,
};
pub use shape::does_something_when_dropped;
use shape::*;
use sharing::*;
use tidy::*;

#[derive(Clone, Copy, PartialEq)]
pub enum For {
    Page,
    PageFromAServer,
    Server,
}
pub static ITS_SERVER_IS_A_PROGRAM: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static FOR: std::sync::OnceLock<For> = std::sync::OnceLock::new();
pub fn is_for(what: For) -> bool {
    *FOR.get_or_init(|| For::Page) == what
}
// WHY: a later file has its own of what an earlier one does too, and can still use the other one as `name$base`.
fn shared() -> &'static str {
    static ALL: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let mut files = vec![include_str!("js/run.js"), include_str!("js/words.js"), include_str!("js/live.js"), include_str!("js/page.js"), include_str!("js/signs.js"), include_str!("js/cross.js")];
        match FOR.get_or_init(|| For::Page) {
            For::Page if ITS_SERVER_IS_A_PROGRAM.load(std::sync::atomic::Ordering::Relaxed) => files.extend([include_str!("js/asks.js"), include_str!("js/shared.js")]),
            For::Page => {}
            For::PageFromAServer => files.extend([include_str!("js/asks.js"), include_str!("js/names.js"), include_str!("js/over.js")]),
            For::Server => files.extend([include_str!("js/names.js"), include_str!("js/server.js")]),
        }
        let mut all: Lines = vec![];
        for f in files {
            // WHY: a word in a comment that is also the name of something would put that into every page.
            let f = f.lines().filter(|l| !l.trim_start().starts_with("//")).fold(String::new(), |all, l| all + l + "\n");
            let new = split_by_name(&f);
            for (n, _) in &new {
                let base = format!("{n}$base");
                let Some(i) = all.iter().position(|a| a.0 == *n) else { continue };
                if f.contains(&base) {
                    all[i].1 = all[i].1.replacen(n.as_str(), &base, 1);
                    all[i].0 = base;
                } else {
                    all.remove(i);
                }
            }
            all.extend(new);
        }
        all.into_iter().map(|a| a.1).collect()
    })
}

#[derive(Clone, Debug)]
enum Key {
    Name(String),
    Nth(Ex),
}
#[derive(Clone, Debug)]
enum Pl {
    Empty,
    Own(Var),
    In(Ex, Key),
    Behind(Ex),
}
struct Table {
    name: String,
    start: String,
    has: Vec<(u32, Inst)>,
}
#[derive(Default)]
struct Program {
    made_now: String,
    waits: Vec<(String, Span)>,
    can_wait: Set<String>,
    holds_something: bool,
    knows_what_is_held: bool,
    names: Map<(Inst, bool), String>,
    sharing: Sharing,
    taken: Map<String, u32>,
    todo: Vec<(Inst, bool, String)>,
    functions: Vec<(String, Function)>,
    lines: Vec<String>,
    known: Map<String, String>,
    tables: Vec<Table>,
    asked_of_tables: Set<u32>,
    statics_that_change: Map<String, u32>,
    pages: Vec<String>,
}
const A_UNION_OF_ONE: &str = "in JavaScript a `union` can only have one part that isn't empty, because there are no bytes that two could share";
fn word(s: &str) -> String {
    let mut out: String = s.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    while out.contains("__") {
        out = out.replace("__", "_");
    }
    let out = out.trim_matches('_');
    if out.is_empty() || out.starts_with(|c: char| c.is_ascii_digit()) { format!("_{out}") } else { out.to_string() }
}
fn head_name(t: Ty) -> String {
    match *t {
        Kind::Adt(a, _) => adt(a).name.sym.str().into(),
        Kind::Ref(_, u) | Kind::Ptr(_, u) => head_name(u),
        Kind::Slice(_) => "slice".into(),
        Kind::Array(..) => "array".into(),
        Kind::Tuple(_) => "tuple".into(),
        Kind::Closure(..) => "closure".into(),
        Kind::Dyn(b) => b.first().map_or("dyn".into(), |b| trait_(b.of).name.sym.str().to_string()),
        Kind::Fn(..) | Kind::FnDef(..) => "fn".into(),
        _ => word(&t.to_string()),
    }
}
fn name_of(i: Inst) -> String {
    let after = |of: Ty, n: &str| format!("{}_{n}", head_name(of));
    word(&match i {
        Inst::Fn(f, args) => match func(f).owner {
            Owner::None => func(f).name.sym.str().into(),
            Owner::Impl(i) => after(impl_ty(i), func(f).name.sym.str()),
            Owner::Trait(_) => after(args[0], func(f).name.sym.str()),
        },
        Inst::Closure(c, _) => match closure(c).of {
            Some((frde_lives::Whole::Fn(f), _)) => format!("in_{}", func(f).name.sym),
            _ => "closure".into(),
        },
        Inst::DropInPlace(t) => format!("drop_{}", head_name(t)),
        Inst::CallBehindPointer(_, t, _) => format!("call_{}", head_name(t)),
        Inst::ClosureAsFn(..) => "plain".into(),
        Inst::Ctor(a, v, _) => adt(a).variants[v as usize].name.sym.str().into(),
        Inst::CloneOfParts(t) => format!("clone_{}", head_name(t)),
        Inst::ConstOrStartOfStatic(c, _) => konst(c).name.sym.str().into(),
        Inst::ConstWithoutAName(..) => "constant".into(),
    })
}
// WHY: what makes a script shorter looks at its text, so nothing in quotes may look like something that isn't. `as_written` gives it back.
fn quoted(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\u{2028}' | '\u{2029}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if c.is_ascii_alphanumeric() || " _-/".contains(c) || !c.is_ascii() => out.push(c),
            c => out.push_str(&format!("\\x{:02x}", c as u32)),
        }
    }
    out + "\""
}
fn as_written(script: &str) -> String {
    let mut out = String::with_capacity(script.len());
    let mut left = script;
    while let Some(at) = left.find('\\') {
        out.push_str(&left[..at]);
        let c = left[at..].strip_prefix("\\x").and_then(|n| u8::from_str_radix(n.get(..2)?, 16).ok());
        // WHY: a page that has `<` in a script could end there.
        let is_as_good_itself = c.is_some_and(|c| (b' '..0x7f).contains(&c) && c != b'<');
        let n = if is_as_good_itself {
            let c = c.unwrap() as char;
            if c == '"' || c == '\\' { out.push('\\'); }
            out.push(c);
            4
        } else {
            let n = 1 + left[at + 1..].chars().next().map_or(0, |c| c.len_utf8());
            out.push_str(&left[at..at + n]);
            n
        };
        left = &left[at + n..];
    }
    out + left
}
const MOST_EXACT: i128 = (1 << 53) - 1;
fn whole(n: i128) -> Ex {
    let far = if n > MOST_EXACT || n < -MOST_EXACT { "n" } else { "" };
    Ex::text(format!("{n}{far}"), if n < 0 { PREFIX } else { WHOLE })
}
fn whole_of(n: i128, i: Int) -> Ex {
    if i == Int::U128 && n < 0 { plain(&format!("{}n", n as u128)) } else { whole(n) }
}
fn part(x: f64) -> Ex {
    let t = if x.is_nan() { "NaN".into() } else if x.is_infinite() { if x > 0.0 { "Infinity".into() } else { "-Infinity".to_string() } } else if x == 0.0 && x.is_sign_negative() { "-0".into() } else { format!("{x:?}") };
    let t = t.strip_suffix(".0").map_or(t.clone(), String::from);
    Ex::text(t.clone(), if t.starts_with('-') { PREFIX } else { WHOLE })
}
fn plain(s: &str) -> Ex {
    Ex::text(s, WHOLE)
}
fn is_wide(i: Int) -> bool {
    i.size() >= 8
}
// WHY: a pointer has as many bits as the program thinks, so these are the same there.
fn int_name(i: Int) -> &'static str {
    match i {
        Int::Usize => "u64",
        Int::Isize => "i64",
        i => i.name(),
    }
}
fn cut_to(x: Ex, i: Int) -> Ex {
    let form = match i {
        Int::U8 => ("{} & 255", BIT_AND),
        Int::U16 => ("{} & 65535", BIT_AND),
        Int::U32 => ("{} >>> 0", SHIFT),
        Int::I32 => ("{} | 0", BIT_OR),
        Int::I8 => ("{} << 24 >> 24", SHIFT),
        Int::I16 => ("{} << 16 >> 16", SHIFT),
        i => return Ex::call(&format!("as_{}", int_name(i)), vec![x], Does::Nothing),
    };
    Ex::of(form.0, form.1, vec![(x, form.1)])
}
fn fits_in(from: Int, to: Int) -> bool {
    let (a, b) = (from.range_within_i128(), to.range_within_i128());
    b.0 <= a.0 && a.1 <= b.1 && !(from == Int::U128 && to != Int::U128)
}
fn whole_to_whole(x: Ex, from: Int, to: Int) -> Ex {
    if int_name(from) == int_name(to) || fits_in(from, to) {
        return x;
    }
    if let Some(n) = x.is_text().and_then(|t| t.trim_end_matches('n').parse::<i128>().ok()) {
        return whole_of(to.wrap(n), to);
    }
    if is_wide(from) && !is_wide(to) { cut_to(Ex::call("low", vec![x], Does::Nothing), to) } else { cut_to(x, to) }
}

impl Program {
    fn new_name(&mut self, base: &str) -> String {
        loop {
            let n = self.taken.entry(base.to_string()).or_insert(0);
            *n += 1;
            let name = if *n == 1 { base.to_string() } else { format!("{base}${n}") };
            if *n > 1 || !is_shared(&name) && !is_word(&name) {
                return name;
            }
        }
    }
    fn name(&mut self, i: Inst) -> String {
        let copies = self.sharing.copies_what_it_changes;
        let n = self.name_of_the_one(i, copies);
        self.sharing.calls(&self.made_now, &n);
        n
    }
    // WHY: whoever is given this can call it, also when no change is going on.
    fn name_to_give_away(&mut self, i: Inst) -> String {
        let n = self.name_of_the_one(i, false);
        self.sharing.calls(&self.made_now, &n);
        n
    }
    fn name_of_the_one(&mut self, i: Inst, copies_what_it_changes: bool) -> String {
        if let Some(n) = self.names.get(&(i, copies_what_it_changes)) {
            return n.clone();
        }
        let n = self.new_name(&name_of(i));
        self.names.insert((i, copies_what_it_changes), n.clone());
        self.todo.push((i, copies_what_it_changes, n.clone()));
        n
    }
    fn once(&mut self, key: String, base: &str, make: impl FnOnce(&mut Program, &str) -> String) -> String {
        if let Some(n) = self.known.get(&key) {
            return n.clone();
        }
        let n = self.new_name(base);
        self.known.insert(key, n.clone());
        let line = make(self, &n);
        self.lines.push(line);
        n
    }
    fn text(&mut self, s: &str) -> Ex {
        let short: String = s.chars().take(24).collect();
        let base = format!("text_{}", word(&short));
        plain(&self.once(format!("text {s}"), base.trim_end_matches('_'), |_, n| format!("const {n} = text({});", quoted(s))))
    }
    fn bytes(&mut self, b: &[u8]) -> Ex {
        let all = b.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(", ");
        plain(&self.once(format!("bytes {all}"), "bytes", |_, n| format!("const {n} = [{all}];")))
    }
    fn copier(&mut self, t: Ty) -> String {
        let t = core(t);
        let looks = looks(t);
        self.once(format!("copy {}", t.id()), &format!("{COPIER}{}", word(&head_name(t))), |me, n| {
            let mut of = |u: Ty, x: String| if has_to_be_copied(u) { format!("{}({x})", me.copier(u)) } else { x };
            let object = |v: u32, of: &mut dyn FnMut(Ty, String) -> String| parts_with_room(t, v).into_iter().map(|(i, u)| {
                let p = part_name(t, v, i);
                format!("{p}: {}", of(u, format!("v.{p}")))
            }).collect::<Vec<_>>().join(", ");
            let body = match looks {
                Looks::List(e, _) if !has_to_be_copied(e) => "v.slice()".into(),
                Looks::List(e, _) => format!("v.map((v) => {})", of(e, "v".into())),
                Looks::PartOrNull { part, .. } => format!("v === null ? null : {}", of(part, "v".into())),
                Looks::Object => format!("({{ {} }})", object(variants_that_can_be(t)[0], &mut of)),
                Looks::Tagged => {
                    let mut out = String::new();
                    for v in variants_that_can_be(t) {
                        let parts = object(v, &mut of);
                        out.push_str(&if parts.is_empty() { format!("v.is === {v} ? {{ is: {v} }} : ") } else { format!("v.is === {v} ? {{ is: {v}, {parts} }} : ") });
                    }
                    out + "undefined"
                }
                _ => unreachable!(),
            };
            format!("const {n} = (v) => {body};")
        })
    }
    fn copy(&mut self, t: Ty, x: Ex) -> Ex {
        if has_to_be_copied(t) { Ex::copy_with(&self.copier(t), x) } else { x }
    }
    // WHY: what isn't given a value yet still has its parts, because they are written one by one.
    fn blank(&mut self, t: Ty) -> Ex {
        let t = core(t);
        plain(&match looks(t) {
            Looks::Empty | Looks::Unsized => "undefined".into(),
            Looks::Whole(_) | Looks::Part(_) | Looks::Char | Looks::VariantNumber => "0".to_string(),
            Looks::Bool => "false".into(),
            Looks::Pointer(_) => "nowhere".into(),
            Looks::Function | Looks::PartOrNull { .. } => "null".into(),
            Looks::List(e, n) => {
                let e2 = self.blank(e);
                let e2 = e2.is_text().unwrap();
                return if has_to_be_copied(e) { Ex::text(format!("Array.from({{ length: {n} }}, () => ({e2}))"), WHOLE) } else { Ex::text(format!("new Array({n}).fill({e2})"), WHOLE) };
            }
            Looks::Object | Looks::Tagged => {
                let v = variants_that_can_be(t)[0];
                let mut parts = if looks(t) == Looks::Tagged { vec![format!("is: {v}")] } else { vec![] };
                for (i, u) in parts_with_room(t, v) {
                    let b = self.blank(u);
                    parts.push(format!("{}: {}", part_name(t, v, i), b.is_text().unwrap()));
                }
                format!("{{ {} }}", parts.join(", "))
            }
        })
    }
    // WHY: what comes from outside is held against this, so it says all that a type allows and nothing else.
    fn shape(&mut self, t: Ty) -> String {
        if layout(t).impossible {
            return self.once("shape of nobody".into(), "shape_nobody", |_, n| format!("const {n} = [NOBODY];"));
        }
        let t = without_what_is_only_around_it(t);
        self.once(format!("shape {}", t.id()), &format!("shape_{}", word(&head_name(t))), |me, n| {
            let parts = |me: &mut Program, v: u32| {
                let all: Vec<String> = parts_with_room(t, v).into_iter().map(|(i, u)| format!("{}: () => {}", part_name(t, v, i), me.shape(u))).collect();
                format!("{{ {} }}", all.join(", "))
            };
            let lang = lang_of(t);
            let of_first = |me: &mut Program| { let Kind::Adt(_, a) = *t else { unreachable!() }; me.shape(a[0]) };
            let shape = match looks(t) {
                _ if lang == "string" => "[TEXT]".into(),
                _ if lang == "vec" => format!("[LIST, () => {}]", of_first(me)),
                _ if lang == "box" => format!("[BOX, () => {}]", of_first(me)),
                Looks::Empty => "[NOTHING]".into(),
                Looks::Whole(i) => {
                    let (low, high) = if i == Int::U128 { ("0".to_string(), u128::MAX.to_string()) } else if i == Int::I128 { (i128::MIN.to_string(), i128::MAX.to_string()) } else { let r = i.range_within_i128(); (r.0.to_string(), r.1.to_string()) };
                    format!("[WHOLE, \"{low}\", \"{high}\"]")
                }
                Looks::Part(bits) => format!("[PART, {}]", bits == 4 || bits == 32),
                Looks::Bool => "[YES_OR_NO]".into(),
                Looks::Char => "[CHARACTER]".into(),
                Looks::List(e, many) => format!("[ARRAY, () => {}, {many}]", me.shape(e)),
                Looks::Object => format!("[PARTS, {}]", parts(me, variants_that_can_be(t)[0])),
                Looks::VariantNumber => format!("[NUMBER_OF_ONE, [{}]]", variants_that_can_be(t).iter().map(|v| v.to_string()).collect::<Vec<_>>().join(", ")),
                Looks::PartOrNull { part, .. } => format!("[OR_NULL, () => {}, {}]", me.shape(part), is_a_box(part)),
                Looks::Tagged => format!("[ONE_OF, {{ {} }}]", variants_that_can_be(t).into_iter().map(|v| format!("{v}: {}", parts(me, v))).collect::<Vec<_>>().join(", ")),
                Looks::Pointer(_) | Looks::Function | Looks::Unsized => {
                    error(Span(0), format!("`{t}` can't go from a server to a browser"));
                    "[NOTHING]".into()
                }
            };
            format!("const {n} = {shape};")
        })
    }
    fn table(&mut self, t: Ty, d: Ty) -> String {
        let key = format!("table {} {}", t.id(), d.id());
        if let Some(n) = self.known.get(&key) {
            return n.clone();
        }
        let name = self.new_name(&format!("{}_as_{}", word(&head_name(t)), word(&head_name(d))));
        self.known.insert(key, name.clone());
        let drop = if does_something_when_dropped(t) { self.name_in_a_table(&name, Inst::DropInPlace(t)) } else { "null".into() };
        let l = layout(t);
        let has = methods(d).iter().map(|(f, args)| (*f, crate::lower::in_table(*f, t, list(&[&[t], &args[1..]].concat())))).collect();
        self.tables.push(Table { name: name.clone(), start: format!("const {name} = {{ drop: {drop}, size: {}, align: {}, has: [", l.size, l.align), has });
        name
    }
    // WHY: what nobody ever asks a table for isn't needed in there, and there can be much behind it.
    fn name_what_tables_are_asked_for(&mut self) {
        let asked: Vec<(String, Inst)> = self.tables.iter().flat_map(|t| t.has.iter().filter(|h| self.asked_of_tables.contains(&h.0)).map(|h| (t.name.clone(), h.1))).collect();
        for (table, i) in asked {
            self.name_in_a_table(&table, i);
        }
    }
    fn name_in_a_table(&mut self, table: &str, i: Inst) -> String {
        let n = self.name_of_the_one(i, false);
        self.sharing.calls(table, &n);
        n
    }
    fn write_tables(&mut self) {
        for t in std::mem::take(&mut self.tables) {
            let has: Vec<String> = t.has.iter().map(|(f, i)| if self.asked_of_tables.contains(f) { self.name_in_a_table(&t.name, *i) } else { "null".into() }).collect();
            self.lines.push(format!("{}{}] }};", t.start, has.join(", ")));
        }
    }
}
impl Program {
    fn name_calls_from_outside(&mut self) {
        let mut all: Vec<String> = vec![];
        for (name, f) in crate::whole::functions_of_the_server_by_name() {
            let s = sig(f);
            let Kind::Adt(_, [ret, ..]) = *s.ret else { unreachable!() };
            let shapes: Vec<String> = s.params.iter().map(|t| self.shape(*t)).collect();
            all.push(format!("{name:?}: [{}, [{}], {}]", self.name(Inst::Fn(f, &[])), shapes.join(", "), self.shape(*ret)));
        }
        self.lines.push(format!("const calls_from_outside = {{ {} }};", all.join(", ")));
        self.lines.push(format!("const have_no_inside = new Set({:?});", crate::tag::HAVE_NO_INSIDE));
    }
}
fn lang_of(t: Ty) -> &'static str {
    if let Kind::Adt(a, _) = *t { adt(a).lang.map_or("", |l| l.str()) } else { "" }
}
fn without_what_is_only_around_it(mut t: Ty) -> Ty {
    while let (false, Some((_, _, part))) = (matches!(lang_of(t), "string" | "box"), only_part(t)) {
        t = part;
    }
    t
}
// WHY: what is in a box is sent as if there was no box, and that can be `null` too.
fn is_a_box(t: Ty) -> bool {
    lang_of(without_what_is_only_around_it(t)) == "box"
}
fn is_shared(n: &str) -> bool {
    static ALL: std::sync::OnceLock<Set<&'static str>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| shared().split("\n").filter_map(|l| declared(l)).collect()).contains(n) || made_for_numbers(n).is_some()
}
fn declared(line: &str) -> Option<&str> {
    let rest = ["async function ", "function ", "const ", "let ", "class "].iter().find_map(|w| line.strip_prefix(w))?;
    Some(&rest[..rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '$')?])
}
pub fn made_for_numbers(n: &str) -> Option<String> {
    let (what, t) = n.rsplit_once('_')?;
    let i = [Int::I8, Int::I16, Int::I32, Int::I64, Int::I128, Int::U8, Int::U16, Int::U32, Int::U64, Int::U128].into_iter().find(|i| i.name() == t)?;
    let (bits, signed) = (i.size() * 8, i.signed());
    let least = if signed { if bits == 128 { i128::MIN.to_string() } else { i.range_within_i128().0.to_string() } } else { "0".into() };
    let most = if i == Int::U128 { u128::MAX.to_string() } else { i.range_within_i128().1.to_string() };
    let small = |s: &str| if s.parse::<i128>().is_ok_and(|n| n.unsigned_abs() <= MOST_EXACT as u128) { s.to_string() } else if s.starts_with('-') { "-9007199254740991".into() } else { "9007199254740991".to_string() };
    let (low, high) = (small(&least), small(&most));
    let cut = if signed { format!("BigInt.asIntN({bits}, r)") } else { format!("BigInt.asUintN({bits}, r)") };
    let wide = is_wide(i);
    let op = |what: &str| Some(match what { "add" => ("+", 1), "sub" => ("-", 2), "mul" => ("*", 3), _ => return None });
    let small_cut = |x: &str| match i { Int::U8 => format!("{x} & 255"), Int::U16 => format!("{x} & 65535"), Int::U32 => format!("{x} >>> 0"), Int::I8 => format!("{x} << 24 >> 24"), Int::I16 => format!("{x} << 16 >> 16"), _ => format!("{x} | 0") };
    if let Some((o, code)) = op(what) {
        return Some(if wide {
            format!("function {n}(a, b, at) {{\n  if (typeof a === \"number\" && typeof b === \"number\") {{\n    const r = a {o} b;\n    if (r >= {low} && r <= {high}) return r + 0;\n  }}\n  const r = BigInt(a) {o} BigInt(b);\n  return r >= {least}n && r <= {most}n ? near(r) : fail({code}, at);\n}}")
        } else {
            format!("function {n}(a, b, at) {{\n  const r = a {o} b;\n  return r >= {low} && r <= {high} ? r + 0 : fail({code}, at);\n}}")
        });
    }
    if let Some((o, _)) = what.strip_suffix("_wrap").and_then(op) {
        return Some(if wide {
            format!("function {n}(a, b) {{\n  if (typeof a === \"number\" && typeof b === \"number\") {{\n    const r = a {o} b;\n    if (r >= {low} && r <= {high}) return r + 0;\n  }}\n  const r = BigInt(a) {o} BigInt(b);\n  return near({cut});\n}}")
        } else if o == "*" {
            format!("function {n}(a, b) {{\n  return {};\n}}", small_cut("Math.imul(a, b)"))
        } else {
            format!("function {n}(a, b) {{\n  return {};\n}}", small_cut(&format!("a {o} b")))
        });
    }
    if let Some((o, _)) = what.strip_suffix("_over").and_then(op) {
        return Some(if wide {
            format!("function {n}(a, b) {{\n  if (typeof a === \"number\" && typeof b === \"number\") {{\n    const r = a {o} b;\n    if (r >= {low} && r <= {high}) return false;\n  }}\n  const r = BigInt(a) {o} BigInt(b);\n  return r < {least}n || r > {most}n;\n}}")
        } else {
            format!("function {n}(a, b) {{\n  const r = a {o} b;\n  return r < {low} || r > {high};\n}}")
        });
    }
    Some(match what {
        "as" if wide => format!("function {n}(a) {{\n  if (typeof a === \"number\" && a >= {low} && a <= {high}) return a;\n  const r = BigInt(a);\n  return near({cut});\n}}"),
        "div" | "rem" => {
            let code = if what == "div" { 4 } else { 5 };
            let least_by_minus = if signed { format!("  if (b === -1 && a === {}) fail(6, at);\n", if wide { format!("{least}n") } else { least.clone() }) } else { String::new() };
            let value = match (what, wide) {
                ("div", false) => "(a - a % b) / b + 0".to_string(),
                (_, false) => "a % b + 0".into(),
                ("div", _) => "typeof a === \"number\" && typeof b === \"number\" ? (a - a % b) / b + 0 : near(BigInt(a) / BigInt(b))".into(),
                _ => "typeof a === \"number\" && typeof b === \"number\" ? a % b + 0 : near(BigInt(a) % BigInt(b))".into(),
            };
            format!("function {n}(a, b, at) {{\n  if (b === 0) fail({code}, at);\n{least_by_minus}  return {value};\n}}")
        }
        "neg" => format!("function {n}(a, at) {{\n  return a === {} ? fail(8, at) : typeof a === \"number\" ? 0 - a : near(-a);\n}}", if wide { format!("{least}n") } else { least }),
        "shl_wrap" | "shl" => {
            let first = if what == "shl" { format!("  if (b < 0 || b >= {bits}) fail(7, at);\n") } else { format!("  b = Number(b) & {};\n", bits - 1) };
            if wide {
                format!("function {n}(a, b, at) {{\n{first}  b = Number(b);\n  if (typeof a === \"number\") {{\n    const r = a * 2 ** b;\n    if (r >= {low} && r <= {high}) return r;\n  }}\n  const r = BigInt(a) << BigInt(b);\n  return near({cut});\n}}")
            } else {
                format!("function {n}(a, b, at) {{\n{first}  return {};\n}}", small_cut("(a << Number(b))"))
            }
        }
        "shr_wrap" | "shr" => {
            let first = if what == "shr" { format!("  if (b < 0 || b >= {bits}) fail(7, at);\n") } else { format!("  b = Number(b) & {};\n", bits - 1) };
            if wide {
                format!("function {n}(a, b, at) {{\n{first}  b = Number(b);\n  return typeof a === \"number\" ? Math.floor(a / 2 ** b) : near(a >> BigInt(b));\n}}")
            } else {
                format!("function {n}(a, b, at) {{\n{first}  return a {} Number(b);\n}}", if signed { ">>" } else { ">>>" })
            }
        }
        "and" | "or" | "xor" if wide => {
            let o = match what { "and" => "&", "or" => "|", _ => "^" };
            format!("function {n}(a, b) {{\n  if (typeof a === \"number\" && typeof b === \"number\" && a >= 0 && b >= 0) return ((a / 4294967296 {o} b / 4294967296) >>> 0) * 4294967296 + ((a {o} b) >>> 0);\n  const r = BigInt(a) {o} BigInt(b);\n  return near({cut});\n}}")
        }
        "not" => match (wide, signed) {
            (false, _) => format!("function {n}(a) {{\n  return {};\n}}", small_cut("~a")),
            (_, true) => format!("function {n}(a) {{\n  return typeof a === \"number\" && a > -9007199254740991 ? -1 - a : near(~BigInt(a));\n}}"),
            _ => format!("function {n}(a) {{\n  return near({most}n - BigInt(a));\n}}"),
        },
        "from_float" => format!("function {n}(a) {{\n  if (!(a > {low})) return a !== a ? 0 : a <= {least} ? {} : near(BigInt(Math.trunc(a)));\n  return a <= {high} ? Math.trunc(a) + 0 : a >= {most} ? {} : near(BigInt(Math.trunc(a)));\n}}", if low == least { least.clone() } else { format!("{least}n") }, if high == most { most.clone() } else { format!("{most}n") }),
        _ => return None,
    })
}

struct Writer<'a> {
    p: &'a mut Program,
    args: Tys,
    vars: Vec<Called>,
    tys: Vec<Ty>,
    is_cell: Vec<bool>,
    is_lent: bool,
    is_ours: bool,
    is_asked_about_pointers: bool,
    will_change: bool,
    goes_in: Option<mir::Place>,
    copied: Vec<(mir::Place, Ex)>,
    is_set_twice: Vec<bool>,
    out: Vec<St>,
    at: Span,
}
type Arg = (Ty, Ex);
fn is_set_after(body: &mir::Body, block: usize, step: usize, l: u32) -> bool {
    let sets = |steps: &[(Step, Span)]| steps.iter().any(|(s, _)| matches!(s, Step::Set(p, _) | Step::Call(p, ..) if p.local == l));
    let mut seen = vec![false; body.blocks.len()];
    let mut todo = vec![];
    if sets(&body.blocks[block].steps[step + 1..]) {
        return true;
    }
    body.blocks[block].end.each(|t| todo.push(t as usize));
    while let Some(i) = todo.pop() {
        if std::mem::replace(&mut seen[i], true) {
            continue;
        }
        if sets(&body.blocks[i].steps) {
            return true;
        }
        body.blocks[i].end.each(|t| todo.push(t as usize));
    }
    false
}
impl Writer<'_> {
    fn ty(&self, t: Ty) -> Ty {
        put(t, self.args)
    }
    fn var(&mut self, name: &str) -> Var {
        self.vars.push(Called::new(name));
        self.vars.len() as Var - 1
    }
    fn set(&mut self, name: &str, x: Ex) -> Ex {
        if x.is_var().is_some() {
            return x;
        }
        let v = self.var(name);
        self.out.push(St::Set(v, x));
        Ex::var(v)
    }
    fn run(&mut self, x: Ex) {
        self.out.push(St::Do(x));
    }
    fn refuse(&self, why: impl Into<String>) -> Ex {
        error(self.at, why);
        plain("undefined")
    }
    // WHY: where it is in the library tells nobody how to mend a page, and there are so many of these that they make it larger.
    fn and_its_place(&mut self, mut all: Vec<Ex>) -> Vec<Ex> {
        let (file, line, _) = self.at.place();
        if is_for(For::Server) || !short(file).starts_with("std/") {
            all.push(plain(&quoted(&format!("{}:{line}", short(file)))));
        }
        all
    }

    fn read(&mut self, p: &Pl) -> Ex {
        match p {
            Pl::Empty => plain("undefined"),
            Pl::Own(v) => Ex::var(*v),
            Pl::In(o, Key::Name(n)) => o.clone().member(n),
            Pl::In(o, Key::Nth(i)) => o.clone().at(i.clone()),
            Pl::Behind(p) => p.clone().behind(false),
        }
    }
    fn write(&mut self, p: &Pl, x: Ex) {
        let place = match p {
            Pl::Empty => return self.run(x),
            Pl::Own(v) => return self.out.push(St::Set(*v, x)),
            Pl::Behind(p) => {
                p.clone().behind(true)
            }
            p => self.read(p),
        };
        self.out.push(St::Put(place, x));
    }
    fn pointer(&mut self, p: &Pl, with: Option<Ex>) -> Ex {
        match p {
            Pl::Empty => plain("nil"),
            Pl::Behind(p) if with.is_none() => p.clone(),
            Pl::Behind(p) => {
                let p = self.set("p", p.clone());
                Ex::pointer(object_of(p.clone()), key_of(p), with)
            }
            Pl::Own(v) => Ex::pointer(Ex::cell(Ex::var(*v)), plain("0"), with),
            Pl::In(o, k) => {
                let key = match k { Key::Name(n) => plain(&quoted(n)), Key::Nth(i) => i.clone() };
                Ex::pointer(o.clone(), key, with)
            }
        }
    }

    fn part_of(&mut self, p: Pl, of: Ty, v: u32, i: u32, part: Ty) -> Pl {
        if pointer_carries(of) != PointerCarries::Nothing {
            let Pl::Behind(at) = &p else { unreachable!() };
            if only_part(of).is_some_and(|o| o.1 == i as usize) {
                return p;
            }
            let at = self.set("p", at.clone());
            let object = at.clone().behind(false);
            let name = part_name(of, v, i as usize);
            return if pointer_carries(part) == PointerCarries::Nothing {
                if is_empty(part) { Pl::Empty } else { Pl::In(object, Key::Name(name)) }
            } else if is_list(part) {
                let list = Ex::of(&format!("({{}}.{name} ??= [])"), WHOLE, vec![(object, MEMBER)]).does(Does::Reads);
                Pl::Behind(Ex::pointer(list, plain("0"), Some(with_of(at))))
            } else {
                Pl::Behind(Ex::pointer(object, plain(&quoted(&name)), Some(with_of(at))))
            };
        }
        if is_empty(part) {
            return Pl::Empty;
        }
        if only_part(of).is_some_and(|o| o.0 == v && o.1 == i as usize) {
            return p;
        }
        match looks(of) {
            Looks::Object | Looks::Tagged => {
                let o = self.read_to_go_in(&p, of);
                Pl::In(o, Key::Name(part_name(of, v, i as usize)))
            }
            Looks::PartOrNull { .. } => p,
            // WHY: a variant that can't be is still taken apart, in steps that never run.
            Looks::Empty => Pl::Empty,
            _ if !variants_that_can_be(of).contains(&v) => Pl::Empty,
            s => unreachable!("part {i} of {of}: {s:?}"),
        }
    }
    fn copied_first(&mut self, x: Ex, t: Ty) -> Option<Ex> {
        if !self.p.sharing.copies_what_it_changes {
            return None;
        }
        let how = how_to_own_one(t)?;
        Some(self.set("own", Ex::call(how, vec![x], Does::Changes)))
    }
    fn behind_to_go_in(&mut self, p: Ex, pointer: Ty) -> Ex {
        match *core(pointer) {
            Kind::Ref(true, t) | Kind::Ptr(true, t) if !is_empty(t) => {
                self.will_change = self.p.sharing.copies_what_it_changes;
                let x = self.read_to_go_in(&Pl::Behind(p), t);
                self.will_change = false;
                x
            }
            _ => p.behind(false),
        }
    }
    fn read_to_go_in(&mut self, p: &Pl, t: Ty) -> Ex {
        if !self.will_change {
            return self.read(p);
        }
        let from = self.goes_in.take();
        if let Some((_, own)) = self.copied.iter().find(|c| Some(c.0) == from) {
            return own.clone();
        }
        let p = match p.clone() {
            Pl::In(o, k) => {
                let o = self.set("in", o);
                Pl::In(o, match k { Key::Nth(i) if i.is_text().is_none() => Key::Nth(self.set("i", i)), k => k })
            }
            Pl::Behind(p) => Pl::Behind(self.set("p", p)),
            p => p,
        };
        let x = self.read(&p);
        match self.copied_first(x.clone(), t) {
            Some(own) => {
                self.write(&p, own.clone());
                self.copied.extend(from.map(|p| (p, own.clone())));
                own
            }
            None => x,
        }
    }
    fn nth(&mut self, p: Pl, of: Ty, i: Ex, e: Ty) -> Pl {
        if is_empty(e) {
            return Pl::Empty;
        }
        if let (Pl::Behind(p), true) = (&p, pointer_carries(of) != PointerCarries::Nothing) {
            let p = self.set("list", p.clone());
            let i = if i.is_text() == Some("0") { key_of(p.clone()) } else { Ex::two("+", PLUS, key_of(p.clone()), i) };
            return Pl::In(object_of(p), Key::Nth(i));
        }
        let l = self.read_to_go_in(&p, of);
        Pl::In(l, Key::Nth(i))
    }
    fn what_has_to_be_its_own(&self, p: mir::Place, changes: bool) -> std::ops::Range<usize> {
        let mut t = self.tys[p.local as usize];
        let (mut from, mut to) = (0, 0);
        for (n, (j, u)) in p.path.iter().enumerate() {
            let u = self.ty(*u);
            // WHY: whoever takes the address of what a list or a box has may write there later, but not if it was only lent to look at.
            let is_an_address = matches!(j, Pj::Field(_)) && matches!(lang_of(t), "vec" | "box") && matches!(looks(u), Looks::Pointer(_));
            match (j, &*t) {
                (Pj::Deref, Kind::Ref(false, _) | Kind::Ptr(false, _)) => from = n + 1,
                _ if changes || is_an_address && from == 0 => to = n + 1,
                _ => {}
            }
            t = u;
        }
        from..to
    }
    fn place_to_change(&mut self, p: mir::Place) -> (Pl, Ty) {
        self.place_for(p, true)
    }
    fn place(&mut self, p: mir::Place) -> (Pl, Ty) {
        self.place_for(p, false)
    }
    fn place_for(&mut self, p: mir::Place, changes: bool) -> (Pl, Ty) {
        let mut ty = self.tys[p.local as usize];
        self.uses(ty);
        let to_change = if self.p.sharing.copies_what_it_changes { self.what_has_to_be_its_own(p, changes) } else { 0..0 };
        let mut pl = if is_empty(ty) {
            Pl::Empty
        } else if pointer_carries(ty) != PointerCarries::Nothing {
            Pl::Behind(Ex::var(p.local))
        } else if self.is_cell[p.local as usize] {
            Pl::In(Ex::var(p.local), Key::Nth(plain("0")))
        } else {
            Pl::Own(p.local)
        };
        let mut variant = 0;
        // WHY: two raw pointers can lead to one place, and then what one of them puts there is news for the other.
        let mut is_behind_a_raw_one = false;
        for (n, (j, t)) in p.path.iter().enumerate() {
            let t = self.ty(*t);
            self.will_change = to_change.contains(&n);
            let from = (!is_behind_a_raw_one).then_some(mir::Place { local: p.local, path: &p.path[..n] });
            self.goes_in = from;
            if self.will_change && lang_of(ty) == "box" {
                self.read_to_go_in(&pl, ty);
                self.goes_in = from;
            }
            pl = match *j {
                Pj::Deref => {
                    let x = self.read(&pl);
                    if is_empty(t) { Pl::Empty } else { Pl::Behind(x) }
                }
                Pj::AsVariant(v) => {
                    variant = v;
                    continue;
                }
                Pj::Field(i) => self.part_of(pl, ty, variant, i, t),
                Pj::CheckedIndex(i) => {
                    let i = self.local(i);
                    self.nth(pl, ty, i, t)
                }
                Pj::Nth { at, .. } => self.nth(pl, ty, whole(at as i128), t),
                Pj::NthLastOfSlice { at_from_1, .. } => {
                    let i = match looks(ty) {
                        Looks::List(_, n) => whole((n - at_from_1) as i128),
                        _ => {
                            let Pl::Behind(q) = &pl else { unreachable!() };
                            let q = self.set("list", q.clone());
                            pl = Pl::Behind(q.clone());
                            Ex::two("-", PLUS, with_of(q), whole(at_from_1 as i128))
                        }
                    };
                    self.nth(pl, ty, i, t)
                }
                Pj::Rest { without_first: a, without_last: b } => {
                    if let Looks::List(_, n) = looks(ty) {
                        let l = self.read_to_go_in(&pl, ty);
                        if let (Looks::List(_, m @ 1..), true) = (looks(t), self.is_lent) {
                            Pl::Behind(Ex::call("in_lists", vec![Ex::pointer(l, whole(a as i128), None), whole(m as i128)], Does::Nothing))
                        } else if let Looks::List(_, m) = looks(t) {
                            let some = Ex::of(&format!("[{{}}.slice({a}, {})]", a + m), WHOLE, vec![(l, MEMBER)]).does(Does::Reads);
                            Pl::In(some, Key::Nth(plain("0")))
                        } else {
                            Pl::Behind(Ex::pointer(l, whole(a as i128), Some(whole((n - a - b) as i128))))
                        }
                    } else {
                        let Pl::Behind(q) = &pl else { unreachable!() };
                        let q = self.set("list", q.clone());
                        Pl::Behind(Ex::pointer(object_of(q.clone()), Ex::two("+", PLUS, key_of(q.clone()), whole(a as i128)), Some(Ex::two("-", PLUS, with_of(q), whole((a + b) as i128)))))
                    }
                }
            };
            variant = 0;
            is_behind_a_raw_one |= matches!((j, &*ty), (Pj::Deref, Kind::Ptr(..)));
            ty = t;
        }
        self.will_change = false;
        self.goes_in = None;
        (pl, ty)
    }
    fn local(&mut self, l: mir::Loc) -> Ex {
        if self.is_cell[l as usize] { Ex::var(l).at(plain("0")) } else { Ex::var(l) }
    }

    fn val_ty(&self, v: &Val) -> Ty {
        match v {
            Val::Copy(p) | Val::Move(p) => p.path.last().map_or(self.tys[p.local as usize], |l| self.ty(l.1)),
            Val::Con(_, t) => self.ty(*t),
        }
    }
    fn val(&mut self, v: &Val) -> Ex {
        match v {
            Val::Copy(p) | Val::Move(p) => {
                let (pl, ty) = self.place(*p);
                if pointer_carries(ty) != PointerCarries::Nothing {
                    let Pl::Behind(p) = pl else { unreachable!() };
                    return p;
                }
                let x = self.read(&pl);
                if let Val::Copy(_) = v { self.p.copy(ty, x) } else { x }
            }
            Val::Con(c, t) => {
                let t = self.ty(*t);
                self.con(c, t)
            }
        }
    }
    fn number(&mut self, n: i128, t: Ty) -> Ex {
        match looks(t) {
            Looks::Bool => plain(if n != 0 { "true" } else { "false" }),
            Looks::Part(32) => part(n as f32 as f64),
            Looks::Part(_) => part(n as f64),
            Looks::Pointer(_) => Ex::pointer(plain("null"), whole(n), None),
            Looks::Empty => plain("undefined"),
            _ => match *core(t) {
                Kind::Int(i) => whole_of(n, i),
                _ => whole(n),
            },
        }
    }
    fn con(&mut self, c: &Con, t: Ty) -> Ex {
        if is_empty(t) && !matches!(c, Con::NamedConst(..)) {
            return plain("undefined");
        }
        match *c {
            Con::Int(n) => self.number(n.get(), t),
            Con::Float(x) => part(if looks(t) == Looks::Part(32) { x as f32 as f64 } else { x }),
            Con::Str(s) => self.p.text(s.str()),
            Con::Bytes(s) => {
                let b: Vec<u8> = s.str().chars().map(|c| c as u8).collect();
                let l = self.p.bytes(&b);
                match *t {
                    Kind::Ref(_, u) if pointer_carries(u) != PointerCarries::Nothing => Ex::pointer(l, plain("0"), Some(whole(b.len() as i128))),
                    Kind::Ref(..) => {
                        Ex::pointer(Ex::cell(l), plain("0"), None)
                    }
                    _ => Ex::of("{}.slice()", WHOLE, vec![(l, MEMBER)]),
                }
            }
            Con::ConstParam(p) => {
                let Kind::Const(n) = *self.ty(p) else { unreachable!() };
                self.number(n, t)
            }
            Con::AllInItsType | Con::FnWithWritten(_) => plain("undefined"),
            Con::NamedConst(k, (args, _)) => match const_that_is_meant(k, put_all(args, self.args)) {
                Some(i) => self.constant(i, t),
                None => self.refuse("this constant has no value"),
            },
            Con::AddressOfUnnamedConst(b) => {
                let i = Inst::ConstWithoutAName(BodyRef(b), self.args);
                self.address_of(i, "shared")
            }
            Con::AddressOfStatic(s) => {
                if konst(s).foreign {
                    return self.refuse("a static from elsewhere can't be in JavaScript");
                }
                self.address_of(Inst::ConstOrStartOfStatic(s, &[]), konst(s).name.sym.str())
            }
        }
    }
    fn simple(&mut self, i: Inst, t: Ty) -> Option<Ex> {
        let t = core(t);
        let wide = matches!(looks(t), Looks::Whole(_) | Looks::Part(_) | Looks::Bool | Looks::Char);
        if !wide || layout(t).size == 0 {
            return None;
        }
        let v = crate::run::value(i, self.at)?;
        let mut b = [0; 16];
        b[..v.blob.bytes.len()].copy_from_slice(&v.blob.bytes);
        let n = u128::from_le_bytes(b);
        Some(match looks(t) {
            Looks::Whole(i) => {
                let n = i.wrap(n as i128);
                self.number(n, t)
            }
            Looks::Part(32) => part(f32::from_bits(n as u32) as f64),
            Looks::Part(_) => part(f64::from_bits(n as u64)),
            _ => self.number(n as i128, t),
        })
    }
    fn constant(&mut self, i: Inst, t: Ty) -> Ex {
        if is_empty(t) {
            return plain("undefined");
        }
        if let Some(x) = self.simple(i, t) {
            return x;
        }
        let f = self.p.name_to_give_away(i);
        let straight = match i {
            Inst::ConstOrStartOfStatic(c, _) => const_body(c).is_some_and(|b| b.blocks.len() == 1),
            _ => false,
        };
        if straight {
            let v = self.var("made");
            self.out.push(St::Call(Some(v), f, vec![]));
            return Ex::var(v);
        }
        let once = self.p.once(format!("once {f}"), &format!("the_{f}"), |_, n| format!("const {n} = once(() => {f}());"));
        let x = Ex::call(&once, vec![], Does::Nothing);
        self.p.copy(t, x)
    }
    fn address_of(&mut self, i: Inst, base: &str) -> Ex {
        let (x, t) = (self.address(i, base), sig_of(i).1);
        if let Inst::ConstOrStartOfStatic(s, _) = i {
            let changes = konst(s).ast.mutable || !crate::run::never_changes_even_behind_a_ref(t);
            if changes && !is_ours(konst(s).module) {
                each_name(x.is_text().unwrap(), &mut |n| drop(self.p.statics_that_change.insert(n.to_string(), s)));
            }
        }
        x
    }
    fn address(&mut self, i: Inst, base: &str) -> Ex {
        let (_, t) = sig_of(i);
        if is_empty(t) {
            return plain("nil");
        }
        if let Some(x) = self.simple(i, t) {
            let x = x.is_text().unwrap().to_string();
            let key = if let Inst::ConstOrStartOfStatic(..) = i { format!("static {base} {i:?}") } else { format!("shared {x}") };
            return plain(&self.p.once(key, base, |_, n| format!("const {n} = new P([{x}], 0);")));
        }
        let f = self.p.name_to_give_away(i);
        let n = self.p.once(format!("address {f}"), &format!("at_{f}"), |_, n| format!("const {n} = later(() => {f}());"));
        Ex::call(&n, vec![], Does::Nothing)
    }

    fn make(&mut self, t: Ty, v: u32, parts: Vec<Ex>) -> Ex {
        if !variants_that_can_be(t).contains(&v) {
            return plain("undefined");
        }
        let s = looks(t);
        if s == Looks::Empty {
            return plain("undefined");
        }
        if let Some((_, i, _)) = only_part(t) {
            return parts.into_iter().nth(i).unwrap();
        }
        match s {
            Looks::VariantNumber => whole(v as i128),
            Looks::PartOrNull { of, .. } if of != v => plain("null"),
            Looks::PartOrNull { .. } => {
                let (i, _) = parts_with_room(t, v)[0];
                parts.into_iter().nth(i).unwrap().never_null()
            }
            _ => {
                let mut parts: Vec<Option<Ex>> = parts.into_iter().map(Some).collect();
                let tag = (s == Looks::Tagged).then(|| ("is".to_string(), whole(v as i128)));
                Ex::object(tag.into_iter().chain(parts_with_room(t, v).into_iter().map(|(i, _)| (part_name(t, v, i), parts[i].take().unwrap()))).collect())
            }
        }
    }
    fn variant(&mut self, p: &Pl, t: Ty) -> Ex {
        let t = core_with_variants(t);
        // WHY: one that can only be this way looks like what is in it, which can have ways of its own.
        if let [v] = variants_that_can_be(t)[..] {
            return whole(v as i128);
        }
        match looks(t) {
            Looks::VariantNumber => self.read(p),
            Looks::Tagged => self.read(p).member("is"),
            Looks::PartOrNull { of, .. } => {
                let none = variants_that_can_be(t).into_iter().find(|v| *v != of).unwrap();
                let x = self.read(p);
                Ex::of(&format!("{{}} === null ? {none} : {of}"), 2, vec![(x, EQUAL)])
            }
            _ => whole(0),
        }
    }
    fn number_of_variant(&mut self, t: Ty, p: &Pl) -> Ex {
        let Kind::Adt(a, _) = *core_with_variants(t) else { return plain("0") };
        let nums = number_of_each_variant(a);
        if nums.is_empty() {
            return plain("0");
        }
        let v = self.variant(p, t);
        if nums.iter().enumerate().all(|(i, n)| *n == i as i128) {
            return v;
        }
        if let Some(least) = first_if_in_a_row(&nums) {
            return Ex::two("+", PLUS, v, whole(least));
        }
        let all = nums.iter().map(|n| whole(*n).is_text().unwrap().to_string()).collect::<Vec<_>>().join(", ");
        Ex::of(&format!("[{all}][{{}}]"), WHOLE, vec![(v, 0)])
    }

    fn arith(&mut self, op: BinOp, x: Ex, y: Ex, a: Ty) -> Ex {
        use BinOp::*;
        let s = looks(a);
        let sign = match op { Eq => "===", Ne => "!==", Lt => "<", Le => "<=", Gt => ">", Ge => ">=", _ => "" };
        if s == Looks::Empty {
            return plain(if matches!(op, Eq | Le | Ge) { "true" } else { "false" });
        }
        if let (Looks::Pointer(_), false) = (s, sign.is_empty()) {
            return match op {
                Eq => Ex::call("is_same", vec![x, y], Does::Nothing),
                Ne => Ex::of("!is_same({}, {})", PREFIX, vec![(x, 1), (y, 1)]),
                _ => Ex::two(sign, COMPARE, Ex::call("address", vec![x, plain("1")], Does::Nothing), Ex::call("address", vec![y, plain("1")], Does::Nothing)),
            };
        }
        if !sign.is_empty() {
            return Ex::two(sign, if matches!(op, Eq | Ne) { EQUAL } else { COMPARE }, x, y);
        }
        match s {
            Looks::Bool => match op {
                Xor => Ex::two("!==", EQUAL, x, y),
                _ if y.does < Does::MayStop => Ex::two(if op == And { "&&" } else { "||" }, if op == And { AND } else { OR }, x, y),
                _ => Ex::of(if op == And { "!!({} & {})" } else { "!!({} | {})" }, PREFIX, vec![(x, SHIFT), (y, SHIFT)]),
            },
            Looks::Part(bits) => {
                let (o, s) = match op { Add => ("+", PLUS), Sub => ("-", PLUS), Mul => ("*", TIMES), Div => ("/", TIMES), _ => ("%", TIMES) };
                let r = Ex::two(o, s, x, y);
                if bits == 32 { Ex::call("Math.fround", vec![r], Does::Nothing) } else { r }
            }
            Looks::Whole(i) => {
                let name = |w: &str| format!("{w}_{}", int_name(i));
                let f = match op {
                    Add => "add", Sub => "sub", Mul => "mul", Div => "div", Rem => "rem", Shl => "shl", Shr => "shr",
                    And | Or | Xor => {
                        if is_wide(i) {
                            return Ex::call(&name(match op { And => "and", Or => "or", _ => "xor" }), vec![x, y], Does::Nothing);
                        }
                        let (o, s) = match op { And => ("&", BIT_AND), Or => ("|", BIT_OR), _ => ("^", BIT_XOR) };
                        let r = Ex::two(o, s, x, y);
                        return if i == Int::U32 { cut_to(r, i) } else { r };
                    }
                    _ => unreachable!(),
                };
                let all = self.and_its_place(vec![x, y]);
                Ex::call(&name(f), all, Does::MayStop)
            }
            s => unreachable!("{op:?} of {a}: {s:?}"),
        }
    }
    fn cast(&mut self, v: &Val, from: Ty, to: Ty) -> Ex {
        if let Kind::Adt(..) = *from {
            let x = self.val(v);
            let x = self.set("v", x);
            let p = match x.is_var() { Some(v) => Pl::Own(v), None => Pl::Empty };
            let n = self.number_of_variant(from, &p);
            return self.cast_ex(n, Ty::int(Int::I64), to);
        }
        if let Kind::FnDef(..) | Kind::Closure(..) = *from {
            let f = self.fn_pointer(from);
            return Ex::call("address", vec![Ex::pointer(f, plain("0"), None), plain("1")], Does::Nothing);
        }
        let x = self.val(v);
        self.cast_ex(x, from, to)
    }
    fn cast_ex(&mut self, x: Ex, from: Ty, to: Ty) -> Ex {
        if from == to || from.is_never() {
            return x;
        }
        match (looks(from), looks(to)) {
            (Looks::Pointer(a), Looks::Pointer(b)) => {
                if let (true, Looks::List(..)) = (self.p.sharing.copies_what_it_changes, looks(a)) {
                    let x = self.set("p", x);
                    self.behind_to_go_in(x.clone(), from);
                    return self.look_as(x, a, b);
                }
                self.look_as(x, a, b)
            }
            (Looks::Pointer(u), Looks::Whole(i)) => {
                self.p.sharing.tells_where(&self.p.made_now, u);
                let size = match *u { Kind::Slice(e) => layout(e).size, _ if pointer_carries(u) == PointerCarries::Nothing => layout(u).size, _ => 1 }.max(1);
                whole_to_whole(Ex::call("address", vec![x, whole(size as i128)], Does::Nothing), Int::Usize, i)
            }
            (Looks::Function, Looks::Whole(_) | Looks::Pointer(_)) => {
                let p = Ex::pointer(x, plain("0"), None);
                if let Looks::Pointer(_) = looks(to) { p } else { Ex::call("address", vec![p, plain("1")], Does::Nothing) }
            }
            (Looks::Whole(_), Looks::Pointer(_)) => Ex::pointer(plain("null"), x, None),
            (Looks::Whole(a), Looks::Whole(b)) => whole_to_whole(x, a, b),
            (Looks::Whole(_), Looks::Char) | (Looks::Char, Looks::Char) => x,
            (Looks::Char, Looks::Whole(b)) => whole_to_whole(x, Int::U32, b),
            (Looks::Bool, Looks::Whole(_)) => Ex::of("+{}", PREFIX, vec![(x, PREFIX)]),
            (Looks::Whole(a), Looks::Part(32)) => if is_wide(a) { Ex::call("whole_to_f32", vec![x], Does::Nothing) } else { Ex::call("Math.fround", vec![x], Does::Nothing) },
            (Looks::Whole(a), Looks::Part(_)) => if is_wide(a) { Ex::call("Number", vec![x], Does::Nothing) } else { x },
            (Looks::Part(_), Looks::Part(32)) => Ex::call("Math.fround", vec![x], Does::Nothing),
            (Looks::Part(_), Looks::Part(_)) => x,
            (Looks::Part(_), Looks::Whole(i)) => Ex::call(&format!("from_float_{}", int_name(i)), vec![x], Does::Nothing),
            (a, b) => unreachable!("{from} as {to}: {a:?} as {b:?}"),
        }
    }
    // WHY: memory that was just asked for is a pointer to bytes, and becomes one to what it's for.
    fn look_as(&mut self, x: Ex, a: Ty, b: Ty) -> Ex {
        let thin = |t: Ty| pointer_carries(t) == PointerCarries::Nothing;
        let is_byte = |t: Ty| *core(t) == Kind::Int(Int::U8) || is_empty(t);
        if a == b || is_empty(a) || is_empty(b) {
            return x;
        }
        let (a, b) = (core(a), core(b));
        let of_a_cell = |t: Ty| if let (Kind::Adt(_, [of]), [Around::Cell, ..]) = (&*t, &cells_and_lists(t)[..]) { Some(core(*of)) } else { None };
        if of_a_cell(b) == Some(a) && thin(a) {
            return Ex::call("as_cell", vec![x], Does::Nothing);
        }
        if of_a_cell(a) == Some(b) && thin(b) {
            return Ex::pointer(x.behind(false), plain("\"v\""), None);
        }
        let around = |t: Ty| cells_and_lists(t).into_iter().skip_while(|a| *a == Around::List).collect::<Vec<_>>();
        if around(a) != around(b) && !is_byte(a) && !is_byte(b) && !matches!(*a, Kind::Dyn(_)) {
            return self.refuse(format!("in JavaScript a pointer to `{a}` can't be one to `{b}`, because a `Cell` is a thing of its own there"));
        }
        if thin(a) && thin(b) {
            match (looks(a), looks(b)) {
                (Looks::List(e, n), Looks::List(f, m)) if core(e) == core(f) && n == m => return x,
                (Looks::List(e, _), Looks::List(f, m)) if core(e) == core(f) => {
                    let first = Ex::call("first", vec![x], Does::Reads);
                    return Ex::call("in_lists", vec![first, whole(m as i128)], Does::Nothing);
                }
                (Looks::List(e, _), _) if core(e) == b || !is_byte(b) && !matches!(looks(b), Looks::List(..)) => return Ex::call("first", vec![x], Does::Reads),
                (_, Looks::List(e, n)) if core(e) == a => return Ex::call("in_lists", vec![x, whole(n as i128)], Does::Nothing),
                _ => {}
            }
            if let (Looks::Whole(i), Looks::Whole(j)) = (looks(a), looks(b)) {
                if i.size() != j.size() && !in_library(self.at) {
                    return self.refuse(format!("in JavaScript a pointer to `{a}` can't be one to `{b}`, because memory isn't made of bytes there"));
                }
            }
        }
        x
    }
    fn unsize(&mut self, x: Ex, from: Ty, to: Ty) -> Ex {
        let (Looks::Pointer(a), Looks::Pointer(b)) = (looks(from), looks(to)) else {
            return self.refuse(format!("a `{from}` can't become a `{to}` in JavaScript yet"));
        };
        let with = match self.what_comes_along(from, a, b) {
            Some(w) => w,
            None => return x,
        };
        if is_empty(a) {
            return Ex::pointer(plain("null"), plain("1"), Some(with));
        }
        if let (Looks::List(..), true) = (looks(a), is_list(b)) {
            let l = self.behind_to_go_in(x, from);
            return Ex::pointer(l, plain("0"), Some(with));
        }
        let x = self.set("p", x);
        Ex::pointer(object_of(x.clone()), key_of(x), Some(with))
    }
    fn what_comes_along(&mut self, from: Ty, a: Ty, b: Ty) -> Option<Ex> {
        match (*a, *b) {
            (Kind::Array(_, n), Kind::Slice(_)) => {
                let Kind::Const(n) = *n else { unreachable!() };
                Some(whole(n))
            }
            (Kind::Dyn(_), Kind::Dyn(_)) => {
                let (x, y) = (methods(a), methods(b));
                if y.iter().zip(x).any(|(x, y)| x.0 != y.0) || y.len() > x.len() {
                    self.refuse(format!("a `{a}` can't become a `{b}` yet"));
                }
                None
            }
            (_, Kind::Dyn(_)) => {
                self.gives(&[(from, plain("undefined"))]);
                let table = self.p.table(a, b);
                self.p.sharing.calls(&self.p.made_now, &table);
                Some(plain(&table))
            }
            (Kind::Adt(_, x), Kind::Adt(_, y)) => {
                let n = (0..x.len()).rev().find(|i| x[*i] != y[*i])?;
                self.what_comes_along(from, x[n], y[n])
            }
            _ => None,
        }
    }
    fn fn_pointer(&mut self, t: Ty) -> Ex {
        let i = match *t {
            Kind::FnDef(f, a) => match reach(f, a) {
                Reach::Inst(i) => i,
                r => return self.refuse(format!("this function has no address ({r:?})")),
            },
            Kind::Closure(c, a) => Inst::ClosureAsFn(c, a),
            _ => unreachable!("{t}"),
        };
        plain(&self.p.name(i))
    }

    fn call_named(&mut self, f: String, args: Vec<Arg>, ret: Ty) -> Ex {
        let args = args.into_iter().filter(|a| !is_empty(a.0)).map(|a| a.1).collect();
        if is_empty(ret) || ret.is_never() {
            self.out.push(St::Call(None, f, args));
            return plain("undefined");
        }
        let v = self.var("r");
        self.out.push(St::Call(Some(v), f, args));
        Ex::var(v)
    }
    fn gives(&mut self, args: &[Arg]) {
        if self.p.sharing.copies_what_it_changes && args.iter().any(|a| gives_one_away(a.0)) {
            self.p.sharing.is_lost_in(&self.p.made_now);
        }
    }
    fn uses(&mut self, t: Ty) {
        if !self.is_ours && !in_library(self.at) && !is_plain_code(t) {
            self.p.sharing.is_lost_in(&self.p.made_now);
        }
    }
    fn finds(&mut self, t: Ty) {
        if finds_what_can_keep_one(t) {
            self.p.sharing.is_lost_in(&self.p.made_now);
        }
    }
    // WHY: nobody knows whom it calls, and who was made for others doesn't copy before it writes. What makes a text only gives away the text, and what it was given to show.
    fn calls_who_knows_whom(&mut self) {
        if !(in_library(self.at) && self.at.place().0.ends_with("/fmt.frde")) {
            self.p.sharing.is_lost_in(&self.p.made_now);
        }
    }
    fn call_value(&mut self, f: Ex, args: Vec<Arg>, ret: Ty) -> Ex {
        self.calls_who_knows_whom();
        let mut all = vec![(f, MEMBER)];
        all.extend(args.into_iter().filter(|a| !is_empty(a.0)).map(|a| (a.1, 1)));
        let form = format!("{{}}({})", vec!["{}"; all.len() - 1].join(", "));
        let x = Ex::of(&form, WHOLE, all).does(Does::Changes);
        self.result(x, ret)
    }
    fn result(&mut self, x: Ex, ret: Ty) -> Ex {
        if is_empty(ret) || ret.is_never() {
            self.run(x);
            return plain("undefined");
        }
        self.set("r", x)
    }
    fn call_inst(&mut self, i: Inst, mut args: Vec<Arg>, ret: Ty) -> Ex {
        if let Inst::Fn(f, types) = i {
            if let (Some("changed"), [t, by, ..]) = (shared_instead(f), types) {
                let f = if self.p.sharing.may_share(*t, *by) {
                    let n = self.p.name_of_the_one(i, true);
                    self.p.sharing.begins(n.clone(), (*t, *by));
                    args.insert(0, (t.ptr(false), plain(&n)));
                    "owning".to_string()
                } else {
                    self.p.name(i)
                };
                return self.call_named(f, args, ret);
            }
            if let (Some("shares"), [t, by]) = (shared_instead(f), types) {
                return plain(if self.p.sharing.may_share(*t, *by) { "true" } else { "false" });
            }
            // WHY: what is in a signal is only changed by a change, but for what can be behind a `&`.
            let is_for_a_signal = matches!(shared_instead(f), Some("give" | "signal")) && !args.iter().any(|a| can_keep_one(a.0));
            if shared_instead(f).is_some() && !is_from_std(func(f).module) {
                self.finds(ret);
                if !is_for_a_signal {
                    self.gives(&args);
                }
            }
            if let (Some("boxed"), [(t, _)]) = (shared_instead(f), &args[..]) {
                let v = args[0].1.clone();
                return if is_empty(*t) { plain("nil") } else { Ex::pointer(Ex::cell(v), plain("0"), None) };
            }
            if let (Some(how @ ("function" | "async function")), [(t, x)]) = (shared_instead(f), &args[..]) {
                let Kind::Closure(c, a) = **t else { return self.refuse("only a closure can be a function of JavaScript") };
                let me = match *closure(c).kind.get().unwrap() {
                    FnTrait::FnOnce if is_empty(*t) => vec![],
                    FnTrait::FnOnce => vec![x.clone()],
                    _ if is_empty(*t) => vec![plain("nil")],
                    _ => vec![Ex::pointer(Ex::cell(x.clone()), plain("0"), None)],
                };
                let name = self.p.name_to_give_away(Inst::Closure(c, a));
                if how != "function" {
                    self.p.can_wait.insert(name.clone());
                }
                let v = self.var("f");
                let given: String = std::iter::once('.').chain(sig_of(Inst::Closure(c, a)).0.iter().skip(1).map(|t| if is_empty(*t) { '-' } else { 'x' })).collect();
                self.out.push(St::Call(Some(v), format!("{how} {given} {name}"), me));
                return Ex::var(v);
            }
            if let (Some("await"), [(_, x)]) = (shared_instead(f), &args[..]) {
                self.p.waits.push((self.p.made_now.clone(), self.at));
                let (how, strength, inner) = if self.p.knows_what_is_held { ("went_on($mine, await leaves($mine, {}))", WHOLE, 0) } else { ("await {}", PREFIX, PREFIX) };
                return self.result(Ex::of(how, strength, vec![(x.clone(), inner)]).does(Does::Changes), ret);
            }
            if let (Some("literal"), [(_, x)]) = (shared_instead(f), &args[..]) {
                let Some(t) = self.text_of(x) else { return self.refuse("this has to be written where it's used") };
                return plain(&quoted(&t));
            }
            if let (Some(what @ ("shape" | "shape if a server answers")), Inst::Fn(_, [t])) = (shared_instead(f), i) {
                if what != "shape" && is_for(For::Page) {
                    return plain("null");
                }
                let crate::defs::Def::Trait(crosses) = lang("crosses") else { unreachable!() };
                return plain(&if crate::mono::has(crosses, *t) { self.p.shape(*t) } else { "null".into() });
            }
            match (shared_instead(f), &args[..]) {
                (Some("all_in"), [(t, v)]) => {
                    let list = self.behind_to_go_in(v.clone(), *t);
                    let all = Ex::call("all_in", vec![list], Does::Reads);
                    return self.set("r", all);
                }
                (Some("joined"), [(_, form), all]) => {
                    let Some(form) = self.text_of(form) else { unreachable!() };
                    return self.joined(&form, all.clone(), ret);
                }
                (Some("as_it_is"), [(_, x)]) => return x.clone(),
                (Some("nothing"), _) => return plain("null"),
                (Some("string"), [(_, x)]) => return self.result(Ex::call("said", vec![x.clone()], Does::Reads), ret),
                _ => {}
            }
            if let (Some("push"), [(to, v), (t, x)]) = (shared_instead(f), &args[..]) {
                if !is_empty(*t) {
                    let list = self.behind_to_go_in(v.clone(), *to);
                    self.run(Ex::call("push_to", vec![list, x.clone()], Does::Changes));
                    return plain("undefined");
                }
            }
            if let Some(name) = shared_instead(f).filter(|n| *n != "push") {
                let given = args.iter().rposition(|a| !is_empty(a.0)).map_or(0, |i| i + 1);
                let args = args.into_iter().take(given).map(|(t, x)| if is_empty(t) { plain("undefined") } else { x }).collect();
                let does = if ["is_same_text", "order", "float_of_text"].contains(&name) { Does::Reads } else { Does::Changes };
                return self.result(Ex::call(name, args, does), ret);
            }
            if f == lang_fn("assume") {
                return plain("true");
            }
        }
        let f = self.p.name(i);
        self.call_named(f, args, ret)
    }
    fn joined(&mut self, form: &str, all: Arg, ret: Ty) -> Ex {
        let all = if is_empty(all.0) { vec![] } else { self.spread(all) };
        let mut texts: Vec<Ex> = vec![];
        let mut next = all.chunks(2);
        for (i, text) in form.split('\0').enumerate() {
            if i > 0 {
                let [(t, x), (by, _)] = next.next().unwrap() else { unreachable!() };
                let (x, is_a_text) = self.as_text(*t, x.clone(), *by);
                if texts.is_empty() && !is_a_text {
                    texts.push(plain("\"\""));
                }
                texts.push(x);
            }
            if !text.is_empty() {
                texts.push(plain(&quoted(text)));
            }
        }
        let all = texts.into_iter().reduce(|a, b| Ex::two("+", PLUS, a, b)).unwrap_or_else(|| plain("\"\""));
        let is_a_string = matches!(*ret, Kind::Adt(a, _) if adt(a).lang.is_some_and(|l| l.str() == "string"));
        self.set("r", if is_a_string { Ex::call("string_of", vec![all], Does::Nothing) } else { all })
    }
    // WHY: what a type says of itself can change something, so each text is there before the next one is asked for.
    fn as_text(&mut self, mut t: Ty, mut x: Ex, by: Ty) -> (Ex, bool) {
        let (given, Kind::Ref(_, u)) = (x.clone(), *t) else { unreachable!() };
        t = u;
        while let Kind::Ref(_, u) = *t {
            x = x.behind(false);
            t = u;
        }
        let (text, is_a_text) = match *t {
            Kind::Str => (Ex::call("said", vec![x], Does::Reads), true),
            Kind::Adt(..) if lang_of(t) == "string" => (Ex::call("said", vec![Ex::call("all_in", vec![x.behind(false)], Does::Reads)], Does::Reads), true),
            Kind::Int(_) | Kind::Bool => (x.behind(false), false),
            Kind::Char => (Ex::call("char_text", vec![x.behind(false)], Does::Reads), true),
            _ => {
                let by = self.fn_pointer(by);
                (Ex::call("shown_by", vec![by, given], Does::Changes), true)
            }
        };
        (self.set("said", text), is_a_text)
    }
    fn from_table(&mut self, me: Ex, d: Ty, n: usize, mut args: Vec<Arg>, ret: Ty) -> Ex {
        self.p.asked_of_tables.insert(methods(d)[n].0);
        let me = self.set("me", me);
        args.insert(0, (Ty::usize(), me.clone()));
        let f = Ex::of(&format!("{{}}.w.has[{n}]"), WHOLE, vec![(me, MEMBER)]);
        self.call_value(f, args, ret)
    }
    fn call_by(&mut self, k: FnTrait, t: Ty, me: Ex, args: Vec<Arg>, ret: Ty) -> Ex {
        let trait_of = |k| match k { FnTrait::Fn => t_fn(), FnTrait::FnMut => t_fn_mut(), FnTrait::FnOnce => t_fn_once() };
        let me_at = |me: Ex| Ex::pointer(Ex::cell(me), plain("0"), None);
        match *t {
            Kind::FnDef(f, a) => self.call_fn(f, a, args, ret),
            Kind::Fn(..) => {
                let f = if k == FnTrait::FnOnce { me } else { me.behind(false) };
                self.call_value(f, args, ret)
            }
            Kind::Ref(_, u) => {
                let inner = if k == FnTrait::FnOnce { me } else { me.behind(false) };
                self.call_by(if let Kind::Ref(true, _) = *t { FnTrait::FnMut } else { FnTrait::Fn }, u, inner, args, ret)
            }
            Kind::Closure(c, a) => {
                let own = *closure(c).kind.get().unwrap();
                let with = |t: Ty, x: Ex| std::iter::once((t, x)).chain(args.iter().cloned()).collect::<Vec<_>>();
                let i = Inst::Closure(c, a);
                match (k, own) {
                    (FnTrait::FnOnce, FnTrait::FnOnce) => self.call_inst(i, with(t, me), ret),
                    (FnTrait::FnOnce, _) => {
                        let at = if is_empty(t) { plain("nil") } else { me_at(me) };
                        let at = self.set("me", at);
                        let r = self.call_inst(i, with(t.ptr(true), at.clone()), ret);
                        self.drop_at(at, t);
                        r
                    }
                    _ => self.call_inst(i, with(t.ptr(true), me), ret),
                }
            }
            Kind::Dyn(_) => {
                let n = methods(t).iter().position(|m| m.0 == trait_(trait_of(k)).fns[0].1).unwrap();
                self.from_table(me, t, n, args, ret)
            }
            _ => {
                let all = Ty::tuple(&args.iter().map(|a| a.0).collect::<Vec<_>>());
                let x = self.make(all, 0, args.into_iter().map(|a| a.1).collect());
                match reach(trait_(trait_of(k)).fns[0].1, list(&[t, all])) {
                    Reach::Inst(i) => {
                        let mine = if k == FnTrait::FnOnce { t } else { t.ptr(true) };
                        self.call_inst(i, vec![(mine, me), (all, x)], ret)
                    }
                    r => unreachable!("{r:?}"),
                }
            }
        }
    }
    fn spread(&mut self, (t, x): Arg) -> Vec<Arg> {
        let Kind::Tuple(tys) = *t else { unreachable!("{t}") };
        let p = if is_empty(t) { Pl::Empty } else {
            let x = self.set("all", x);
            match x.is_var() { Some(v) => Pl::Own(v), None => unreachable!() }
        };
        tys.iter().enumerate().map(|(i, u)| {
            let p = self.part_of(p.clone(), t, 0, i as u32, *u);
            (*u, self.read(&p))
        }).collect()
    }
    fn text_of(&self, x: &Ex) -> Option<String> {
        let v = x.is_text()?;
        self.p.known.iter().find(|k| k.1 == v)?.0.strip_prefix("text ").map(String::from)
    }
    fn call_fn(&mut self, f: u32, a: Tys, mut args: Vec<Arg>, ret: Ty) -> Ex {
        match reach(f, a) {
            Reach::Inst(Inst::Ctor(a, v, targs)) => {
                let t = mk(Kind::Adt(a, targs));
                self.make(t, v, args.into_iter().map(|a| a.1).collect())
            }
            Reach::Inst(i) => self.call_inst(i, args, ret),
            Reach::Foreign(f) => {
                let name = func(f).name.sym;
                if import_from(name).is_none_or(|m| m.str() != "js") {
                    return self.refuse(format!("`{name}` isn't something that JavaScript has"));
                }
                self.p.holds_something |= name.str() == "holds";
                if !is_from_std(func(f).module) {
                    self.gives(&args);
                }
                if matches!(name.str(), "page_part" | "page_parts" | "drawn_part" | "drawn_parts") {
                    let n = self.p.pages.len();
                    let Some(t) = self.text_of(&args[0].1) else { return self.refuse("a part of the page has to be written where it's used") };
                    let n = match self.p.pages.iter().position(|p| *p == t) {
                        Some(n) => n,
                        None => { self.p.pages.push(t); n }
                    };
                    let id = if is_for(For::Page) { format!("\"t{n}\"") } else { n.to_string() };
                    return Ex::call(name.str(), vec![plain(&id)], Does::Changes);
                }
                let args = args.into_iter().filter(|a| !is_empty(a.0)).map(|a| a.1).collect();
                self.result(Ex::call(name.str(), args, Does::Changes), ret)
            }
            Reach::InTable(n) => {
                let me = args.remove(0).1;
                if let (Kind::Dyn(_), Owner::Trait(t)) = (&*a[0], func(f).owner) {
                    if [t_fn(), t_fn_mut(), t_fn_once()].contains(&t) {
                        args = self.spread(args.remove(0));
                    }
                }
                self.from_table(me, a[0], n as usize, args, ret)
            }
            Reach::CallOfFirstArg(k, t) => {
                let all = args.pop().unwrap();
                let me = args.pop().unwrap().1;
                let all = self.spread(all);
                self.call_by(k, t, me, all, ret)
            }
            Reach::WrittenByTheCompiler(f, a) => self.own(func(f).name.sym.str(), a, args, ret),
        }
    }
    fn drop_at(&mut self, at: Ex, t: Ty) {
        if does_something_when_dropped(t) {
            self.call_inst(Inst::DropInPlace(t), vec![(t.ptr(true), at)], Ty::unit());
        }
    }

    fn taken(&mut self, t: Ty, v: Ex) -> Ex {
        match looks(t) {
            _ if is_copy(t) => self.p.copy(t, v),
            // WHY: this can be a part of another list, and what is written there next isn't for whoever took it.
            Looks::List(..) => Ex::of("{}.slice()", MEMBER, vec![(v, MEMBER)]).does(Does::Reads),
            _ => v,
        }
    }
    fn own(&mut self, name: &str, targs: Tys, args: Vec<Arg>, ret: Ty) -> Ex {
        let t = targs.first().copied().unwrap_or(Ty::unit());
        let mut xs: Vec<Option<Ex>> = args.into_iter().map(|a| Some(a.1)).collect();
        let mut x = |i: usize| xs[i].take().unwrap();
        let int = if let Kind::Int(i) = *t { Some(i) } else { None };
        let num = || int_name(int.unwrap());
        let yes = |b: bool| plain(if b { "true" } else { "false" });
        let behind = |me: &mut Self, p: Ex| if is_empty(t) { Pl::Empty } else { Pl::Behind(me.set("p", p)) };
        let nothing = Does::Nothing;
        match name {
            "size_of" => whole(layout(t).size as i128),
            "align_of" => whole(layout(t).align as i128),
            "size_of_val" | "align_of_val" => {
                let what = if name == "size_of_val" { "size" } else { "align" };
                let p = self.set("p", x(0));
                let (size, align) = size_and_align(t, &p);
                if what == "size" { size } else { align }
            }
            "needs_drop" => yes(does_something_when_dropped(t)),
            "is_int_char_or_bool" => yes(matches!(*t, Kind::Int(_) | Kind::Bool | Kind::Char)),
            "is_the_same_if_its_number_is" => yes(false),
            "is_cloned_by_copying" => yes(is_plain(t)),
            "is_copy" => yes(is_copy(t)),
            "type_name" => self.p.text(&crate::own_fns::name_that_a_program_sees(t)),
            "type_id" => whole(crate::own_fns::type_id(t) as i128),
            "drop_in_place" => {
                self.drop_at(x(0), t);
                plain("undefined")
            }
            // WHY: taking a value and making a second one are the same on Linux, but not where a value is an object.
            "copy_of" => {
                if !is_plain(t) {
                    self.run(Ex::call("can_not_be_copied", vec![], Does::MayStop));
                    return plain("undefined");
                }
                let p = behind(self, x(0));
                let v = self.read(&p);
                let v = self.p.copy(t, v);
                self.set("v", v)
            }
            "read" | "volatile_read" | "atomic_load" => {
                let p = behind(self, x(0));
                let v = self.read(&p);
                let v = self.taken(t, v);
                self.set("v", v)
            }
            "write" | "volatile_write" | "atomic_store" => {
                let p = behind(self, x(0));
                let v = x(1);
                self.write(&p, v);
                plain("undefined")
            }
            "copy" | "copy_apart" => {
                let (a, b, n) = (x(0), x(1), x(2));
                if !is_empty(t) {
                    if n.is_text() == Some("1") {
                        let (p, q) = (behind(self, a), behind(self, b));
                        let v = self.read(&p);
                        let v = if is_plain(t) { self.p.copy(t, v) } else { self.taken(t, v) };
                        self.write(&q, v);
                    } else {
                        let mut all = vec![a, b, n];
                        if is_plain(t) && has_to_be_copied(t) {
                            all.push(plain(&self.p.copier(t)));
                        }
                        self.run(Ex::call("copy", all, Does::Changes));
                    }
                }
                plain("undefined")
            }
            "fill_bytes" => {
                let (p, b, n) = (x(0), x(1), x(2));
                if is_empty(t) {
                    return plain("undefined");
                }
                let blank = self.p.blank(t);
                let blank = blank.is_text().unwrap().to_string();
                let v = match looks(t) {
                    Looks::Whole(i) => Ex::call("filled", vec![b, whole(i.size() as i128), yes(i.signed())], nothing),
                    _ if has_to_be_copied(t) => plain(&format!("() => ({blank})")),
                    _ => plain(&blank),
                };
                self.run(Ex::call(if has_to_be_copied(t) { "fill_with" } else { "fill" }, vec![p, v, n], Does::Changes));
                plain("undefined")
            }
            "compare_bytes" => Ex::call("compare", vec![x(0), x(1), x(2)], Does::Reads),
            "offset" => {
                let (p, n) = (x(0), x(1));
                if n.is_text() == Some("0") { p } else { Ex::call("offset", vec![p, n], nothing) }
            }
            "transmute" => {
                let v = x(0);
                self.same_bytes(v, t, targs[1])
            }
            "uninit" => self.p.blank(t),
            "discriminant" => {
                let p = behind(self, x(0));
                self.number_of_variant(t, &p)
            }
            "slice_parts" => Ex::call("list_at", vec![x(0), x(1)], nothing),
            "slice_len" => with_of(x(0)),
            "add_wrap" | "sub_wrap" | "mul_wrap" => {
                let f = format!("{name}_{}", num());
                Ex::call(&f, vec![x(0), x(1)], nothing)
            }
            "shl_wrap" | "shr_wrap" => {
                let f = format!("{name}_{}", num());
                Ex::call(&f, vec![x(0), x(1)], nothing)
            }
            "add_over" | "sub_over" | "mul_over" => {
                let f = format!("{name}_{}", num());
                Ex::call(&f, vec![x(0), x(1)], nothing)
            }
            "mul_wide" => Ex::call("mul_wrap_u128", vec![x(0), x(1)], nothing),
            "rotate_left_32_or_64" | "count_ones" | "leading_zeros" | "trailing_zeros" | "swap_bytes" => {
                let i = int.unwrap();
                let mut all: Vec<Ex> = vec![x(0)];
                if name.starts_with("rotate") {
                    all.push(x(1));
                }
                all.push(whole(i.size() as i128 * 8));
                let r = Ex::call(name.strip_suffix("_32_or_64").unwrap_or(name), all, nothing);
                if name.starts_with("rotate") || name == "swap_bytes" { cut_to(r, i) } else { r }
            }
            "sqrt64" => Ex::call("Math.sqrt", vec![x(0)], nothing),
            "sqrt32" => Ex::call("Math.fround", vec![Ex::call("Math.sqrt", vec![x(0)], nothing)], nothing),
            "round64" | "round32" => {
                let Kind::Const(h) = *t else { unreachable!() };
                Ex::call(["round_to_even", "Math.floor", "Math.ceil", "Math.trunc"][h as usize], vec![x(0)], nothing)
            }
            "atomic_swap" | "atomic_add" | "atomic_swap_if" => {
                let p = behind(self, x(0));
                let was = self.read(&p);
                let v = self.var("was");
                self.out.push(St::Set(v, was));
                let was = Ex::var(v);
                let new = match name {
                    "atomic_swap" => x(1),
                    "atomic_add" if int.is_some() => Ex::call(&format!("add_wrap_{}", num()), vec![was.clone(), x(1)], nothing),
                    "atomic_add" => return self.refuse(format!("`{t}` can't be added to")),
                    _ => {
                        let old = x(1);
                        let is = self.arith(BinOp::Eq, was.clone(), old, t);
                        Ex::of("{} ? {} : {}", 2, vec![(is, 3), (x(2), 1), (was.clone(), 1)])
                    }
                };
                self.write(&p, new);
                was
            }
            "atomic_fence" | "compiler_fence" | "x86_pause" => plain("undefined"),
            "abort" => {
                self.run(Ex::call("stop", vec![plain("134")], Does::Changes));
                plain("undefined")
            }
            "unreachable_unchecked" => plain("undefined"),
            "hide" => x(0),
            "the_alloc" => plain("new P([], 0)"),
            "the_alloc_zeroed" => Ex::call("new_zeros", vec![plain("nil"), Ex::object(vec![("size".into(), x(0))])], nothing),
            "the_dealloc" => plain("undefined"),
            "the_realloc" => x(0),
            "the_panic" => {
                let f = panic_fn();
                self.call_inst(Inst::Fn(f, &[]), vec![(Ty::usize(), x(0))], Ty::never())
            }
            "the_tests" => {
                let all: Vec<String> = crate::whole::tests().iter().map(|(f, fails)| {
                    let name = path_without_the_crate(func(*f).module, func(*f).name.sym);
                    let name = self.p.text(&name);
                    format!("{{ name: {}, f: {}, fails: {fails} }}", name.is_text().unwrap(), self.p.name(Inst::Fn(*f, &[])))
                }).collect();
                Ex::text(format!("new P([new P([{}], 0, {})], 0)", all.join(", "), all.len()), WHOLE)
            }
            "x86_cpuid" | "x86_rdrand" | "x86_rdtsc" => self.number(0, ret),
            _ => self.refuse(format!("`{name}` can't be in JavaScript")),
        }
    }
    fn same_bytes(&mut self, v: Ex, a: Ty, b: Ty) -> Ex {
        if layout(a).size != layout(b).size {
            return self.refuse(format!("`{a}` and `{b}` aren't as large"));
        }
        let (a, b) = (core(a), core(b));
        let nothing = Does::Nothing;
        match (looks(a), looks(b)) {
            (Looks::Whole(i), Looks::Whole(j)) => whole_to_whole(v, i, j),
            (Looks::Whole(i), Looks::List(e, _)) if *core(e) == Kind::Int(Int::U8) => Ex::call("bytes_of", vec![v, whole(i.size() as i128)], nothing),
            (Looks::List(e, _), Looks::Whole(i)) if *core(e) == Kind::Int(Int::U8) => {
                let r = Ex::call("from_bytes", vec![v], Does::Reads);
                if i.signed() { whole_to_whole(r, if i.size() == 16 { Int::U128 } else { Int::U64 }, i) } else { r }
            }
            (Looks::Whole(_), Looks::Part(n)) => Ex::call(&format!("f{n}_from_bits"), vec![v], nothing),
            (Looks::Part(n), Looks::Whole(i)) => whole_to_whole(Ex::call(&format!("f{n}_to_bits"), vec![v], nothing), if n == 32 { Int::U32 } else { Int::U64 }, i),
            (Looks::Whole(Int::U32), Looks::Char) => v,
            (Looks::Char, Looks::Whole(i)) => whole_to_whole(v, Int::U32, i),
            (Looks::Whole(_), Looks::Bool) => Ex::two("!==", EQUAL, v, plain("0")),
            (Looks::Bool, Looks::Whole(_)) => Ex::of("+{}", PREFIX, vec![(v, PREFIX)]),
            (Looks::Pointer(_), Looks::Pointer(_)) | (Looks::Function, Looks::Function) => v,
            (Looks::Whole(_), Looks::VariantNumber) => {
                let Kind::Adt(e, _) = *b else { unreachable!() };
                let all = number_of_each_variant(e);
                if all.iter().enumerate().all(|(i, n)| *n == i as i128) {
                    return v;
                }
                if let Some(least) = first_if_in_a_row(&all) {
                    return Ex::two("-", PLUS, v, whole(least));
                }
                let all = all.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", ");
                Ex::of(&format!("[{all}].indexOf({{}})"), WHOLE, vec![(v, 1)])
            }
            _ if a == b => v,
            (Looks::List(e, n), Looks::List(f, m)) if n == m => {
                let x = self.same_bytes(plain("v"), e, f);
                if x.is_text() == Some("v") { return v }
                Ex::of(&format!("{{}}.map((v) => {})", x.is_text().unwrap()), WHOLE, vec![(v, MEMBER)]).does(Does::Reads)
            }
            _ => self.refuse(format!("in JavaScript the bytes of a `{a}` can't be a `{b}`")),
        }
    }

    // WHY: as long as nobody else could put another one in its place, it doesn't have to be asked again whose it is.
    fn forget_what_can_be_another(&mut self, s: &Step) {
        if self.copied.is_empty() {
            return;
        }
        let given = match s {
            Step::Set(p, Rv::Ref(true, q) | Rv::Raw(_, q)) => vec![*p, *q],
            Step::Set(p, _) | Step::Call(p, ..) | Step::Drop(p) => vec![*p],
            _ => vec![],
        };
        self.copied.retain(|(c, _)| !given.iter().any(|g| g.local == c.local && c.path.starts_with(g.path)));
    }
    fn step(&mut self, s: &Step) {
        match s {
            Step::Set(p, rv) => {
                let ty = p.path.last().map_or(self.tys[p.local as usize], |l| self.ty(l.1));
                let x = self.value(ty, rv);
                self.put(*p, x);
            }
            Step::Call(p, to, args) => {
                let ret = p.path.last().map_or(self.tys[p.local as usize], |l| self.ty(l.1));
                let args: Vec<Arg> = args.iter().map(|a| {
                    let t = self.val_ty(a);
                    (t, self.val(a))
                }).collect();
                let x = match to {
                    mir::Callee::Fn(f, a, _) => {
                        let a = put_all(a, self.args);
                        let never = ret.is_never() || put(sig(real(*f)).ret, if real(*f) == *f { a } else { &[] }).is_never();
                        self.call_fn(*f, a, args, if never { Ty::never() } else { ret })
                    }
                    mir::Callee::Ptr(v, _) => {
                        let f = self.val(v);
                        self.call_value(f, args, ret)
                    }
                    mir::Callee::ByTraitOfFirstArg(k, t) => {
                        let t = self.ty(*t);
                        let mut args = args;
                        let me = args.remove(0).1;
                        self.call_by(*k, t, me, args, ret)
                    }
                };
                self.put(*p, x);
            }
            Step::Drop(p) => {
                let ty = p.path.last().map_or(self.tys[p.local as usize], |l| self.ty(l.1));
                if does_something_when_dropped(ty) {
                    let (pl, ty) = self.place_to_change(*p);
                    let at = self.pointer(&pl, None);
                    self.drop_at(at, ty);
                }
            }
            Step::CheckIndex { index, list } => {
                let i = self.local(*index);
                let n = self.len(*list);
                let all = self.and_its_place(vec![i, n]);
                self.run(Ex::call("index", all, Does::MayStop));
            }
            Step::FreeEmptiedBox(_) | Step::Dead(_) | Step::KeepFixed { .. } => {}
        }
    }
    fn put(&mut self, p: mir::Place, x: Ex) {
        let ty = p.path.last().map_or(self.tys[p.local as usize], |l| self.ty(l.1));
        if let [before @ .., (Pj::Field(i), _)] = p.path {
            let of = before.last().map_or(self.tys[p.local as usize], |l| self.ty(l.1));
            let is_union = matches!(*of, Kind::Adt(a, _) if adt(a).shape == Shape::Union);
            if is_union && !is_empty(of) && only_part(of).is_none() {
                self.refuse(A_UNION_OF_ONE);
                return;
            }
            if is_union && !is_empty(of) && is_empty(ty) {
                let new = self.p.blank(of);
                return self.put(mir::Place { local: p.local, path: before }, new);
            }
        }
        if is_empty(ty) {
            return if x.does >= Does::MayStop { self.run(x) };
        }
        if p.path.is_empty() && self.is_cell[p.local as usize] && !self.is_set_twice[p.local as usize] {
            let x = Ex::cell(x);
            return self.out.push(St::Set(p.local, x));
        }
        let x = if self.p.sharing.copies_what_it_changes && p.path.len() > 1 { self.set("v", x) } else { x };
        let (pl, _) = self.place_to_change(p);
        self.write(&pl, x);
    }
    fn len(&mut self, p: mir::Place) -> Ex {
        let (pl, t) = self.place(p);
        match *t {
            Kind::Array(_, n) => {
                let Kind::Const(n) = *n else { unreachable!() };
                whole(n)
            }
            _ => {
                let Pl::Behind(p) = pl else { unreachable!() };
                with_of(p)
            }
        }
    }
    fn value(&mut self, ty: Ty, rv: &Rv) -> Ex {
        match rv {
            Rv::Use(v) => self.val(v),
            Rv::Ref(_, q) | Rv::Raw(_, q) => {
                self.is_lent = true;
                let (pl, _) = self.place_for(*q, matches!(rv, Rv::Ref(true, _) | Rv::Raw(true, _)));
                self.is_lent = false;
                if let (Rv::Raw(..), Pl::In(_, Key::Name(n)), true) = (rv, &pl, q.path.iter().any(|p| p.0 == Pj::Deref)) {
                    if let Some(whole) = self.not_there_yet(*q) {
                        let it = self.set("it", Ex::call("made", vec![whole], Does::Changes));
                        return self.pointer(&Pl::In(it, Key::Name(n.clone())), None);
                    }
                }
                self.pointer(&pl, None)
            }
            Rv::Bin(op, [a, b], x, _) => {
                let (a, b) = (self.val(a), self.val(b));
                let x = self.ty(*x);
                if let (true, Looks::Pointer(t)) = (self.is_asked_about_pointers, looks(x)) {
                    self.p.sharing.tells_where(&self.p.made_now, t);
                }
                self.arith(*op, a, b, x)
            }
            Rv::Neg(v, t) => {
                let t = self.ty(*t);
                let v = self.val(v);
                match looks(t) {
                    Looks::Whole(i) => {
                        let all = self.and_its_place(vec![v]);
                        Ex::call(&format!("neg_{}", int_name(i)), all, Does::MayStop)
                    }
                    _ => Ex::of("-{}", PREFIX, vec![(v, WHOLE)]),
                }
            }
            Rv::Not(v, t) => {
                let t = self.ty(*t);
                let v = self.val(v);
                match looks(t) {
                    Looks::Whole(i) => Ex::call(&format!("not_{}", int_name(i)), vec![v], Does::Nothing),
                    _ => Ex::of("!{}", PREFIX, vec![(v, PREFIX)]),
                }
            }
            Rv::Cast(v, from, to) => {
                let (from, to) = (self.ty(*from), self.ty(*to));
                self.cast(v, from, to)
            }
            Rv::Unsize(v, from, to) => {
                let v = self.val(v);
                let (from, to) = (self.ty(*from), self.ty(*to));
                self.unsize(v, from, to)
            }
            Rv::FnPtr(from, _) => {
                let t = self.ty(*from);
                self.fn_pointer(t)
            }
            Rv::Len(q) => self.len(*q),
            Rv::VariantIndex(q) => {
                let (pl, t) = self.place(*q);
                self.variant(&pl, t)
            }
            Rv::Agg(a, _, vals) => {
                let parts: Vec<Ex> = vals.iter().map(|v| self.val(v)).collect();
                match a {
                    Agg::Array if is_empty(ty) => plain("undefined"),
                    Agg::Array => Ex::array(parts),
                    // WHY: only one part of a union is written.
                    Agg::Adt(a, _) if adt(*a).shape == Shape::Union && !is_empty(ty) && only_part(ty).is_none() => self.refuse(A_UNION_OF_ONE),
                    Agg::Adt(a, _) if adt(*a).shape == Shape::Union => {
                        match vals.first().map(|v| self.val_ty(v)) {
                            Some(u) if !is_empty(u) => parts.into_iter().next().unwrap(),
                            _ => self.p.blank(ty),
                        }
                    }
                    Agg::Adt(_, v) => self.make(ty, *v, parts),
                    Agg::Tuple | Agg::Closure(_) => self.make(ty, 0, parts),
                }
            }
            Rv::Repeat(v, _) => {
                let Looks::List(e, n) = looks(ty) else { return plain("undefined") };
                let x = self.val(v);
                if has_to_be_copied(e) {
                    let c = self.p.copier(e);
                    let x = self.set("each", x);
                    Ex::of(&format!("Array.from({{ length: {n} }}, () => ({c}({{}})))"), WHOLE, vec![(x, 1)]).does(Does::Reads)
                } else {
                    Ex::of(&format!("new Array({n}).fill({{}})"), WHOLE, vec![(x, 1)])
                }
            }
        }
    }
    // WHY: memory that was just asked for has nothing in it, and its parts can be written one by one.
    fn not_there_yet(&mut self, q: mir::Place) -> Option<Ex> {
        let n = q.path.iter().rposition(|p| p.0 == Pj::Deref)?;
        if q.path.len() != n + 2 || !in_library(self.at) {
            return None;
        }
        let before = mir::Place { local: q.local, path: &q.path[..n] };
        let (pl, _) = self.place(before);
        Some(self.read(&pl))
    }

    // WHY: whoever else runs meanwhile would have to wait for the lock, and then nobody runs any more who could let go of it.
    fn refuse_to_wait_with_a_lock(&mut self, body: &mir::Body, params: usize) {
        let waits = |s: &Step| matches!(s, Step::Call(_, mir::Callee::Fn(f, ..), _) if shared_instead(*f) == Some("await"));
        if !body.blocks.iter().any(|b| b.steps.iter().any(|(s, _)| waits(s))) {
            return;
        }
        // WHY: what a function was given is in the closure that waits, and that may only be lent to itself.
        let has_one: Vec<bool> = self.tys.iter().map(|t| has_a_lock(match **t { Kind::Ref(_, c) | Kind::Ptr(_, c) if matches!(*c, Kind::Closure(..)) => c, _ => *t })).collect();
        let mut at_start: Vec<Option<Set<u32>>> = vec![None; body.blocks.len()];
        at_start[0] = Some((1..=params as u32).filter(|l| has_one[*l as usize]).collect());
        let mut todo = vec![0];
        let mut said: Set<Span> = Set::default();
        while let Some(b) = todo.pop() {
            let mut now = at_start[b].clone().unwrap();
            let block = &body.blocks[b];
            for (s, at) in &block.steps {
                let goes = |me: &Self, now: &mut Set<u32>, p: &mir::Place| {
                    let t = p.path.last().map_or(me.tys[p.local as usize], |l| me.ty(l.1));
                    if has_a_lock(t) { now.remove(&p.local); }
                };
                mir::each_value_used(s, &mut |v| if let Val::Move(p) = v { goes(self, &mut now, p) });
                match s {
                    Step::Drop(p) => goes(self, &mut now, p),
                    Step::Dead(l) => drop(now.remove(l)),
                    _ => {}
                }
                if waits(s) && !now.is_empty() && said.insert(*at) {
                    error(*at, "a lock is still held here, and whoever else needs it would stop everything. Let go of it before the `.await`");
                }
                if let Step::Set(p, _) | Step::Call(p, ..) = s {
                    if has_one[p.local as usize] { now.insert(p.local); }
                }
            }
            let next = match block.end {
                End::Goto(b) => vec![b],
                End::Switch(_, _, cases, d) => cases.iter().map(|c| c.1).chain([d]).collect(),
                End::Return | End::Never => vec![],
            };
            for n in next {
                let n = n as usize;
                let before = at_start[n].as_ref().map(|s| s.len());
                at_start[n].get_or_insert_with(Set::default).extend(now.iter().copied());
                if before != at_start[n].as_ref().map(|s| s.len()) { todo.push(n); }
            }
        }
    }
    fn body(mut self, body: &mir::Body, params: usize) -> Function {
        self.refuse_to_wait_with_a_lock(body, params);
        for b in &body.blocks {
            for (s, _) in &b.steps {
                if let Step::Set(_, Rv::Ref(_, p) | Rv::Raw(_, p)) = s {
                    let mut t = self.tys[p.local as usize];
                    let mut in_place = true;
                    let mut v = 0;
                    for (j, u) in p.path {
                        let u = self.ty(*u);
                        match j {
                            Pj::AsVariant(n) => {
                                v = *n;
                                continue;
                            }
                            Pj::Field(i) if only_part(t).is_some_and(|o| o.0 == v && o.1 == *i as usize) || matches!(looks(t), Looks::PartOrNull { .. }) => {}
                            _ => in_place = false,
                        }
                        v = 0;
                        t = u;
                    }
                    if in_place && !is_empty(t) && pointer_carries(self.tys[p.local as usize]) == PointerCarries::Nothing {
                        self.is_cell[p.local as usize] = true;
                    }
                }
            }
        }
        let mut flow = Flow { steps: vec![], goes: vec![], returns: None };
        let mut is_set: Vec<bool> = (0..self.tys.len()).map(|l| (1..=params).contains(&l)).collect();
        for (s, _) in body.blocks.iter().flat_map(|b| &b.steps) {
            if let Step::Set(p, _) | Step::Call(p, ..) = s {
                if p.path.is_empty() && std::mem::replace(&mut is_set[p.local as usize], true) {
                    self.is_set_twice[p.local as usize] = true;
                }
            }
        }
        for l in params + 1..self.tys.len() {
            if self.is_cell[l] && self.is_set_twice[l] {
                self.out.push(St::Set(l as Var, Ex::cell(plain("undefined"))));
            }
        }
        let cells_of_params: Vec<usize> = (1..=params).filter(|l| self.is_cell[*l]).collect();
        let mut comes_from: Vec<Vec<usize>> = vec![vec![]; body.blocks.len()];
        for (i, b) in body.blocks.iter().enumerate() {
            b.end.each(|t| comes_from[t as usize].push(i));
        }
        let mut copied_at_the_end: Vec<Vec<(mir::Place, Ex)>> = vec![];
        for (i, b) in body.blocks.iter().enumerate() {
            self.copied = match comes_from[i][..] {
                [before] if before < i => copied_at_the_end[before].clone(),
                _ => vec![],
            };
            for (k, (s, at)) in b.steps.iter().enumerate() {
                self.at = *at;
                self.step(s);
                self.forget_what_can_be_another(s);
                // WHY: a closure that is kept still has the one from this time around.
                if let Step::Dead(l) = *s {
                    let l = l as usize;
                    if l > params && self.is_cell[l] && self.is_set_twice[l] && is_set_after(body, i, k, l as u32) {
                        self.out.push(St::Set(l as Var, Ex::cell(plain("undefined"))));
                    }
                }
            }
            self.at = b.span;
            let goes = match b.end {
                End::Goto(b) => Goes::To(b),
                End::Return => Goes::Return,
                End::Never => Goes::Never,
                End::Switch(v, of, cases, d) => {
                    let of = self.ty(of);
                    let x = self.val(&v);
                    match (looks(of), cases) {
                        (Looks::Empty, _) => Goes::To(cases.first().map_or(d, |c| c.1)),
                        (Looks::Bool, [(n, c)]) => if *n == 1 { Goes::If(x, *c, d) } else { Goes::If(x, d, *c) },
                        (Looks::Bool, [(n, c), (_, e)]) => if *n == 1 { Goes::If(x, *c, *e) } else { Goes::If(x, *e, *c) },
                        _ => {
                            let nothing_left = body.blocks[d as usize].steps.is_empty() && matches!(body.blocks[d as usize].end, End::Never);
                            let case = |me: &mut Self, n: i128| me.number(n, of);
                            match cases {
                                [(n, c)] => {
                                    let n = case(&mut self, *n);
                                    Goes::If(Ex::two("===", EQUAL, x, n), *c, d)
                                }
                                [(n, c), (_, e)] if nothing_left => {
                                    let n = case(&mut self, *n);
                                    Goes::If(Ex::two("===", EQUAL, x, n), *c, *e)
                                }
                                _ => Goes::Choose(x, cases.iter().map(|(n, c)| (case(&mut self, *n).is_text().unwrap().to_string(), *c)).collect(), d),
                            }
                        }
                    }
                }
            };
            flow.steps.push(std::mem::take(&mut self.out));
            flow.goes.push(goes);
            copied_at_the_end.push(std::mem::take(&mut self.copied));
        }
        let ret = self.tys[0];
        if !is_empty(ret) && !ret.is_never() {
            flow.returns = Some(self.local(0));
        }
        self.finish(flow, params, &cells_of_params)
    }
    fn finish(self, flow: Flow, params: usize, cells: &[usize]) -> Function {
        let mut order: Vec<usize> = (0..self.vars.len()).collect();
        // WHY: what a function is given comes first, whatever its number was in the steps.
        let given: Vec<usize> = (1..=params).filter(|l| !is_empty(self.tys[*l])).collect();
        order.retain(|v| !given.contains(v));
        let order: Vec<usize> = given.iter().copied().chain(order).collect();
        let mut to = vec![0; order.len()];
        order.iter().enumerate().for_each(|(i, v)| to[*v] = i as Var);
        let mut vars: Vec<Option<Called>> = self.vars.into_iter().map(Some).collect();
        let mut vars: Vec<Called> = order.iter().enumerate().map(|(i, v)| Called { is_param: i < given.len(), ..vars[*v].take().unwrap() }).collect();
        let mut steps = vec![];
        for l in cells {
            let cell = vars.len() as Var;
            vars.push(Called::new(vars[to[*l] as usize].name.clone()));
            steps.push(St::Set(cell, Ex::cell(Ex::var(to[*l]))));
            to[*l] = cell;
        }
        steps.extend(renumbered(in_order(flow), &to));
        Function { params: given.len(), vars, steps, does: Does::Changes, labels: 1 << 31, is_used_once: false }
    }
}
fn core_with_variants(mut t: Ty) -> Ty {
    loop {
        if let Kind::Adt(a, _) = *t {
            if adt(a).shape == Shape::Enum {
                return t;
            }
        }
        match only_part(t) {
            Some((_, _, f)) => t = f,
            None => return t,
        }
    }
}
fn size_and_align(t: Ty, p: &Ex) -> (Ex, Ex) {
    let l = layout(t);
    match *t {
        _ if pointer_carries(t) == PointerCarries::Nothing => (whole(l.size as i128), whole(l.align as i128)),
        Kind::Dyn(_) => (Ex::of("{}.w.size", WHOLE, vec![(p.clone(), MEMBER)]), Ex::of("{}.w.align", WHOLE, vec![(p.clone(), MEMBER)])),
        Kind::Str => (with_of(p.clone()), plain("1")),
        Kind::Slice(e) => (Ex::two("*", TIMES, with_of(p.clone()), whole(layout(e).size as i128)), whole(layout(e).align as i128)),
        _ => {
            let fields = field_types_of(t, 0);
            let (size, align) = size_and_align(*fields.last().unwrap(), p);
            let most = Ex::call("Math.max", vec![whole(l.align as i128), align.clone()], Does::Nothing);
            let start = whole(l.fields_at[0][fields.len() - 1] as i128);
            let end = Ex::two("+", PLUS, Ex::call("up", vec![start, align], Does::Nothing), size);
            (Ex::call("up", vec![end, most.clone()], Does::Nothing), most)
        }
    }
}
fn is_list(t: Ty) -> bool {
    matches!(*core(t), Kind::Slice(_) | Kind::Str)
}
fn object_of(p: Ex) -> Ex {
    p.of_pointer("o")
}
fn key_of(p: Ex) -> Ex {
    p.of_pointer("k")
}
fn with_of(p: Ex) -> Ex {
    p.of_pointer("w")
}
fn first_if_in_a_row(all: &[i128]) -> Option<i128> {
    let is_small = |n: &i128| n.unsigned_abs() < 1 << 31;
    all.iter().enumerate().all(|(i, n)| *n == all[0] + i as i128 && is_small(n)).then_some(all[0])
}
pub fn shared_instead(f: u32) -> Option<&'static str> {
    ast::attr(func(f).ast.attrs, sym("js")).and_then(|a| a.toks.iter().find(|t| t.t == crate::lex::T::Str)).map(|t| t.sym.str())
}

impl Program {
    fn writer(&mut self, args: Tys) -> Writer<'_> {
        Writer { p: self, args, vars: vec![], tys: vec![], is_cell: vec![], is_lent: false, is_ours: false, is_asked_about_pointers: false, will_change: false, goes_in: None, copied: vec![], is_set_twice: vec![], out: vec![], at: Span(0) }
    }
    fn make(&mut self, i: Inst) -> Option<Function> {
        let (params, ret) = sig_of(i);
        let (args, body) = match i {
            Inst::Fn(f, a) => (a, Some(fn_body(f))),
            Inst::Closure(c, a) => (a, Some(Some(closure_body(c)))),
            Inst::ConstOrStartOfStatic(c, a) => (a, Some(const_body(c))),
            Inst::ConstWithoutAName(b, a) => {
                let mut w = self.writer(a);
                w.named_as_in(b.0);
                return Some(w.body(b.0, 0));
            }
            Inst::ClosureAsFn(_, a) | Inst::Ctor(_, _, a) => (a, None),
            _ => (&[][..], None),
        };
        let mut w = self.writer(args);
        if let Some(body) = body {
            let Some(body) = body else {
                error(Span(0), format!("`{}` has no body", inst_name(i)));
                return None;
            };
            w.named_as_in(&body);
            if matches!(i, Inst::Fn(f, _) if tells_how_much_room(f)) {
                w.p.sharing.is_lost_in(&w.p.made_now);
            }
            w.is_asked_about_pointers = params.iter().any(|t| is_a_raw_one(*t));
            w.is_ours = matches!(i, Inst::Fn(f, _) if is_a_clone_part_by_part(f));
            return Some(w.body(&body, params.len()));
        }
        w.is_ours = true;
        w.vars.push(Called::new("r"));
        w.tys.push(ret);
        for t in &params {
            w.vars.push(Called::new("v"));
            w.tys.push(*t);
        }
        w.is_cell = vec![false; w.tys.len()];
        w.is_set_twice = w.is_cell.clone();
        let given: Vec<Arg> = params.iter().enumerate().map(|(i, t)| (*t, if is_empty(*t) { plain("undefined") } else { Ex::var(i as Var + 1) })).collect();
        let x = match i {
            Inst::DropInPlace(t) => {
                w.drop_all(t, given[0].1.clone());
                plain("undefined")
            }
            Inst::CallBehindPointer(k, t, _) => {
                let me = given[0].1.clone();
                let me = if k != FnTrait::FnOnce { me } else if is_empty(t) { plain("undefined") } else { me.behind(false) };
                w.call_by(k, t, me, given[1..].to_vec(), ret)
            }
            Inst::ClosureAsFn(c, a) => {
                let t = mk(Kind::Closure(c, a));
                let mut all = vec![(t.ptr(true), plain("nil"))];
                if *closure(c).kind.get().unwrap() == FnTrait::FnOnce {
                    all[0] = (t, plain("undefined"));
                }
                all.extend(given);
                w.call_inst(Inst::Closure(c, a), all, ret)
            }
            Inst::Ctor(_, v, _) => w.make(ret, v, given.into_iter().map(|g| g.1).collect()),
            Inst::CloneOfParts(t) => w.clone_of_parts(t, given[0].1.clone()),
            _ => unreachable!(),
        };
        let nothing = is_empty(ret) || ret.is_never();
        if nothing {
            w.run(x);
        } else {
            w.out.push(St::Set(0, x));
        }
        let flow = Flow { steps: vec![std::mem::take(&mut w.out)], goes: vec![Goes::Return], returns: if nothing { None } else { Some(Ex::var(0)) } };
        Some(w.finish(flow, params.len(), &[]))
    }
}
impl Writer<'_> {
    fn named_as_in(&mut self, body: &mir::Body) {
        for v in &body.vars {
            let t = self.ty(v.ty);
            self.tys.push(t);
            self.vars.push(Called::new(v.name.map_or("t".into(), |n| word(n.str()))));
        }
        self.is_cell = vec![false; self.tys.len()];
        self.is_set_twice = self.is_cell.clone();
    }
    fn drop_all(&mut self, t: Ty, p: Ex) {
        if let Some(e) = match *t { Kind::Slice(e) | Kind::Array(e, _) => Some(e), _ => None } {
            let (list, n) = match *t {
                Kind::Array(_, n) => {
                    let Kind::Const(n) = *n else { unreachable!() };
                    (Ex::call("first", vec![p], Does::Reads), whole(n))
                }
                _ => (p.clone(), with_of(p)),
            };
            let f = self.p.name(Inst::DropInPlace(e));
            return self.run(Ex::call("each", vec![list, n, plain(&f)], Does::Changes));
        }
        match *t {
            Kind::Dyn(_) => {
                self.calls_who_knows_whom();
                self.run(Ex::of("{}.w.drop?.({})", WHOLE, vec![(p.clone(), MEMBER), (p, 1)]).does(Does::Changes));
            }
            Kind::Adt(a, args) if adt(a).lang.is_some_and(|l| l.str() == "box") => self.drop_at(p.behind(false), args[0]),
            Kind::Adt(a, _) => {
                if let Some(i) = drop_impl(t) {
                    self.call_inst(i, vec![(t.ptr(true), p.clone())], Ty::unit());
                }
                match adt(a).shape {
                    Shape::Union => {}
                    Shape::Struct => self.drop_parts(t, 0, p),
                    Shape::Enum => {
                        let with: Vec<u32> = variants_that_can_be(t).into_iter().filter(|v| field_types_of(t, *v).iter().any(|f| does_something_when_dropped(*f))).collect();
                        let which = self.variant(&Pl::Behind(p.clone()), t);
                        let mut cases = vec![];
                        for v in with {
                            let before = std::mem::take(&mut self.out);
                            self.drop_parts(t, v, p.clone());
                            cases.push((vec![v.to_string()], std::mem::replace(&mut self.out, before)));
                        }
                        self.out.push(St::Choose(0, which, cases, vec![]));
                    }
                }
            }
            _ => self.drop_parts(t, 0, p),
        }
    }
    fn drop_parts(&mut self, t: Ty, v: u32, p: Ex) {
        for (i, f) in field_types_of(t, v).iter().copied().enumerate() {
            if does_something_when_dropped(f) {
                let part = self.part_of(Pl::Behind(p.clone()), t, v, i as u32, f);
                let at = self.pointer(&part, None);
                self.drop_at(at, f);
            }
        }
    }
    fn clone_of_parts(&mut self, t: Ty, p: Ex) -> Ex {
        if is_empty(t) {
            return plain("undefined");
        }
        let whole_thing = Pl::Behind(p);
        if is_copy(t) {
            let x = self.read(&whole_thing);
            return self.p.copy(t, x);
        }
        let clone = trait_(t_clone()).fns.iter().find(|f| f.0 == kw::clone).unwrap().1;
        let mut parts = vec![];
        for (i, f) in field_types_of(t, 0).iter().copied().enumerate() {
            let part = self.part_of(whole_thing.clone(), t, 0, i as u32, f);
            parts.push(if is_copy(f) {
                let x = self.read(&part);
                self.p.copy(f, x)
            } else {
                let at = self.pointer(&part, None);
                self.call_fn(clone, list(&[f]), vec![(f.refer(false), at)], f)
            });
        }
        self.make(t, 0, parts)
    }
}

#[derive(Default)]
pub struct Made {
    pub script: String,
    pub parts_of_the_page: Vec<String>,
}
fn is_ours(m: u32) -> bool { is_from_std(m) || crate_named(sym("web")) == Some(module(m).root) }
// WHY: the name of a part of an object isn't a use of what has the same name.
fn each_name(s: &str, f: &mut dyn FnMut(&str)) {
    each_place_of_a_name(s, &mut |from, to| f(&s[from..to]));
}
fn renamed(s: &str, new: &Map<String, String>) -> String {
    let mut out = String::with_capacity(s.len());
    let mut done = 0;
    each_place_of_a_name(s, &mut |from, to| if let Some(n) = new.get(&s[from..to]) {
        out.push_str(&s[done..from]);
        out.push_str(n);
        done = to;
    });
    out + &s[done..]
}
// WHY: many types have the same parts, so what is made for each of them often comes out the same.
fn each_only_once(all: &mut Lines, stays: &str) {
    loop {
        let without_its_name = |n: &str, t: &str| renamed(t, &[(n.to_string(), "_".to_string())].into_iter().collect());
        let mut first: Map<String, String> = all.iter().filter(|l| l.0 == stays).map(|(n, t)| (without_its_name(n, t), n.clone())).collect();
        let mut same: Map<String, String> = Map::default();
        all.retain(|(n, t)| {
            if n == stays || !["function ", "async function ", "const shape_"].iter().any(|s| t.starts_with(s)) {
                return true;
            }
            let text = without_its_name(n, t);
            match first.get(&text) {
                Some(o) => { same.insert(n.clone(), o.clone()); false }
                None => { first.insert(text, n.clone()); true }
            }
        });
        if same.is_empty() {
            return;
        }
        all.iter_mut().for_each(|l| l.1 = renamed(&l.1, &same));
    }
}
fn each_place_of_a_name(s: &str, f: &mut dyn FnMut(usize, usize)) {
    let b = s.as_bytes();
    let is_part = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c == b'$';
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'"' {
            i += 1;
            while i < b.len() && b[i] != b'"' {
                i += 1 + (b[i] == b'\\') as usize;
            }
            i += 1;
        } else if is_part(b[i]) {
            let from = i;
            while i < b.len() && is_part(b[i]) {
                i += 1;
            }
            let after_a_dot = s[..from].ends_with('.') && !s[..from].ends_with("...");
            if !after_a_dot && !s[i..].starts_with(": ") {
                f(from, i);
            }
        } else {
            i += 1;
        }
    }
}
type Lines = Vec<(String, String)>;
fn split_by_name(all: &str) -> Lines {
    let mut out: Lines = vec![];
    for l in all.lines() {
        match declared(l) {
            Some(n) => out.push((n.to_string(), format!("{l}\n"))),
            None => if let Some(last) = out.last_mut() { last.1.push_str(l); last.1.push('\n') },
        }
    }
    out
}
fn has_a_lock(t: Ty) -> bool {
    fn look(t: Ty, seen: &mut Set<Ty>) -> bool {
        if !seen.insert(t) {
            return false;
        }
        match *t {
            Kind::Adt(a, _) if is_from_std(adt(a).module) && ["MutexGuard", "RwLockReadGuard", "RwLockWriteGuard"].contains(&adt(a).name.sym.str()) => true,
            Kind::Adt(a, args) => args.iter().any(|t| look(*t, seen)) || (0..adt(a).variants.len() as u32).any(|v| field_types_of(t, v).iter().any(|t| look(*t, seen))),
            Kind::Tuple(_) | Kind::Closure(..) => field_types_of(t, 0).iter().any(|t| look(*t, seen)),
            Kind::Array(t, _) => look(t, seen),
            _ => false,
        }
    }
    look(t, &mut Set::default())
}
pub fn make(main: u32, name: &str) -> Made {
    if !crate::whole::refuse_functions_of_the_server_for_any_type() {
        return Made::default();
    }
    // WHY: only once all is made is it known whether anything is ever held, which makes what waits longer, and which changes can't share what they leave alone.
    let mut known = Known::default();
    loop {
        match made(main, name, known) {
            Ok(m) => return m,
            Err(more) => known = more,
        }
    }
}
#[derive(Default)]
struct Known {
    is_held: bool,
    can_not_share: Set<(Ty, Ty)>,
}
fn made(main: u32, name: &str, known: Known) -> Result<Made, Known> {
    let knows_what_is_held = known.is_held;
    let mut p = Program { knows_what_is_held, sharing: Sharing::new(known.can_not_share), ..Program::default() };
    let start = p.name(Inst::Fn(main, &[]));
    if is_for(For::Server) {
        p.name_calls_from_outside();
    }
    loop {
        while let Some((i, copies_what_it_changes, name)) = p.todo.pop() {
            crate::lower::LOWERED_NOW.set(Some(i));
            p.made_now = name.clone();
            p.sharing.copies_what_it_changes = copies_what_it_changes;
            if let Some(f) = p.make(i) {
                p.functions.push((name, f));
            }
            crate::lower::LOWERED_NOW.set(None);
        }
        p.sharing.copies_what_it_changes = false;
        p.name_what_tables_are_asked_for();
        if p.todo.is_empty() {
            break;
        }
    }
    p.write_tables();
    p.waits.iter().filter(|w| !p.can_wait.contains(&w.0)).for_each(|w| error(w.1, "only something `async` can wait"));
    if is_for(For::Page) && !ITS_SERVER_IS_A_PROGRAM.load(std::sync::atomic::Ordering::Relaxed) {
        crate::whole::functions_of_the_server().filter(|f| [false, true].iter().any(|copies| p.names.contains_key(&(Inst::Fn(*f, &[]), *copies)))).for_each(|f| error(func(f).name.span, "this page has no server that could do this. `--server` and `--serve` make one, and `--js` doesn't"));
    }
    stop_if_failed();
    if p.holds_something && !p.can_wait.is_empty() && !knows_what_is_held {
        return Err(Known { is_held: true, can_not_share: p.sharing.can_not });
    }
    if let Some(can_not_share) = p.sharing.what_can_not_after_all() {
        return Err(Known { is_held: knows_what_is_held, can_not_share });
    }
    if !is_for(For::Page) {
        p.lines.push(format!("const parts_of_the_page = [{}];", p.pages.iter().map(|t| quoted(t)).collect::<Vec<_>>().join(", ")));
        p.lines.push(format!("const name_of_the_page = {};", quoted(name)));
        p.lines.push(format!("const start_of_the_page = {};", quoted(&start_of_the_page(name))));
    }
    let mut waiting: Map<String, Function> = Map::default();
    let mut order = vec![];
    for (n, f) in p.functions.drain(..) {
        order.push(n.clone());
        waiting.insert(n, f);
    }
    if is_for(For::Page) && p.names.keys().any(|(i, _)| matches!(i, Inst::Fn(f, _) if ast::attr(func(*f).ast.attrs, sym("change")).is_some())) {
        let mut calls: Map<String, Vec<String>> = Map::default();
        for (n, f) in &waiting {
            let all = calls.entry(n.clone()).or_default();
            f.calls(&mut |c| all.push(c.to_string()));
            f.texts(&mut |t| each_name(t, &mut |c| all.push(c.to_string())));
        }
        for (n, l) in split_by_name(&p.lines.join("\n")) {
            each_name(&l, &mut |c| if c != n { calls.entry(n.clone()).or_default().push(c.to_string()) });
        }
        both::refuse_changes_that_could_differ(&p.names, &p.statics_that_change, &calls);
        stop_if_failed();
    }
    let mut uses: Map<String, u32> = Map::default();
    let mut is_used = |n: &str| *uses.entry(n.to_string()).or_insert(0) += 1;
    waiting.values().for_each(|f| {
        f.calls(&mut is_used);
        f.texts(&mut |t| each_name(t, &mut is_used));
    });
    p.lines.iter().for_each(|l| each_name(l, &mut is_used));
    uses.iter().filter(|m| *m.1 == 1).for_each(|(n, _)| if let Some(f) = waiting.get_mut(n) { f.is_used_once = true });
    let mut done: Map<String, Function> = Map::default();
    // WHY: what a function calls is made short first, so that it can be put into the function if it's small.
    let mut todo: Vec<(String, bool)> = vec![(start.clone(), false)];
    let mut seen: Set<String> = Set::default();
    todo.extend(order.iter().map(|n| (n.clone(), false)));
    todo.reverse();
    while let Some((n, called_are_done)) = todo.pop() {
        if called_are_done {
            if let Some(mut f) = waiting.remove(&n) {
                f.settle(&done);
                done.insert(n, f);
            }
        } else if let (true, Some(f)) = (seen.insert(n.clone()), waiting.get(&n)) {
            todo.push((n, true));
            f.calls(&mut |c| if !seen.contains(c) { todo.push((c.to_string(), false)) });
        }
    }
    let taken = |n: &str| p.taken.contains_key(n) || is_shared(n);
    let mut all: Lines = split_by_name(shared());
    let shared_count = all.len();
    let mut ours = split_by_name(&p.lines.join("\n"));
    let mut texts: Lines = order.iter().filter_map(|n| Some((n.clone(), done.get(n)?.show(n, &taken, knows_what_is_held)))).collect();
    texts.reverse();
    ours.extend(texts);
    each_only_once(&mut ours, &start);
    all.extend(ours);
    let mut by_name: Map<String, usize> = Map::default();
    all.iter().enumerate().for_each(|(i, l)| drop(by_name.insert(l.0.clone(), i)));
    let mut needed: Set<String> = Set::default();
    let mut numbers: Vec<String> = vec![];
    let mut todo = vec![start.clone(), "start".into()];
    while let Some(n) = todo.pop() {
        if !needed.insert(n.clone()) {
            continue;
        }
        let text = match by_name.get(&n) {
            Some(i) => all[*i].1.clone(),
            None => match made_for_numbers(&n) {
                Some(t) => {
                    numbers.push(t.clone());
                    t
                }
                None => continue,
            },
        };
        each_name(&text, &mut |w| if !needed.contains(w) { todo.push(w.to_string()) });
    }
    numbers.sort_unstable();
    let mut script = String::new();
    for (i, (n, t)) in all.iter().enumerate() {
        if i == shared_count {
            numbers.iter().for_each(|n| script.push_str(&format!("{n}\n")));
        }
        if needed.contains(n) {
            script.push_str(t);
        }
    }
    script.push_str(&format!("{}start({start});\n", if is_for(For::Server) { "export default " } else { "" }));
    let mut script = as_written(&script);
    if !std::env::var("FRDE_READABLE").is_ok() {
        script = small::small(&script);
    }
    Ok(Made { script, parts_of_the_page: p.pages })
}
fn start_of_the_page(name: &str) -> String {
    format!("<!doctype html>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width\">\n<title>{name}</title>\n<link rel=\"stylesheet\" href=\"{name}.css\">\n<body>\n")
}
pub fn page(name: &str, m: &Made) -> String {
    let parts: String = m.parts_of_the_page.iter().enumerate().map(|(i, p)| format!("<template id=\"t{i}\">{p}</template>\n")).collect();
    format!("{}{parts}<script type=\"module\" src=\"{name}.js\"></script>\n", start_of_the_page(name))
}
