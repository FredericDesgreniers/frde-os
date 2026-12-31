// Random programs, as they are on Linux against what they are in JavaScript: node programs.mjs <frde> <folder> [how many] [first seed]
// Each has functions that copy, change, lend and drop parts of parts, and read before they call what changes it.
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
fn mix(a: u32, b: u32) -> u32 { a.wrapping_mul(31).wrapping_add(b) % 1000 }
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
fn pages(all: u32) -> u32 { all / 50 + 1 }
struct D(u32, Option<Box<D>>);
impl Drop for D { fn drop(&mut self) { println!("  drop {}", self.0); } }
fn d(n: u32) -> D { D(n, None) }
fn through(d: D, stops: bool) -> Option<D> { if stops { return None; } Some(d) }
fn new_h(n: u32) -> H { let p = P { a: n, b: n + 1 }; H { c: Cell::new(p), n: Cell::new(n), w: W(p), q: Q { p, l: [n, 1, 2], t: (n, p) }, o: Some(p), e: E::One(p), v: vec![p], r: [p; 2] } }
`;
const PARTS = {
  P: { a: "u", b: "u" }, W: { 0: "P" }, Q: { p: "P", l: "L", "t.0": "u", "t.1": "P" }, L: { "[0]": "u", "[2]": "u" },
  H: { w: "W", q: "Q", o: "O", e: "E", v: "V", r: "R" }, R: { "[0]": "P", "[1]": "P" }, u: {}, E: {}, O: {}, V: {},
};
const NAMES = { u: "u32", P: "P", W: "W", Q: "Q", L: "[u32; 3]", E: "E", O: "Option<P>", R: "[P; 2]", H: "H", V: "Vec<P>" };

function body() {
  let count = 0, depth = 0;
  let locals = [["x", "u"], ["h", "H"]];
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
    if (at && (d > 2 || random(3) === 0) && type !== "H" && type !== "V") return at[0];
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
    throw new Error(type);
  };
  const block = () => inside(() => lines(1 + random(3)));
  const lines = (n) => Array.from({ length: n }, line).join("\n");
  const any = ["u", "P", "W", "Q", "L", "E", "O", "R"];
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
      () => `if h.v.len() > 3 { h.v.remove(0); h.v.swap(0, 1); }`,
      () => { const e = place("E")[0]; return `if let E::Two { q, n } = &mut ${e} { q.p.a = *n; q.l[1] = 5; *n = mix(*n, 3); } else if let E::One(p) = &mut ${e} { p.b = 9; }`; },
      () => { const o = place("O")?.[0]; return o ? `if let Some(p) = ${o}.as_mut() { p.a = mix(p.a, 2); }` : ""; },
      () => (depth < 2 ? `if (${expr("u")}) % 2 == 0 {\n${block()}\n} else {\n${block()}\n}` : ""),
      () => { if (depth > 1) return ""; const i = fresh("i"); return `for ${i} in 0..${1 + random(3)}u32 {\n${inside(() => { const n = fresh(); locals.push([n, "u"]); return `let mut ${n} = ${i};\n${lines(1 + random(3))}\n${random(3) ? "" : `if ${n} == 1 { ${one_of(["break", "continue"])}; }\n${lines(1)}`}`; })}\n}`; },
      () => { const p = place(type), n = fresh(); if (!p || type === "u") return ""; const [m] = p; return `let ${t} = { let kept = ${m}; move || kept }; let ${n}k = ${expr(type)}; ${m} = ${n}k; let mut ${n} = ${t}(); ${(locals.push([n, type]), "")}`; },
      () => { const p = place("P")[0]; return `{ let mut f = |n: u32| { ${p}.a = mix(${p}.a, n); ${p} }; f(1); let y = f(2); h.n.set(y.a); }`.replace("h.n.set(y.a);", p.startsWith("h.") ? "assert!(y == y);" : "h.n.set(y.a);"); },
      () => { const e = expr("P"); return `let ${t} = Rc::new(RefCell::new(${e})); { let o = ${t}.clone(); let was = *o.borrow(); o.borrow_mut().a = was.b; *${t}.borrow_mut() = swapped(*o.borrow()); } h.c.set(*${t}.borrow());`.replace(`*${t}.borrow_mut() = swapped(*o.borrow());`, `let now = *o.borrow(); *${t}.borrow_mut() = swapped(now);`); },
    ])();
  };
  const all = lines(8 + random(8));
  const show = locals.map(([n]) => `    println!("${n} {${n}:?}");`).join("\n");
  return `${all}\n${show}`;
}
const run = (cmd, args) => { const r = spawnSync(cmd, args, { encoding: "utf8", timeout: 60000, maxBuffer: 1 << 27 }); return { said: r.stdout, code: r.status, why: r.stderr }; };
fs.mkdirSync(folder, { recursive: true });
let bad = 0;
for (let i = Number(from); i < Number(from) + Number(many); i++) {
  seed = i * 7919;
  const fns = Array.from({ length: 40 }, (_, k) => `#[allow(unused)] fn f${k}(mut x: u32) {\nlet mut h = new_h(x);\n${body()}\n}`);
  const file = path.join(folder, `${i}.rs`), out = path.join(folder, `${i}`);
  fs.writeFileSync(file, `${START}${fns.join("\n")}\nfn main() {\n${fns.map((_, k) => `println!("f${k}"); f${k}(${k}); f${k}(${k * 7 + 3});`).join("\n")}\n}\n`);
  const linux = run(frde, [`a=${file}:told`, "-o", out]), js = run(frde, [`a=${file}:told`, "--js", "-o", `${out}.js`]);
  if (linux.code || js.code) { console.log(`${file} doesn't compile:\n${(linux.why || js.why).split("\n").slice(0, 8).join("\n")}`); bad++; continue; }
  fs.renameSync(`${out}.js`, `${out}.mjs`);
  const a = run(out, []), b = run("node", [`${out}.mjs`]);
  if (a.said === b.said && a.code === b.code) continue;
  bad++;
  const [l, m] = [a.said.split("\n"), b.said.split("\n")];
  const n = l.findIndex((x, i) => x !== m[i]);
  console.log(`${file} differs in ${l.slice(0, n + 1).findLast((x) => /^f\d+$/.test(x))}:\n  Linux ${l[n]}\n  js    ${m[n]} ${b.why.slice(0, 200)}`);
}
process.exit(bad ? 1 : 0);
