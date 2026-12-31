// What a server and a browser made alike has the same name on both sides, whatever each looked at before, and what differs anywhere has another one:
// node sums.mjs [how many]
import fs from "node:fs";
import vm from "node:vm";

const [names, ...before] = ["names", "page", "live", "run"].map((f) => fs.readFileSync(new URL(`../../src/js/${f}.js`, import.meta.url), "utf8"));
// As the compiler puts a file after another one that has some of the same functions.
const own = [...names.matchAll(/^function (\w+)/gm)].map((m) => m[1]);
const base = own.reduce((s, f) => s.replace(new RegExp(`^function ${f}\\(`, "m"), `function ${f}$base(`), before.reverse().join("\n"));
const { digest, sums, P } = vm.runInThisContext(`(() => { ${base}\n${names}\nreturn { digest, sums, P }; })()`);

let state = 1;
const below = (n) => { state = (Math.imul(state, 1103515245) + 12345) >>> 0; return (state >>> 8) % n; };
const say = (why, i) => { throw new Error(`${why} (${i})`); };
const of = (o) => digest("", new P([o], 0));
// Each knows some others, so there are lists, trees, rings and all between.
function plan() {
  const n = 1 + below(12);
  return Array.from({ length: n }, () => ({ v: below(3), to: Array.from({ length: below(4) }, () => below(n)) }));
}
function made(plan) {
  const all = plan.map((p) => ({ v: p.v, to: null }));
  plan.forEach((p, i) => (all[i].to = p.to.map((k) => new P([all[k]], 0))));
  return all;
}
function reaches(plan, from) {
  const all = new Set([from]);
  for (const i of all) plan[i].to.forEach((k) => all.add(k));
  return all;
}
for (let i = 0; i < Number(process.argv[2] ?? 3000); i++) {
  const p = plan(), server = made(p), browser = made(p);
  sums.clear();
  const wanted = server.map(of);
  sums.clear();
  for (let k = 0; k < 20; k++) {
    const at = below(p.length);
    if (below(4) === 0) sums.clear();
    if (of(browser[at]) !== wanted[at]) say("the same has two names", i);
  }
  const changed = below(p.length);
  sums.clear();
  browser[changed].v = 7;
  p.forEach((_, at) => { if ((of(browser[at]) === wanted[at]) === reaches(p, at).has(changed)) say("a name doesn't say what changed", i); });
}
// Everyone in a large tree that knows its parent, each looked at on its own.
const tree = [{ id: 0, up: null, below: [] }];
for (let i = 1; i < 5000; i++) {
  const up = tree[(i - 1) >> 2], o = { id: i, up: new P([up], 0), below: [] };
  up.below.push(new P([o], 0));
  tree.push(o);
}
sums.clear();
const begin = performance.now();
if (new Set(tree.map(of)).size !== tree.length) say("two have one name", "tree");
if (performance.now() - begin > 5000) say("a large tree takes too long", "tree");
// So alike and so long that nobody can say in time where one is.
const line = Array.from({ length: 900 }, () => ({ before: null, after: null }));
line.forEach((o, i) => { o.before = i ? new P([line[i - 1]], 0) : null; o.after = i < 899 ? new P([line[i + 1]], 0) : null; });
sums.clear();
const once = of(line[400]);
sums.clear();
if (of(line[400]) === once || of(line[401]) === of(line[402])) say("two that may differ have one name", "line");
