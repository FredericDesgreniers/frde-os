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
const own = {
  flow: [() => tag("b", "phrase"), () => tag("div", "flow"), () => tag("ul", "items"), () => tag("table", "bodies"), () => tag("select", "options"), () => tag("svg", "drawn"), () => text(pick(["x", ") ", "(", "] ", "["])), () => ({ code: "{n}", says: String })],
  phrase: [() => tag("i", "phrase"), () => text(pick(["y", "[", ")"])), () => ({ code: "{n}", says: String })],
  items: [() => tag("li", "flow")],
  options: [() => tag("option", "words")],
  words: [() => text("o"), () => ({ code: "{n}", says: String })],
  bodies: [() => tag("tbody", "rows")],
  rows: [() => tag("tr", "cells")],
  cells: [() => tag("td", "flow"), () => tag("th", "phrase")],
  drawn: [() => tag("g", "drawn"), () => ({ code: `<circle r="1" />`, says: () => `<circle r="1"></circle>` }), () => tag("text", "words"), () => tag("foreignObject", "flow")],
};
let deep = 0;
function several(where, n) {
  const all = Array.from({ length: n }, () => one(where));
  return { code: all.map((a) => a.code).join(" "), says: (n) => all.map((a) => a.says(n)).join("") };
}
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
    switch (below(12)) {
      case 0: { const a = way(where), b = way(where); return { code: `{if n.get() % ${k} == 0 { ${a.code} } else { ${b.code} }}`, says: (n) => (n % k === 0 ? a : b).says(n) }; }
      case 1: { const a = way(where); return { code: `{if n.get() % ${k} == 1 { ${a.code} }}`, says: (n) => (n % k === 1 ? a.says(n) : "") }; }
      case 2: { const a = way(where); return { code: `{for _i in 0..n.get() % ${k + 1} { ${a.code} }}`, says: (n) => a.says(n).repeat(n % (k + 1)) }; }
      case 3: { const a = way(where), b = way(where); return { code: `{match n.get() % 3 { 0 => <Pass>${pass(a)}</Pass>, 1 => { ${b.code} } _ => () }}`, says: (n) => [a.says(n), b.says(n), ""][n % 3] }; }
      case 4: { const a = several(where, 1 + below(3)); return { code: `<Twice>${a.code}</Twice>`, says: (n) => a.says(n).repeat(2) }; }
      case 5: { const a = several(where, 1 + below(3)); return { code: `<Later ms={${1 + below(12)}}>${a.code}</Later>`, says: a.says }; }
      case 6: { const a = several(where, 1 + below(2)); return { code: `<Opens n={n}>${a.code}</Opens>`, says: (n) => (n % 2 ? a.says(n) : "") }; }
      default: return pick(own[where])();
    }
  } finally {
    deep--;
  }
}
const pass = (a) => (a.code[0] === "<" || a.code[0] === "\"" ? a.code : `{${a.code}}`);

fs.rmSync(folder, { recursive: true, force: true });
fs.mkdirSync(folder, { recursive: true });
const parts = Array.from({ length: Number(many) }, () => several("flow", 2));
fs.writeFileSync(path.join(folder, "pages.frde"), `use web::*;
fn Pass(children: Children) -> Html { <Loading instead={()}>{children}</Loading> }
fn Twice(children: Children) -> Html { <Pass>{children} {children}</Pass> }
fn Later(ms: u32, children: Children) -> Html { let v = ask(|| (), async |_| { after(ms).await; Ok::<_, String>(1) }); <Loading instead={()}>{if v.get() == 1 { children }}</Loading> }
fn Opens(n: Live<u32>, children: Children) -> Html { <Pass>{(n.get() % 2 == 1).then_some(children)}</Pass> }
${parts.map((p, i) => `fn Part${i}(n: Live<u32>) -> Html { <section>${p.code}</section> }`).join("\n")}
fn main() { let (n, set_n) = signal(0); start(|| <main><button on:click={|| set_n.update(|n| *n += 1)}>"more"</button>${parts.map((_, i) => `<Part${i} n={n} />`).join("")}</main>) }
`);
const wanted = Array.from({ length: 7 }, (_, n) => parts.map((p) => `<section>${p.says(n)}</section>`));
fs.writeFileSync(path.join(folder, "pages.mjs"), `const wanted = ${JSON.stringify(wanted)};
const drawn = ["g", "circle", "text", "foreignObject", "svg"];
export default async function () {
  for (let n = 0; n < wanted.length; n++) {
    const look = () => [...document.querySelectorAll("main > section")].map((s) => s.outerHTML.replace(/<!--[^>]*-->| h="[^"]*"/g, ""));
    const end = performance.now() + 3000;
    while (look().join() !== wanted[n].join() && performance.now() < end) await new Promise((f) => setTimeout(f, 2));
    look().forEach((s, i) => { if (s !== wanted[n][i]) throw new Error(\`part \${i} with \${n}:\\n\${s}\\nand not\\n\${wanted[n][i]}\`); });
    for (const e of document.querySelectorAll("section *")) if (drawn.includes(e.localName) !== e.namespaceURI.endsWith("svg")) throw new Error(\`<\${e.localName}> can't be seen with \${n}\`);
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
