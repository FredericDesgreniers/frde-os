// Random programs, as they are on Linux against what they are in JavaScript: node programs.mjs <frde> <folder> [how many] [first seed]
// Each has functions that copy, change, lend and drop parts of parts, read before they call what changes it, and make values anew from their own parts.
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const [frde, folder, many = "4", from = "1"] = process.argv.slice(2);
let seed;
const random = (n) => (seed = (Math.imul(seed, 1103515245) + 12345) >>> 0, (seed >>> 8) % n);
const one_of = (l) => l[random(l.length)];

const START = `use std::{cell::{Cell, RefCell}, mem, rc::Rc};
#[derive(Clone, Copy, Debug, PartialEq)] struct P { a: u32, b: u32 }
#[derive(Clone, Copy, Debug, PartialEq)] struct W(P);
#[derive(Clone, Copy, Debug, PartialEq)] struct Q { p: P, l: [u32; 3], t: (u32, P) }
#[derive(Clone, Copy, Debug, PartialEq)] enum E { No, One(P), Two { q: Q, n: u32 }, Num(u32) }
#[derive(Clone, Debug, PartialEq)] struct H { c: Cell<P>, n: Cell<u32>, w: W, q: Q, o: Option<P>, e: E, v: Vec<P>, r: [P; 2] }
#[derive(Clone, Debug, PartialEq)] enum T { No, Text(String), Num(u32), Two { p: P, n: u32 }, Many(Vec<T>) }
fn next(t: &mut T, by: u32) { match t { T::No => *t = T::Num(by), T::Text(s) => s.push('x'), T::Num(n) => *n = mix(*n, by), T::Two { p, n } => { p.a = mix(p.a, *n); *n = by; } T::Many(l) => for t in l.iter_mut() { next(t, by) } } }
fn mix(n: u32, by: u32) -> u32 { n.wrapping_mul(31).wrapping_add(by) % 1000 }
fn swapped(mut p: P) -> P { mem::swap(&mut p.a, &mut p.b); p.a = mix(p.a, 1); p }
fn turned(mut q: Q, p: P) -> Q { let old = q.p; q.p = p; q.t.1 = old; q.l[1] = p.a; q }
fn of_e(e: &E) -> u32 { match e { E::No => 0, E::One(p) => p.a, E::Two { q, n } => mix(q.p.b, *n), E::Num(n) => *n } }
fn change(p: &mut P) -> u32 { p.a = mix(p.a, p.b); p.b }
fn part(q: &mut Q) -> &mut P { if q.l[0] % 2 == 0 { &mut q.p } else { &mut q.t.1 } }
fn grows(h: &mut H, n: u32) -> u32 {
    for i in 0..3 { h.q.p.a = mix(h.q.p.a, i + n); h.n.set(mix(h.n.get(), i)); h.v.push(P { a: i, b: n }); h.q.l[1] += 1; }
    if h.v.len() > 6 { h.v.truncate(2); h.o = None; }
    h.w.0 = swapped(h.w.0); h.c.set(h.w.0);
    h.q.p.b
}
fn bumps(c: &Cell<u32>, d: &Cell<P>) -> u32 { for i in 0..3 { c.set(mix(c.get(), i)); d.set(P { a: i, ..d.get() }); } if c.get() > 990 { println!("  much"); } c.get() }
fn slow(n: u32) -> u32 { let mut t = n; for i in 0..3 { t = mix(t, i); } if t > 1000 { println!("  much"); } t }
fn bump(c: &Cell<u32>, n: u32) -> u32 { for i in 0..n { c.set(mix(c.get(), i)); } if c.get() > 1000 { println!("  much"); } c.get() }
fn longer(l: &mut Vec<u32>) -> u32 { for i in 0..2 { l[0] = mix(l[0], i); l.push(i); } if l.len() > 900 { println!("  long"); } l[0] }
fn out(all: [u32; 14]) { println!("{all:?}"); }
fn pages(all: u32) -> u32 { all / 50 + 1 }
struct D(u32, Option<Box<D>>);
impl Drop for D { fn drop(&mut self) { println!("  drop {}", self.0); } }
fn d(n: u32) -> D { D(n, None) }
fn through(d: D, stops: bool) -> Option<D> { if stops { return None; } Some(d) }
fn new_h(n: u32) -> H { let p = P { a: n, b: n + 1 }; H { c: Cell::new(p), n: Cell::new(n), w: W(p), q: Q { p, l: [n, 1, 2], t: (n, p) }, o: Some(p), e: E::One(p), v: vec![p], r: [p; 2] } }
`;
const PARTS = {
  P: { a: "u", b: "u" }, W: { 0: "P" }, Q: { p: "P", l: "L", "t.0": "u", "t.1": "P" }, L: { "[0]": "u", "[2]": "u" },
  H: { w: "W", q: "Q", o: "O", e: "E", v: "V", r: "R" }, R: { "[0]": "P", "[1]": "P" }, T: {}, u: {}, E: {}, O: {}, V: {},
};
const NAMES = { u: "u32", P: "P", W: "W", Q: "Q", T: "T", L: "[u32; 3]", E: "E", O: "Option<P>", R: "[P; 2]", H: "H", V: "Vec<P>" };

function body(given = [["x", "u"], ["h", "H"]]) {
  let count = 0, depth = 0;
  let locals = given;
  let drops = [];
  const fresh = (l = "v") => `${l}${++count}`;
  // All places of a type, as [text, local].
  const places = (type, not) => {
    const all = [];
    const go = (text, t, of) => {
      if (t === type) all.push([text, of]);
      for (const [n, u] of Object.entries(PARTS[t])) go(n[0] === "[" ? text + n : `${text}.${n}`, u, of);
      if (t === "L") all.push(...(type === "u" ? [[`${text}[(x % 3) as usize]`, of]] : []));
      if (t === "R" && type === "P") all.push([`${text}[(x % 2) as usize]`, of]);
    };
    for (const [n, t] of locals) if (n !== not) go(n, t, n);
    return all;
  };
  const place = (type, not) => { const l = places(type, not); return l.length ? one_of(l) : null; };
  const inside = (f) => { const was = locals, had = drops; locals = [...locals]; drops = []; depth++; const r = f(); depth--; locals = was; drops = had; return r; };
  const expr = (type, d = 0) => {
    const at = place(type);
    if (at && type === "T" && random(3)) return `${at[0]}.clone()`;
    if (at && type !== "T" && (d > 2 || random(3) === 0) && type !== "H" && type !== "V") return at[0];
    const e = (t) => expr(t, d + 1);
    if (type === "u") {
      if (d > 2) return `${random(50)}`;
      return one_of([
        () => `${random(50)}`, () => `mix(${e("u")}, ${e("u")})`, () => `of_e(&${e("E")})`, () => `${e("P")}.${one_of(["a", "b"])}`,
        () => `{ let p = ${e("P")}; mix(p.a, p.b) }`, () => `h.c.get().${one_of(["a", "b"])}`, () => "h.n.get()", () => "(h.v.len() as u32)", () => `Cell::new(${e("Q")}).get().p.b`,
        () => `h.o.map_or(7, |p| p.b)`, () => `(if ${random(9)}u32 ${one_of(["<", "<=", ">", ">="])} ${random(9)} { ${e("u")} } else { ${e("u")} })`,
        () => `(match ${random(9)}i64.wrapping_sub(${random(3)}) { 0..=3 => ${e("u")}, 5 => ${random(9)}, _ => ${random(9)} })`, () => `pages(${random(90)})`,
        () => `((-${1 + random(9)}${one_of(["i8", "i32", "i64"])} as u128 % 997) as u32)`, () => `((((${e("u")}) as i64 - 500) as u128 >> 100) as u32 % 100)`, () => `(((${e("u")}) as u64 * 4294967311 % 977) as u32)`,
        () => `((-${1 + random(9)}i32 as ${one_of(["u8", "u16"])}) as u32)`, () => `(((-${1 + random(9)}i64 as u64) / 3 % 1000) as u32)`, () => `((((${e("u")}) as i32 - 700).rem_euclid(13)) as u32)`, () => `((${e("P")} == ${e("P")}) as u32)`, () => `${e("L")}.iter().fold(0, |a, b| mix(a, *b))`,
      ])();
    }
    if (type === "P") return d > 3 ? `P { a: ${random(50)}, b: 1 }` : one_of([
      () => `P { a: ${e("u")}, b: ${e("u")} }`, () => `P { b: ${e("u")}, ..${e("P")} }`, () => `swapped(${e("P")})`, () => `${e("Q")}.p`, () => `${e("W")}.0`, () => "h.c.get()",
      () => `h.c.replace(${e("P")})`, () => `h.o.unwrap_or(${e("P")})`, () => `if (${e("u")}) % 2 == 0 { ${e("P")} } else { ${e("P")} }`, () => `match (${e("E")}) { E::One(p) => p, E::Two { q, .. } => q.t.1, _ => ${e("P")} }`,
      () => `h.v.last().copied().unwrap_or(${e("P")})`, () => `(|p: P| P { a: p.b, b: p.a })(${e("P")})`,
    ])();
    if (type === "W") return `W(${e("P")})`;
    if (type === "L") return `[${e("u")}, ${e("u")}, ${random(9)}]`;
    if (type === "R") return one_of([() => `[${e("P")}, ${e("P")}]`, () => `[${e("P")}; 2]`])();
    if (type === "Q") return d > 2 ? `h.q` : one_of([() => `Q { p: ${e("P")}, l: ${e("L")}, t: (${e("u")}, ${e("P")}) }`, () => `turned(${e("Q")}, ${e("P")})`, () => `Q { p: ${e("P")}, ..${e("Q")} }`])();
    if (type === "E") return one_of([() => "E::No", () => `E::One(${e("P")})`, () => `E::Num(${e("u")})`, () => (d > 2 ? "h.e" : `E::Two { q: ${e("Q")}, n: ${e("u")} }`)])();
    if (type === "O") return one_of([() => "None", () => `Some(${e("P")})`, () => `h.v.get(${random(3)}).copied()`, () => `h.o.take()`])();
    if (type === "T") return one_of([() => "T::No", () => `T::Text("${random(9)}".into())`, () => `T::Num(${e("u")})`, () => `T::Two { p: ${e("P")}, n: ${e("u")} }`, () => (d > 2 ? "T::No" : `T::Many(vec![${e("T")}, ${e("T")}])`)])();
    throw new Error(type);
  };
  const block = () => inside(() => lines(1 + random(3)));
  const lines = (n) => Array.from({ length: n }, line).join("\n");
  const any = ["u", "P", "W", "Q", "L", "E", "O", "R", "T"];
  // What is worked out first can't be in the way of what is changed.
  const line = () => {
    const type = one_of(any), t = fresh("t");
    const [to, of] = place(type) ?? [null];
    return one_of([
      () => { const e = expr(type), n = fresh(); locals.push([n, type]); return `let mut ${n}: ${NAMES[type]} = ${e};`; },
      () => { const e = expr(type), n = fresh(); locals.push([n, type]); return `let mut ${n}: ${NAMES[type]} = ${e};`; },
      () => to ? `let ${t} = ${expr(type)}; ${to} = ${t};` : "",
      () => to ? `let ${t} = ${expr(type)}; ${to} = ${t};` : "",
      () => { const o = to && place(type, of); return o && !(to + o[0]).includes("x %") ? `mem::swap(&mut ${to}, &mut ${o[0]});` : ""; },
      () => { const n = fresh(); if (!to) return ""; const e = expr(type); locals.push([n, type]); return `let ${t} = ${e}; let mut ${n} = mem::replace(&mut ${to}, ${t});`; },
      () => { const p = place("P")[0]; return `let ${t} = (${expr("P")}, ${expr("u")}); { let r = &mut ${p}; ${one_of([`r.a = ${t}.1;`, `*r = ${t}.0; r.b = ${t}.1;`, `let old = *r; change(r); r.b = old.a;`, `*r = swapped(*r);`])} }`; },
      () => { const q = place("Q")[0]; return `let ${t} = ${expr("P")}; ${one_of([`*part(&mut ${q}) = ${t};`, `part(&mut ${q}).a = ${t}.b;`, `change(part(&mut ${q}));`])}`; },
      ...Array(4).fill(() => {
        const reads = () => one_of([["h.q.p.a", "u"], ["h.n.get()", "u"], ["h.v.len() as u32", "u"], ["h.c.get().a", "u"], ["h.q.l[1]", "u"], ["h.w.0", "P"], ["h.q", "Q"], ["h.c.get()", "P"], ["h.o", "O"], ["h.q.p", "P"]]);
        const all = Array.from({ length: 1 + random(3) }, reads).map((x) => [fresh(), ...x]);
        const call = one_of(["grows(&mut h, 1)", "grows(&mut h, x)", "bumps(&h.n, &h.c)"]);
        const uses = all.map(([n]) => n), numbers = all.filter((a) => a[2] === "u").map(([n]) => n), some = numbers.length ? one_of(numbers) : "3";
        const before = all.map(([n, x]) => `let ${n} = ${x};`).join(" ");
        return `${before} ${one_of([
          `println!("  {:?}", (${call}, ${uses}));`, `println!("  {:?}", (${uses}, ${call}));`, `println!("  {}", ${call} > 500 && ${some} < 500);`, `let ${t} = mix(${call}, ${some}); h.n.set(${t});`,
          `let ${t} = mix(${call}, ${some}); x = ${t}; println!("  {:?}", (${uses},));`, `let ${t} = if ${call} % 2 == 0 { ${some} } else { 1 }; x = mix(${t}, x);`, `x = ${call} + ${some} % 100; println!("  {:?}", (${uses},));`, `let ${t} = [${call}, ${some}, ${call}]; println!("  {${t}:?} {:?}", (${uses},));`,
        ])}`;
      }),
      () => `let mut ${t} = x; let ${t}b = ${t}; let ${t}c = { let mut f = || { ${t} += 1; ${t} }; f() + f() }; x = mix(${t}c, ${t}b); println!("  {}", ${t} + ${t}b);`,
      () => `println!("  [0 + {}] as_i64(1) {} === null ? 1 : 2) === 2 && \\\" (] {{}} at(", ${expr("u")}, ${expr("u")});`,
      () => { const n = fresh("d"); drops.push(n); return `let mut ${n} = d(${expr("u")});`; },
      () => { const n = fresh("d"), e = expr("u"); drops.push(n); return `let mut ${n} = D(${e}, Some(Box::new(d(${random(99)}))));`; },
      () => (drops.length ? `${one_of(drops)} = d(${expr("u")});` : ""),
      () => (drops.length ? `${one_of(drops)}.1 = Some(Box::new(d(${expr("u")})));` : ""),
      () => { if (!drops.length) return ""; const n = one_of(drops); return `if let Some(o) = ${n}.1.take() { println!("  took {}", o.0); }`; },
      () => { if (!drops.length) return ""; const [n] = drops.splice(random(drops.length), 1); return one_of([`if (${expr("u")}) % 2 == 0 { drop(${n}); }`, `let mut ${t} = through(${n}, (${expr("u")}) % 2 == 0); if x % 3 == 0 { ${t} = None; } println!("  has {}", ${t}.is_some());`, `let ${t} = move || { println!("  in {}", ${n}.0); }; if x % 2 == 0 { ${t}(); }`, `let ${t} = vec![d(1), ${n}, d(2)]; for (i, one) in ${t}.into_iter().enumerate() { if i == 1 { println!("  leaves"); break; } }`, `let ${t}: Rc<D> = Rc::new(${n}); let ${t}o = ${t}.clone(); drop(${t}); println!("  still {}", ${t}o.0);`, `loop { let ${t} = ${n}; if ${t}.0 % 2 == 0 { break; } println!("  odd"); break; }`]); },
      () => `match through(d(${expr("u")}), x % 2 == 0) { Some(d) if d.0 % 2 == 0 => println!("  even {}", d.0), Some(d) => println!("  odd {}", d.0), None => println!("  none") }`,
      () => `h.c.set(${expr("P")});`, () => `h.n.set(${expr("u")});`,
      () => { const p = place("P")[0]; return `let ${t} = ${expr("P")}; { let c = Cell::from_mut(&mut ${p}); let d = c; let was = c.get(); c.set(${t}); d.set(P { a: was.b, ..c.get() }); }`; },
      () => { const e = expr("P"); return `let ${t} = ${e}; h.v.push(${t});`; },
      () => `if let Some(p) = h.v.first_mut() { p.a = mix(p.a, ${random(9)}); }`,
      ...Array(2).fill(() => { const p = place("T")?.[0], n = fresh(); if (!p) return ""; locals.push([n, "T"]); return `let mut ${n} = ${p}.clone(); next(&mut ${one_of([p, n])}, ${random(9)});`; }),
      () => { const l = place("L")?.[0]; const e = expr("u"); return l ? `let ${t} = ${e}; ${one_of([`{ let [a, rest @ ..] = &mut ${l}; rest[1] = ${t}; std::mem::swap(a, &mut rest[0]); }`, `{ let [rest @ .., _] = &mut ${l}; *rest = [${t}, 4]; let was = *rest; rest[0] = was[1]; }`, `{ let [_, mut rest @ ..] = ${l}; rest[0] = ${t}; h.n.set(mix(rest[0], rest[1])); }`])}` : ""; },
      () => { const r = place("R")?.[0]; const e = expr("P"); return r ? `let ${t} = ${e}; { let [a, rest @ ..] = &mut ${r}; rest[0].b = a.b; *a = ${t}; }` : ""; },
      () => `if h.v.len() > 3 { h.v.remove(0); h.v.swap(0, 1); }`,
      () => { const e = place("E")[0]; return `if let E::Two { q, n } = &mut ${e} { q.p.a = *n; q.l[1] = 5; *n = mix(*n, 3); } else if let E::One(p) = &mut ${e} { p.b = 9; }`; },
      () => { const o = place("O")?.[0]; return o ? `if let Some(p) = ${o}.as_mut() { p.a = mix(p.a, 2); }` : ""; },
      () => (depth < 2 ? `if (${expr("u")}) % 2 == 0 {\n${block()}\n} else {\n${block()}\n}` : ""),
      () => { if (depth > 1) return ""; const i = fresh("i"); return `for ${i} in 0..${1 + random(3)}u32 {\n${inside(() => { const n = fresh(); locals.push([n, "u"]); return `let mut ${n} = ${i};\n${lines(1 + random(3))}\n${random(3) ? "" : `if ${n} == 1 { ${one_of(["break", "continue"])}; }\n${lines(1)}`}`; })}\n}`; },
      () => { const p = place(type), n = fresh(); if (!p || type === "u" || type === "T") return ""; const [m] = p; return `let ${t} = { let kept = ${m}; move || kept }; let ${n}k = ${expr(type)}; ${m} = ${n}k; let mut ${n} = ${t}(); ${(locals.push([n, type]), "")}`; },
      () => { const p = place("P")[0]; return `{ let mut f = |n: u32| { ${p}.a = mix(${p}.a, n); ${p} }; f(1); let y = f(2); h.n.set(y.a); }`.replace("h.n.set(y.a);", p.startsWith("h.") ? "assert!(y == y);" : "h.n.set(y.a);"); },
      () => { const e = expr("P"); return `let ${t} = Rc::new(RefCell::new(${e})); { let o = ${t}.clone(); let was = *o.borrow(); o.borrow_mut().a = was.b; *${t}.borrow_mut() = swapped(*o.borrow()); } h.c.set(*${t}.borrow());`.replace(`*${t}.borrow_mut() = swapped(*o.borrow());`, `let now = *o.borrow(); *${t}.borrow_mut() = swapped(now);`); },
    ])();
  };
  const all = lines(8 + random(8));
  const show = locals.map(([n]) => `    println!("${n} {${n}:?}");`).join("\n");
  return `${all}\n${show}`;
}
// Values of which nobody ever looks at more than the parts, so that they may come apart. What shows them only gets numbers, and no `&`.
function parts_only(k) {
  const vars = [["s.0", "s.1", "s.2"], ["p.a", "p.b"], ["x", "y"], ["z.0.unwrap_or(4)", "z.1"], ["c.get()"], ["l.len() as u32", "l[0]"], ["*r.0", "*r.1"]].filter((_, i) => i < 1 || random(2));
  const has = (v) => vars.some((l) => l[0].startsWith(v));
  const u = (d = 0) => random(3) < 2 || d > 1 ? one_of(one_of(vars)) : one_of([
    () => `mix(${u(d + 1)}, ${u(d + 1)})`, () => `(if ${u(d + 1)} > ${u(d + 1)} { ${u(d + 1)} } else { ${u(d + 1)} })`, () => `slow(${u(d + 1)})`, () => `${random(9)}`,
    () => has("c") ? `bump(&c, ${random(3)})` : "2", () => has("l") ? `longer(&mut l)` : "3",
  ])();
  const st = () => one_of([
    () => `s = (${u()}, ${u()}, ${u()});`, () => `s = (s.2, s.0, s.1);`, () => `s.1 = ${u()};`, () => `if ${u()} % 3 == 0 { s = (s.1, ${u()}, s.0); }`,
    () => { const n = random(9); return `let f = |n: u32| mix(s.0, n) + s.${random(3)}; s = (f(${n}), f(${n + 1}), ${u()});`; },
    () => `let (a, b) = (&s.1, &s.2); s = (*b, *a, mix(*a, *b));`,
    ...(has("p") ? [() => `p = P { a: ${u()}, b: ${u()} };`, () => `p = P { b: ${u()}, a: ${u()} };`, () => `let old = p.a; p = P { a: p.b, b: old };`] : []),
    ...(has("x") ? [() => `(x, y) = (${u()}, ${u()});`] : []), ...(has("z") ? [() => `z = (Some(${u()}), ${u()});`] : []),
    ...(has("c") ? [() => `c.set(${u()});`] : []), ...(has("*r") ? [() => `r = (r.1, r.0);`, () => `r = (r.1, if ${u()} % 2 == 0 { r.0 } else { r.1 });`] : []),
  ])();
  const [before, loop, after] = one_of([["", "for _ in 0..4", ""], ["let mut t = 0;", "while s.0 < 90 && { t += 1; t < 6 }", ""], ["let mut t = 0;", "loop", "t += 1; if t > 5 { break; }"]]);
  return `#[allow(unused)] fn g${k}(n: u32) {
let (mut x, mut y, one, two) = (n, n + 1, n * 3, 5); let mut p = P { a: n, b: 2 }; let mut s = (1u32, n, 7u32); let c = Cell::new(n); let mut z = (Some(1u32), n); let mut l = vec![n]; let mut r = (&one, &two);
${before} ${loop} { ${Array.from({ length: 1 + random(3) }, st).join("\n")} ${after} }
out([${k}, s.0, s.1, s.2, p.a, p.b, x, y, z.0.unwrap_or(0), z.1, c.get(), l.len() as u32, *r.0, *r.1]);
}`;
}
// A name of a function or a part never changes what it does, also if it means something to JavaScript or to our own scripts.
const NAMES_OF_OTHERS = "copy add_usize sub_isize add_u1 add_u32 low at first offset index see field put as_i64 fail near text fetch process console TextEncoder document JSON Math Map Set P2 arguments eval function var with new null undefined length constructor then toString".split(" ");
function with_names_of_others(program) {
  const left = [...NAMES_OF_OTHERS];
  const to = Object.fromEntries("mix swapped turned of_e change part grows bumps pages through slow bump longer".split(" ").map((n) => [n, left.splice(random(left.length), 1)[0]]));
  const parts = ["o", "k", "w", "is", "then", "type_", "self_", "v", "__proto__", "length", "constructor", "a"];
  const [a, b] = random(3) ? [0, 0].map(() => parts.splice(random(parts.length), 1)[0]) : ["o", "k"];
  const renamed = program.replace(/(?<=[\w)\]}]\.|[{,] )[ab](?=: |\b(?!:))/g, (n, i) => (/[{,] $/.test(program.slice(i - 2, i)) && !program.startsWith(": ", i + 1) ? n : n === "a" ? a : b));
  return renamed.replace(/(?<!\w|[\w)]\.)([a-z_]+)(?=\()/g, (n) => (Object.hasOwn(to, n) ? to[n] : n));
}
const run = (cmd, args, env) => { const r = spawnSync(cmd, args, { env: { ...process.env, ...env }, encoding: "utf8", timeout: 60000, maxBuffer: 1 << 27 }); return { said: r.stdout, code: r.status, why: r.stderr }; };
fs.mkdirSync(folder, { recursive: true });
let bad = 0;
for (let i = Number(from); i < Number(from) + Number(many); i++) {
  seed = i * 7919;
  const fns = Array.from({ length: 40 }, (_, k) => `#[allow(unused)] fn f${k}(mut x: u32) {\nlet mut h = new_h(x);\n${body()}\n}`);
  const file = path.join(folder, `${i}.frde`), out = path.join(folder, `${i}`);
  const more = Array.from({ length: 40 }, (_, k) => parts_only(k));
  fs.writeFileSync(file, with_names_of_others(`${START}${fns.join("\n")}\n${more.join("\n")}\nfn main() {\n${fns.map((_, k) => `println!("f${k}"); f${k}(${k}); f${k}(${k * 7 + 3});\nprintln!("g${k}"); g${k}(${k % 9});`).join("\n")}\n}\n`));
  const linux = run(frde, [`a=${file}:told`, "-o", out]), js = run(frde, [`a=${file}:told`, "--js", "-o", `${out}.js`]);
  if (linux.code || js.code) { console.log(`${file} doesn't compile:\n${(linux.why || js.why).split("\n").slice(0, 8).join("\n")}`); bad++; continue; }
  fs.renameSync(`${out}.js`, `${out}.mjs`);
  const a = run(out, []), b = run("node", [`${out}.mjs`]);
  if (a.said === b.said && a.code === b.code) continue;
  bad++;
  const [l, m] = [a.said.split("\n"), b.said.split("\n")];
  const n = l.findIndex((x, i) => x !== m[i]);
  console.log(`${file} differs in ${l.slice(0, n + 1).findLast((x) => /^[fg]\d+$/.test(x))}:\n  Linux ${l[n]}\n  js    ${m[n]} ${b.why.slice(0, 200)}`);
}
// What a change leaves alone is shared, and nobody may ever see that. What was there before can't be written to at all here, so whoever still does is found at once, and not only when someone looks.
function check_frozen(file) {
  const made = run(frde, ["build", "--js", `${file}.frde`, "-o", `${file}.js`], { FRDE_READABLE: "1" });
  if (made.code) { console.log(`${file}.frde: ${made.why.slice(0, 2000)}`); bad++; return; }
  const begins = "function owning(change, ...given) {", js = fs.readFileSync(`${file}.js`, "utf8");
  if (!js.includes(begins)) throw new Error(`no change in ${file} shares what it leaves alone`);
  if (/^\s*\/\//m.test(js)) throw new Error("a comment of ours was brought along, and all that has the name of a word in it");
  const freeze = "function freeze(v) { if (v && typeof v === 'object' && !ArrayBuffer.isView(v) && !Object.isFrozen(v)) Object.values(Object.freeze(v)).forEach(freeze); }\n";
  fs.writeFileSync(`${file}.mjs`, freeze + js.replace(begins, `${begins}\n  freeze(given[0]);`));
  const said = run("node", [`${file}.mjs`]);
  if (said.code) { console.log(`${file}.frde: ${said.why.slice(0, 2000)}`); bad++; }
}
const changes = path.join(folder, `changes-${from}`);
fs.writeFileSync(`${changes}.frde`, fs.readFileSync(new URL("changes.frde", import.meta.url), "utf8").replace("const SEED: u32 = 1;", `const SEED: u32 = ${Number(from) + 1};`));
check_frozen(changes);
// The same programs as changes of a value, where nothing is in a cell. What they do to a copy they have to do to what's in a signal too.
const given_first = (t) => {
  const at = t.search(/h\.[cn]\.(set|replace)\(/);
  if (at < 0) return t;
  const from = t.indexOf("(", at) + 1;
  let to = from;
  for (let deep = 1; (deep += (t[to] === "(") - (t[to] === ")")); to++);
  return `${t.slice(0, at)}{ let first = ${given_first(t.slice(from, to))}; ${t.slice(at, from)}first) }${given_first(t.slice(to + 1))}`;
};
const plain_cells = (t) => given_first(t).replaceAll("&mut h,", "&mut *h,").replaceAll("bumps(&h.n, &h.c)", "bumps(&mut h.n, &mut h.c)");
const START_OF_CHANGES = START.replace("struct H { c: Cell<P>, n: Cell<u32>,", "struct H { c: Plain<P>, n: Plain<u32>, t: T, more: Option<Box<H>>,").replace("fn bumps(c: &Cell<u32>, d: &Cell<P>)", "fn bumps(c: &mut Plain<u32>, d: &mut Plain<P>)")
  .replace("H { c: Cell::new(p), n: Cell::new(n),", "H { c: Plain(p), n: Plain(n), t: T::Many(vec![T::Text(\"a\".into()), T::Num(n)]), more: if n > 1 { Some(Box::new(new_h(n - 1))) } else { None },") + `
use web::{land, signal, Live};
#[derive(Clone, Debug, PartialEq)] struct Plain<T>(T);
impl<T: Copy> Plain<T> { fn get(&self) -> T { self.0 } fn set(&mut self, v: T) { self.0 = v; } fn replace(&mut self, v: T) -> T { mem::replace(&mut self.0, v) } }
struct By { by: fn(&mut Vec<H>) }
struct Old { is: &'static Vec<H>, was: Vec<H> }
fn old(v: Live<Vec<H>>) -> Old { v.with(|v| Old { is: unsafe { &*(v as *const Vec<H>) }, was: v.clone() }) }
`;
// Each way to hand over a change, or what does it in there. Most are closures, as only those share anything.
const closure = (f) => f, in_a_field = (f) => `|r: &mut Vec<H>| { let all = [By { by: ${f} }]; for u in &all { std::iter::once(&mut *r).for_each(u.by); } }`;
const given_as = [closure, closure, (f) => `{ let f: fn(&mut Vec<H>) = ${f}; f }`, closure, (f) => `{ let f: Box<dyn Fn(&mut Vec<H>)> = Box::new(${f}); f }`, closure, in_a_field, closure, (f) => `By { by: ${f} }.by`];
PARTS.H2 = { ...PARTS.H, t: "T" };
for (let i = Number(from); i < Number(from) + Math.ceil(Number(many) / 2) + 1; i++) {
  seed = i * 104729;
  const fns = Array.from({ length: 40 }, (_, k) => `#[allow(unused)] fn c${k}(h: &mut H, k: &mut H, mut x: u32) {\n${plain_cells(body([["x", "u"], ["h", "H2"], ["k", "H2"]]))}\n}`);
  const file = path.join(folder, `as-changes-${i}`);
  fs.writeFileSync(`${file}.frde`, `${START_OF_CHANGES}${fns.join("\n")}
fn main() {
    let (rows, set) = signal((0..5).map(new_h).collect::<Vec<H>>());
    let mut all: Vec<Old> = vec![];
    macro_rules! both { ($n:literal, $f:expr) => {{
        all.push(old(rows));
        let mut wanted = rows.get();
        $f(&mut wanted);
        set.update($f);
        land();
        assert!(rows.get() == wanted, "c{}: {:?} and not {wanted:?}", $n, rows.get());
        for (i, o) in all.iter().enumerate() { assert!(*o.is == o.was, "c{} changed what was there before c{i}", $n); }
    }} }
${fns.map((_, k) => `    both!(${k}, ${given_as[k % given_as.length](`|r: &mut Vec<H>| { let (a, b) = r.split_at_mut(${1 + (k % 3)}); c${k}(&mut a[0], &mut b[${k % 2}], ${k * 3}); }`)});`).join("\n")}
}
`);
  check_frozen(file);
}
const [start, ...ways] = fs.readFileSync(new URL("where.frde", import.meta.url), "utf8").split("//---\n");
const ask = "r as *const Row as usize", asks = [ask, "r as *const Row as *const std::ffi::c_void as usize", "(r as *const Row).cast::<Other>() as usize", "&r.id as *const u32 as usize", "r as *const Row as *const () as usize", 'usize::from_str_radix(&format!("{r:p}")[2..], 16).unwrap()'];
if (!start.includes(ask)) throw new Error("nobody asks where anything is");
// Each way to get there with one way to ask, another one each time, and the first way with all of them.
[...ways.map((way, i) => [way, asks[(i + Number(from)) % asks.length]]), ...asks.map((how) => [ways[0], how])].forEach(([way, how], i) => {
  const where = path.join(folder, `where-${from}-${i}`);
  fs.writeFileSync(`${where}.frde`, start.replace(ask, how) + way);
  const made = run(frde, ["build", "--js", `${where}.frde`, "-o", `${where}.js`]);
  if (!made.code) fs.renameSync(`${where}.js`, `${where}.mjs`);
  const said = made.code ? made : run("node", [`${where}.mjs`]);
  if (said.code) { console.log(`${where}.frde: ${(said.why || said.said).slice(0, 1000)}`); bad++; }
});
process.exit(bad ? 1 : 0);
