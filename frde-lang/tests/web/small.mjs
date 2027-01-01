// A script says the same after `small.frde` gave its names shorter ones, however they hide each other:
// node small.mjs <small> [how many] [seed]
import { execFileSync } from "node:child_process";
import vm from "node:vm";

const [small, many, seed] = process.argv.slice(2);
let state = Number(seed ?? 1) * 2654435761 >>> 0 || 1;
const below = (n) => { state ^= state << 13; state >>>= 0; state ^= state >>> 17; state ^= state << 5; state >>>= 0; return state % n; };
const pick = (l) => l[below(l.length)];
const NAMES = ["apple", "bread", "cheese", "dates", "eggs", "figs", "grapes", "herbs", "ice", "jam", "kiwis", "leeks", "mint", "nuts", "oats", "a", "e", "t"];
let next = 0;
const fresh = (not, n) => { const all = NAMES.filter((x) => !not.includes(x)); return Array.from({ length: Math.min(n, all.length) }, () => all.splice(below(all.length), 1)[0]); };
const value = () => String(++next);
const told = (seen) => `globalThis.tell(${seen.length && below(3) ? (below(2) ? `\`${seen.map((n) => `\${${n}}`).join(" ")}\`` : `[${seen.join(", ")}]`) : value()});`;
// Every value is there once, so whoever finds the one of somebody else says another one.
function declared(names) {
  if (names.length === 2 && below(2)) return pick([`const [${names}] = [${value()}, ${value()}];`, `let { one: ${names[0]}, two: ${names[1]} } = { one: ${value()}, two: ${value()} };`, `let ${names[0]} = ${value()}, ${names[1]} = ${value()};`]);
  return names.map((n) => `${pick(["const", "let"])} ${n} = ${value()};`).join(" ");
}
function block(deep, seen, not = []) {
  const own = fresh(not, below(3));
  const all = [...new Set([...seen, ...own])];
  let s = `${declared(own)}${below(2) ? told(all) : ""} ${declared(fresh([...all, ...not], below(3)))}`;
  for (let n = below(deep > 3 ? 1 : 4); n > 0; n--) s += ` ${inside(deep + 1, all)}`;
  return below(3) ? `${s} ${told(all)}` : s;
}
function inside(deep, seen) {
  const given = fresh([], 2), [a, b] = given, all = [...new Set([...seen, a, b])], one = [...new Set([...seen, a])];
  return pick([
    () => `if (${value()} > 0) { ${block(deep, seen)} } else { ${block(deep, seen)} }`,
    () => `for (let ${a} = 0; ${a} < 2; ${a}++) { ${block(deep, one)} }`,
    () => `for (const [${a}, ${b}] of [[${value()}, ${value()}]]) { ${block(deep, all)} }`,
    () => `for (const ${a} of [${value()}]) ${told(one)}`,
    () => `((${a}, ${b}) => { ${block(deep, all, given)} })(${value()}, ${value()});`,
    () => `globalThis.tell(((${a}, ${b} = ${a}) => [${all.join(", ")}])(${value()}));`,
    () => `globalThis.tell([${value()}].map(${a} => [${one.join(", ")}]));`,
    () => `(function (${a}, { two: ${b} }) { ${block(deep, all, given)} })(${value()}, { two: ${value()} });`,
    () => `(([${a}, ${b}]) => { ${block(deep, all, given)} })([${value()}, ${value()}]);`,
    () => `try { ${block(deep, seen)} throw ${value()}; } catch (${a}) { ${block(deep, one, [a])} }`,
    () => `{ ${block(deep, seen)} }`,
    () => `switch (1) { case 1: { ${block(deep, seen)} } }`,
  ])();
}
function script() {
  const top = fresh([], 8), [f, g, c, x, y, z, v, w] = top, [p] = fresh([], 1);
  const seen = (...more) => [...new Set([x, y, z, v, w, ...more])];
  return `const ${x} = ${value()}; let ${y} = ${value()}, ${z} = ${value()}; const [${v}, ${w}] = [${value()}, ${value()}];
function ${f}(${p}) { ${block(0, seen(p), [p])} }
class ${c} { constructor(${p}) { this.one = ${p}; ${block(1, seen(p), [p])} } "two"(${p}) { ${block(1, seen(p), [p])} } }
const ${g} = (${p}) => { ${block(0, seen(p), [p])} };
${f}(${value()}); ${g}(${value()}); new ${c}(${value()}).two(${value()}); ${told([x, y, z, v, w])}`;
}
// A name that hides one of the top would be called instead of it, so those here are only called from the top.
const said = (s) => { const all = []; vm.runInNewContext(s, { tell: (v) => all.push(JSON.stringify(v)) }); return all.join("\n"); };
const scripts = Array.from({ length: Number(many ?? 500) }, script);
const made = execFileSync(small, { input: scripts.join("\0"), maxBuffer: 1 << 28 }).toString().split("\0");
let before = 0, after = 0;
scripts.forEach((s, i) => {
  let now;
  try { now = said(made[i]); } catch (e) { now = String(e); }
  if (now !== said(s)) { console.log(`script ${i} says something else:\n${s}\n${made[i]}`); process.exit(1); }
  before += new Set(s.match(/\b[a-z]+\b/g)).size;
  after += new Set(made[i].match(/\b[a-z]\b/gi)).size;
});
if (after >= before * 0.6) { console.log(`${after} names are left of ${before}`); process.exit(1); }
