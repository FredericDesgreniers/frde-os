// Random pages with tags that a browser only takes in one place: node pages.mjs <frde> <folder> <how many> <seed>. Each is opened alone and from a server, and
// after each change it has to say what the same page says that is worked out here from scratch.
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const [frde, folder, many, seed] = process.argv.slice(2);
let state = Number(seed) * 2654435761 >>> 0 || 1;
const below = (n) => { state ^= state << 13; state >>>= 0; state ^= state >>> 17; state ^= state << 5; state >>>= 0; return state % n; };
const pick = (l) => l[below(l.length)];
const tag = (name, inside, given = "") => {
  const all = several(inside, 1 + below(2));
  return { code: `<${name}${given}>${all.code}</${name}>`, says: (n) => `<${name}${given}>${all.says(n)}</${name}>` };
};
const text = (s) => ({ code: `"${s}"`, says: () => s });
const picture = () => ({ code: `<img alt="a" width="3" />`, says: () => `<img alt="a" width="3">` });
const chooses = () => ({ code: `<select title="s" value={n.get() % 7}>{for r in rows { <option>{r}</option> }}</select>`, says: (n) => `<select title="s">${order(n).map((r) => `<option>${r}</option>`).join("")}</select>` });
const own = {
  flow: [() => tag("b", "phrase"), () => tag("div", "flow"), () => tag("ul", "items"), () => tag("table", "bodies"), () => tag("select", "options"), chooses, () => tag("svg", "drawn"), () => tag("b", "phrase"), picture, () => text(pick(["x", ") ", "(", "] ", "["])), () => ({ code: "{n}", says: String })],
  phrase: [() => tag("i", "phrase"), picture, () => text(pick(["y", "[", ")"])), () => ({ code: "{n}", says: String })],
  items: [() => tag("li", "flow")],
  options: [() => tag("option", "words")],
  words: [() => text("o"), () => ({ code: "{n}", says: String })],
  bodies: [() => tag("tbody", "rows")],
  rows: [() => tag("tr", "cells")],
  cells: [() => tag("td", "flow"), () => tag("th", "phrase")],
  drawn: [() => tag("g", "drawn"), () => ({ code: `<circle r="1" />`, says: () => `<circle r="1"></circle>` }), () => tag("text", "words", ` x="1" y="2"`), () => tag("foreignObject", "flow")],
};
let deep = 0;
function several(where, n) {
  const all = Array.from({ length: n }, () => one(where));
  return { code: all.map((a) => a.code).join(" "), says: (n) => all.map((a) => a.says(n)).join("") };
}
// The same in the page: `order`.
const order = (n) => Array.from({ length: 2 + n % 3 }, (_, i) => (i * 2 + n) % 7);
// A way of an `if` is one thing, so several go into a component.
function way(where) {
  const a = below(3) ? pick(own[where])() : null;
  if (a) return a.code[0] === "{" ? { code: a.code.slice(1, -1), says: a.says } : a;
  const all = several(where, 1 + below(3));
  return { code: `<Pass>${all.code}</Pass>`, says: all.says };
}
function one(where) {
  if (deep > 5) return { ...pick(own[where].slice(-1))() };
  deep++;
  try {
    const k = 2 + below(2);
    switch (below(17)) {
      case 0: { const a = way(where), b = way(where); return { code: `{if n.get() % ${k} == 0 { ${a.code} } else { ${b.code} }}`, says: (n) => (n % k === 0 ? a : b).says(n) }; }
      case 1: { const a = way(where); return { code: `{if n.get() % ${k} == 1 { ${a.code} }}`, says: (n) => (n % k === 1 ? a.says(n) : "") }; }
      case 2: { const a = way(where); return { code: `{for _i in 0..n.get() % ${k + 1} { ${a.code} }}`, says: (n) => a.says(n).repeat(n % (k + 1)) }; }
      case 3: { const a = way(where), b = way(where); return { code: `{match n.get() % 3 { 0 => <Pass>${pass(a)}</Pass>, 1 => { ${b.code} } _ => () }}`, says: (n) => [a.says(n), b.says(n), ""][n % 3] }; }
      case 4: { const a = several(where, 1 + below(3)); return { code: `<Twice>${a.code}</Twice>`, says: (n) => a.says(n).repeat(2) }; }
      case 5: { const a = several(where, 1 + below(3)); return below(2) ? { code: `<Later ms={${1 + below(12)}}>${a.code}</Later>`, says: a.says } : { code: `<Bare ms={${1 + below(12)}}>${a.code}</Bare>`, says: a.says }; }
      case 6: { const a = several(where, 1 + below(2)); return { code: `<Opens n={n}>${a.code}</Opens>`, says: (n) => (n % 2 ? a.says(n) : "") }; }
      case 7: { const a = way(where); return { code: `{for r in rows { ${where === "phrase" || where === "flow" ? "<b>{r}</b>" : a.code} }}`, says: (n) => order(n).map((r) => (where === "phrase" || where === "flow" ? `<b>${r}</b>` : a.says(n))).join("") }; }
      case 8: { const a = several(where, 1 + below(2)), b = way(where); return { code: `<Loading instead={<Pass>${pass(b)}</Pass>}><Later ms={${1 + below(30)}}>${a.code}</Later></Loading>`, says: a.says }; }
      case 9: { const a = way(where), b = several(where, 1 + below(2)); return { code: `<Failed instead={|_| <Pass>${pass(a)}</Pass>}>${b.code} <Fails ms={${1 + below(12)}} /></Failed>`, says: a.says }; }
      case 10: { const a = several(where, 2); return { code: `<Together in_order={${below(2) === 1}}>${a.code} <Later ms={${1 + below(12)}}>${a.code}</Later></Together>`, says: (n) => a.says(n).repeat(2) }; }
      case 11: if (where === "phrase" || where === "flow") return pick([
        () => ({ code: `{for id in [n.get()] { <Known id={id} ms={${below(12)}} /> }}`, says: (n) => `<b>k${n}</b>` }),
        // What it's made for is only a name in what is around it, or what a function is given.
        () => ({ code: pick([(k) => `{if let Some(id) = Some(n.get()) { ${k} }}`, (k) => `{match n.get() { id => ${k} }}`])(`<Known id={id} ms={${below(12)}} />`), says: (n) => `<b>k${n}</b>` }),
        () => ({ code: `{known(n.get(), ${below(12)})}`, says: (n) => `<b>k${n}</b>` }),
        () => ({ code: `<Plain n={n} ms={${below(12)}} />`, says: (n) => `<b>k${n}</b>` }),
        () => ({ code: `<Bits n={n} ms={${below(12)}} />`, says: (n) => `<b>k${n % 8}</b>` }),
        () => ({ code: `<Listed n={n} ms={${below(12)}} />`, says: (n) => `<b>k${n}</b><b>k${n + 1}</b>` }),
        () => ({ code: `{if n.get() % ${k} == 0 { <Asks n={n} ms={${below(12)}} /> } else { "-" }}`, says: (n) => (n % k ? "-" : `<b>k${n}</b>`) }),
        () => ({ code: `{for r in rows { r }}`, says: (n) => order(n).join("") }),
        () => ({ code: `<Loading instead={n}><Later ms={${1 + below(30)}}><b>{n}</b></Later></Loading>`, says: (n) => `<b>${n}</b>` }),
      ])();
      default: return pick(own[where])();
    }
  } finally {
    deep--;
  }
}
const pass = (a) => (a.code[0] === "<" || a.code[0] === "\"" ? a.code : `{${a.code}}`);

fs.rmSync(folder, { recursive: true, force: true });
fs.mkdirSync(folder, { recursive: true });
const first = below(6);
// Some are changed while a server still sends the rest: by someone, or by themselves as soon as a browser has them.
const begins = Number(seed) % 3;
const parts = Array.from({ length: Number(many) }, () => several("flow", 2));
fs.writeFileSync(path.join(folder, "pages.frde"), `use std::collections::HashSet;
use web::*;
fn Pass(children: Children) -> Html { <Loading instead={()}>{children}</Loading> }
fn Twice(children: Children) -> Html { <Pass>{children} {children}</Pass> }
fn Later(ms: u32, children: Children) -> Html { let v = ask(|| (), async |_| { after(ms).await; Ok::<_, String>(1) }); <Loading instead={()}>{if v.get() == 1 { children }}</Loading> }
fn Bare(ms: u32, children: Children) -> Html { let v = ask(|| (), async |_| { after(ms).await; Ok::<_, String>(1) }); <Context value={0u8}>{if v.get() == 1 { children }}</Context> }
fn Opens(n: Live<u32>, children: Children) -> Html { <Pass>{(n.get() % 2 == 1).then_some(children)}</Pass> }
fn Fails(ms: u32) -> Html { let v = ask(|| (), async |_| { after(ms).await; Err::<u32, _>("no".to_string()) }); <Loading instead={()}>{if v.get() == 1 { () }}</Loading> }
async fn name_of(id: u32, ms: u32) -> Result<String, String> { after(if cfg!(server) { ms * 20 } else { ms }).await; Ok(format!("k{id}")) }
fn Known(id: u32, ms: u32) -> Html { let v = ask(|| (), |_| name_of(id, ms)); <Loading instead={()}><b>{v}</b></Loading> }
fn known(id: u32, ms: u32) -> Html { <Known id={id} ms={ms} /> }
fn of_three(a: bool, b: bool, c: bool, ms: u32) -> Html { <Known id={a as u32 + b as u32 * 2 + c as u32 * 4} ms={ms} /> }
fn Bits(n: Live<u32>, ms: u32) -> Html { let (a, b, c) = (memo(|| n.get() % 2 == 1), memo(|| n.get() / 2 % 2 == 1), memo(|| n.get() / 4 % 2 == 1)); <Pass>{of_three(a.get(), b.get(), c.get(), ms)}</Pass> }
async fn names_of(ids: HashSet<u32>, ms: u32) -> Result<Vec<String>, String> { let mut ids: Vec<u32> = ids.into_iter().collect(); ids.sort(); after(if cfg!(server) { ms * 20 } else { ms }).await; Ok(ids.iter().map(|id| format!("k{id}")).collect()) }
fn Listed(n: Live<u32>, ms: u32) -> Html { let v = ask(|| HashSet::from([n.get(), n.get() + 1]), |ids| names_of(ids, ms)); <Pass>{for k in v.get() { <b>{k}</b> }}</Pass> }
fn Asks(n: Live<u32>, ms: u32) -> Html { let v = ask(|| n.get(), |n| name_of(n, ms)); <Loading instead={()}><b>{v}</b></Loading> }
fn Plain(n: Live<u32>, ms: u32) -> Html { let v = ask(|| n.get(), |n| name_of(n, ms)); <b>{v}</b> }
${parts.map((p, i) => `fn Part${i}(n: Live<u32>, rows: Live<Vec<u32>>) -> Html { <section>${p.code}</section> }`).join("\n")}
fn main() { let (n, set_n) = signal(${first}); let rows = memo(|| { let n = n.get(); (0..2 + n % 3).map(|i| (i * 2 + n) % 7).collect::<Vec<_>>() });${begins === 2 ? " effect(|| (), |_| set_n.update(|n| *n += 2));" : ""} start(|| <main><button on:click={|| set_n.update(|n| *n += 1)}>"more"</button>${parts.map((_, i) => `<Part${i} n={n} rows={rows} />`).join("")}</main>) }
`);
const wanted = Array.from({ length: 7 }, (_, n) => parts.map((p) => `<section>${p.says(n + first)}</section>`));
fs.writeFileSync(path.join(folder, "pages.mjs"), `const wanted = ${JSON.stringify(wanted)};
const drawn = ["g", "circle", "text", "foreignObject", "svg"];
export default async function () {
  for (let i = 0; i < ${begins === 1 ? 2 : 0}; i++) document.querySelector("button").click();
  for (let n = ${begins ? 2 : 0}; n < wanted.length; n++) {
    const look = () => [...document.querySelectorAll("main > section")].map((s) => s.outerHTML.replace(/<!--[^>]*-->| h="[^"]*"|(?<=<option[^>]*) selected=""/g, ""));
    const end = performance.now() + 3000;
    while (look().join() !== wanted[n].join() && performance.now() < end) await new Promise((f) => setTimeout(f, 2));
    look().forEach((s, i) => { if (s !== wanted[n][i]) throw new Error(\`part \${i} with \${n + ${first}}:\\n\${s}\\nand not\\n\${wanted[n][i]}\`); });
    for (const e of document.querySelectorAll("section *")) if (drawn.includes(e.localName) !== e.namespaceURI.endsWith("svg")) throw new Error(\`<\${e.localName}> can't be seen with \${n}\`);
    for (const e of document.querySelectorAll("section select[title]")) if (e.value !== String((n + ${first}) % 7)) throw new Error(\`\${e.value} is chosen with \${n + ${first}}\`);
    document.querySelector("button").click();
  }
}
`);
const at = (s) => path.join(folder, s);
execFileSync(frde, ["build", "--all", "--js", at("pages.frde"), "-o", at("pages.js")], { stdio: "inherit" });
fs.mkdirSync(at("served"));
execFileSync(frde, ["build", "--all", "--server", at("pages.frde"), "-o", at("served/pages.js")], { stdio: "inherit" });
const open = (page) => new Promise((done) => spawn("node", ["tests/web/page.mjs", at(page), at("pages.mjs")], { stdio: "inherit" }).on("exit", (code) => done(code === 0 || console.error(`${page} isn't right with ${many} ${seed}`))));
const right = await Promise.all([open("pages.html"), open("served/pages.server.js")]);
process.exit(right.every(Boolean) ? 0 : 1);
