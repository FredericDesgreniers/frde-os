// An app gives back what its page no longer uses, and nothing else: node level_app.mjs <app made of level.frde or reaches.frde> <which of them>
import { spawn } from "node:child_process";

const [app, which] = process.argv.slice(2);
let bad = 0;
const is = (what, yes, saw) => { if (!yes && ++bad) console.error(`${what}: ${saw}`); };
// WHY: with `mistakes`, whoever uses what is gone finds nothing there that makes any sense.
const run = (lines, ...words) => new Promise((done) => {
  const c = spawn(app, ["--script", ...words], { timeout: 50_000 });
  let out = "", err = "";
  c.stdout.on("data", (d) => { out += d; });
  c.stderr.on("data", (d) => { err += d; });
  c.stdin.on("error", () => {});
  c.on("close", (code, signal) => done({ out, err, ends_well: code === 0, how: `${code} ${signal} ${err.slice(-300)}` }));
  c.stdin.end(["size 500 900 1", "mistakes", ...lines].join("\n") + "\n");
});
const times = (n, all) => Array(n).fill(all).flat();
async function several(all, most = 4) { const left = [...all]; await Promise.all(Array(most).fill(0).map(async () => { while (left.length) await left.shift()(); })); }

// Each of these ends where it began, after six times.
const AGAIN = {
  "a number": [[], ["press #n"]],
  "a part that asks": [[], ["press #asks", "wait 5"]],
  "another question": [["press #asks"], ["press #n", "wait 8"]],
  "another question before the answer": [["press #asks"], ["press #n"]],
  "what failed, asked again": [["press #asks", "press #n", "press #n", "wait 9"], ["press .anew", "wait 5"]],
  "a part that hears": [[], ["press #hears", "wait 5"]],
  "what goes on telling": [["press #hears"], ["wait 8"]],
  "what is deep": [[], ["press #deep", "wait 8"]],
  "a change in what is deep": [["press #deep"], ["press #n", "wait 8"]],
  "one that is chosen": [["press #deep"], ["press span"]],
  "another address": [["press #deep"], ["press #go", "wait 3", "press #back"]],
  "rows that go by their keys": [[], ["press #turn"]],
  "signals in a signal": [["press #nest"], ["press #add", "press .in", "press #clear"]],
  "a row that changes": [["press #nest", "press #add", "press #add"], ["press .in"]],
  "a signal of a part that is gone": [[], ["press #giver", "press #gives", "press #giver", "press #n", "press #forget"]],
  "what happened, looked at later": [[], ["press #later", "wait 5"]],
  "a part with a place of its own": [[], ["press #keeps", "press #cell", "press #keeps"]],
  "what leads to nothing of the page": [[], ["press #plain", "press #says", "press #plain"]],
  "a guess": [[], ["press #act", "wait 8"]],
  "a guess that was wrong": [[], ["press #fail", "wait 8"]],
  "several guesses at once": [[], ["press #act", "press #act", "press #fail"]],
  "all of it": [["press #deep"], ["press #nest", "press #asks", "press #hears", "wait 2", "press #n", "press #deep"]],
};
const LONG = "a long enough text";
// What it says once the part that made it is gone.
const REACHED = {
  cell: "[cell 4, cell 4||none||]2", several: "several 7, several 7", weak: "weak 4, weak 4", signal: "[|mine 4, signal 6, mine 4, signal 6|none||]2", text: "[||a text||]2",
  closure: "[||none|a closure in 2|]2", task: "[||none||a task 6 a task 6]2", promise: "[|promise 7, promise 7|none||]2", node: "[||none||]2", drops: "164", fails: "[||none||]2", context: "context 7, context 7",
  thread: "thread 6", static: LONG, constant: LONG, hidden: LONG, dyn: "dyn 3, dyn 3", other: LONG, panic: LONG, tags: "tags",
};
// All of these in any order. `SEED=<n>` does one of them again.
const ANY = [..."n asks hears deep nest giver gives keeps plain says cell turn add clear later forget act fail go back n asks deep".split(" ").map((b) => `press #${b}`), "press .anew", "press .in", "press .in", "press span", "wait 1", "wait 1", "wait 3", "wait 6"];
function by_chance(seed) { let n = seed; return (of) => { n = n + 0x6d2b79f5 | 0; let t = Math.imul(n ^ n >>> 15, 1 | n); t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) % of; }; }
const SEEDS = process.env.SEED ? [+process.env.SEED] : Array.from({ length: 200 }, (_, i) => Date.now() % 1e9 + i);
if (which === "level") await several(SEEDS.map((seed) => async () => {
  const any = by_chance(seed), { ends_well, how } = await run([...Array([20, 60, 150][any(3)]).fill().map(() => ANY[any(ANY.length)]), "wait 30"]);
  is(`anything in any order, SEED=${seed}`, ends_well, how);
}));
if (which === "level" && !process.env.SEED) await several(Object.entries(AGAIN).map(([what, [first, again]]) => async () => {
  // WHY: what an answer that is late has to do isn't there any more, or still there, a moment later.
  const { out, ends_well, how } = await run([...first, ...times(6, again), "wait 80", "things", ...times(24, again), "wait 80", "things"]);
  const [before, after] = [...out.matchAll(/^things (\d+)$/gm)].map((m) => +m[1]);
  is(`${what} ends well`, ends_well, how);
  is(`no more is there after ${what}, again and again`, after <= before + 8, `${before}, and then ${after}`);
}));
if (which === "reaches") await several(Object.entries(REACHED).map(([what, says]) => async () => {
  const { out, ends_well, how } = await run(["press .put", "press .put", "wait 1", "press #off", "wait 60", "press #look", "press #off", "press #look", "says"], what);
  is(`what is in a ${what} is still there, or is known to be gone`, (ends_well || what === "panic") && out.trimEnd().endsWith(`says offlook${says}`), `${out} ${how}`);
}));
if (!bad) console.log(`${which}: an app gives back what nobody uses`);
process.exit(bad ? 1 : 0);
