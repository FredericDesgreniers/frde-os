// The rows of a list are where a list made anew has them, whatever goes, comes and moves, and a row that stays keeps its tags:
// node rows.mjs [how many] [seed]
import fs from "node:fs";
import vm from "node:vm";

const source = ["server", "run", "live", "page", "signs"].map((f) => fs.readFileSync(new URL(`../../src/js/${f}.js`, import.meta.url), "utf8"));
source.push("function new_many() {\n  return new PageNode(11, null);\n}\n", "function new_signs() {\n  return new Proxy({}, { get: () => () => {} });\n}\n");
const functions = new Map();
// As the compiler does, the last file with a function is the one that counts.
for (const s of source) for (const m of s.matchAll(/^(?:async )?(?:function|class|const|let) (\w+)/gm)) functions.set(m[1], s);
const parts = source.map((s) => s.split(/\n(?=(?:async )?(?:function|class|const|let) )/).filter((p) => { const n = /^(?:async )?(?:function|class|const|let) (\w+)/m.exec(p)?.[1]; return n && functions.get(n) === s; }).join("\n"));
const { effect, field, guess, newest, ACTS, is_the_one, waits_to_land, on_gone, held, SHOWS, signal, rows, memo, ask, in_a_change, give, settle, see, PageNode, P } = vm.runInThisContext(`(() => { ${parts.join("\n")}\nreturn { effect, field, guess, newest, ACTS, is_the_one, waits_to_land, on_gone, held, SHOWS, signal, rows, memo, ask, in_a_change, give, settle, see, PageNode, P }; })()`);

let state = Number(process.argv[3] ?? 1);
const below = (n) => { state = (Math.imul(state, 1103515245) + 12345) >>> 0; return (state >>> 8) % n; };
const pick = (l) => l[below(l.length)];
const say = (why, i) => { throw new Error(i === undefined ? why : `${why} (${i})`); };
let moves = 0;
PageNode.prototype.hasAttribute = () => false;
const put_in = PageNode.prototype.put_in;
PageNode.prototype.put_in = function (...all) { moves++; return put_in.apply(this, all); };
const tag = (name) => new PageNode(1, name);
function page(key, before, items) {
  const inside = tag("ul"), at = tag("end"), made = new Map();
  if (before) inside.append(tag("before"));
  inside.append(at);
  rows(at, () => { const all = items(); return new P(all, 0, all.length); }, key, (o) => {
    const v = o.v, last = tag(String(v));
    made.set(v, last);
    if (v % 3 === 0) {
      const begin = tag(`${v}a`);
      inside.insertBefore(begin, null);
      inside.insertBefore(last, null);
      last.first_ = begin;
    }
    return last;
  });
  return { inside, made };
}
function page_of(first, key, before) {
  const list = signal(first), p = page(key, before, () => see(list));
  settle();
  return { ...p, give: (l) => { give(list, l); settle(); } };
}
const wanted = (list, before) => [...(before ? ["before"] : []), ...list.flatMap((v) => (v % 3 === 0 ? [`${v}a`, `${v}`] : [`${v}`])), "end"].join(" ");
const found = (p) => { const all = []; for (let c = p.inside.firstChild; c; c = c.nextSibling) all.push(c.localName); return all.join(" "); };
function changed(list, fresh) {
  const l = [...list], at = () => below(l.length);
  for (let n = below(3); n >= 0; n--) {
    const how = below(7);
    if (how === 0) l.splice(below(l.length + 1), 0, fresh());
    else if (l.length === 0) continue;
    else if (how === 1) l.splice(at(), 1 + below(3));
    else if (how === 2) { const a = at(), b = at(); [l[a], l[b]] = [l[b], l[a]]; }
    else if (how === 3) l.splice(at(), 0, l.splice(at(), 1)[0]);
    else if (how === 4) l.reverse();
    else if (how === 5) l[at()] = fresh();
    else if (below(4) === 0) l.length = 0;
  }
  return l;
}
for (let i = 0; i < Number(process.argv[2] ?? 3000); i++) {
  let next = 1;
  const fresh = () => next++, before = below(2) === 1;
  let list = Array.from({ length: below(9) }, fresh);
  const p = page_of(list, below(2) ? (v) => v : null, before);
  if (found(p) !== wanted(list, before)) say(`${found(p)}, not ${wanted(list, before)}`, i);
  for (let k = 0; k < 6; k++) {
    const old = list, tags = new Map(p.made);
    list = changed(list, fresh);
    p.give(list);
    if (found(p) !== wanted(list, before)) say(`from ${old} to ${list}: ${found(p)}`, i);
    for (const v of old) if (list.includes(v) && p.made.get(v) !== tags.get(v)) say(`${v} was made again`, i);
  }
}
// What someone does most often touches only the rows that it's about.
const many = Array.from({ length: 1000 }, (_, i) => i * 3 + 1);
for (const [what, list, most] of [
  ["two that change places", many.with(1, many[998]).with(998, many[1]), 2],
  ["two neighbours that change places", many.with(500, many[501]).with(501, many[500]), 1],
  ["one that goes", many.toSpliced(500, 1), 0],
  ["one that comes", many.toSpliced(500, 0, 5000), 3],
  ["one that goes to the end", [...many.toSpliced(3, 1), many[3]], 1],
]) {
  const p = page_of(many, null, false);
  moves = 0;
  p.give(list);
  if (found(p) !== wanted(list, false)) say(what);
  if (moves > most) say(`${what}: ${moves} tags were moved`);
}
// And also where some of the rows are an answer that comes late, in any order, while the others change.
const tick = () => new Promise((f) => setImmediate(f));
let waited = 0;
for (let i = 0; i < 1500; i++) {
  let next = 1;
  const fresh = () => next++, far = (l) => l.map((v) => v + 1e6);
  const open = [], answers = [Array.from({ length: below(7) }, fresh)];
  let own = answers[0], p;
  const question = signal(0), here = signal(own);
  const put_together = pick([(late) => late, (late, own) => [...late, ...far(own)], (late, own) => [...far(own.filter((v) => !late.includes(v))), ...late]]);
  in_a_change(() => {
    const answer = ask(() => see(question), (q) => new Promise((f) => open.push(() => f(answers[q]))));
    const all = memo(() => { const late = see(answer); return put_together(late, see(here)); });
    p = page(below(2) ? (v) => v : null, false, () => see(all));
  });
  settle();
  const answer_one = async () => { open.splice(below(open.length), 1)[0](); for (let n = 0; n < 3; n++) await tick(); settle(); };
  for (let k = 0; k < 8; k++) {
    const how = below(3);
    if (how === 0) { answers.push(changed(answers.at(-1), fresh)); give(question, answers.length - 1); settle(); }
    else if (how === 1) { own = changed(own, fresh); give(here, own); settle(); }
    else if (open.length) await answer_one();
    waited += open.length > 0;
  }
  while (open.length) await answer_one();
  for (let n = 0; n < 5; n++) await tick();
  settle();
  const list = put_together(answers.at(-1), own);
  if (found(p) !== wanted(list, false)) say(`after all answers: ${found(p)}, not ${wanted(list, false)}`, i);
}
if (waited < 1500) say("nothing waited");
const tick_often = async () => { settle(); for (let n = 0; n < 3; n++) await tick(); settle(); };
{
  // Two changes that wait become one: a row that was made in the first has to hear of what the second had changed by then.
  const turn = signal(0), asked = signal(0), list = signal([]), open = [], said = [], at = tag("end");
  tag("ul").append(at);
  in_a_change(() => {
    const a = ask(() => see(asked), (v) => new Promise((f) => open.push(() => f(v))));
    effect(() => see(a), () => {}, SHOWS);
    rows(at, () => { see(asked); return new P(see(list), 0, see(list).length); }, (v) => v, () => { effect(() => see(turn), (v) => said.push(v), SHOWS); return tag("li"); });
  });
  const answer_all = async () => { settle(); while (open.length) { open.pop()(); await tick_often(); } };
  await answer_all();
  give(asked, 1);
  give(list, [1]);
  settle();
  give(turn, 1);
  give(asked, 2);
  await answer_all();
  if (said.at(-1) !== 1) say(`a row that was made in a change that waited says ${said}`);
}
{
  // Whoever asks from outside which one is chosen gets an answer, also while a change waits in which nobody had asked that before.
  const chosen = signal(1), shown = signal(0), wait = signal(0), open = [], is = () => is_the_one(chosen, (v) => v, 1), said = [];
  in_a_change(() => { const a = ask(() => see(shown), (v) => new Promise((f) => open.push(() => f(v)))); effect(() => see(a), () => {}, SHOWS); });
  effect(() => (see(shown) ? see(is()) : null), (v) => said.push(v), SHOWS);
  settle();
  open.pop()();
  await tick_often();
  give(shown, 1);
  settle();
  if (see(is()) !== true) say("who asks from outside");
  open.pop()();
  await tick_often();
  give(chosen, 2);
  settle();
  if (said.join() !== ",true,false" || see(is()) !== false) say(`who asked inside: ${said}`);
}
// What is in a row says what there is now, also if it was made in a change that waits while something else changed, and whoever asks from outside gets an answer.
const first = state;
const had = { held: 0, asked: 0, seen: 0, guessed: 0 };
for (let i = 0; i < 2000; i++) {
  state = (first * 100003 + i) * 7919;
  let next = 1;
  const fresh = () => next++, open = [], answers = [Array.from({ length: below(5) }, fresh)], living = new Set();
  const question = signal(0), slow = signal(0), turn = signal(0), chosen = signal(1), here = signal([]), all_of_it = signal({ unit: 0 }), is = (v) => is_the_one(chosen, (v) => v, v), told = signal(0), told_again = signal(0), alone = signal(0), ends = [];
  let late, turned = 0;
  in_a_change(() => {
    // What is between a signal and who reads it is there already, if someone outside of the rows looks at it as well.
    const unit = field(all_of_it, "unit", (p) => new P(p.o[p.k], "unit"), null), twice = memo(() => see(turn) * 2);
    effect(() => [see(unit), see(twice)], () => {}, SHOWS);
    // What is told as soon as it's known, and a question about that, which makes whoever tells it wait. And someone who changes something because of it.
    const soon = ask(() => see(newest(twice)), (q) => new Promise((f) => open.push(() => f(q))));
    effect(() => see(soon), (v) => { late = v; }, SHOWS);
    effect(() => see(newest(twice)), (v) => { give(told, v); give(told_again, v); }, ACTS);
    // And a part that waits for ever, which is nobody else's business.
    if (i % 3 === 0) { const never = ask(() => see(alone), (v) => (v ? new Promise(() => {}) : Promise.resolve(0))); effect(() => see(never), () => {}, SHOWS); }
    const later = (of, give) => ask(() => see(of), (q) => new Promise((f) => open.push(() => f(give(q)))));
    const answer = later(question, (q) => answers[q]), other = later(slow, (q) => q), all = memo(() => [...see(answer), ...see(here)]), at = tag("end");
    tag("ul").append(at);
    effect(() => see(other), () => {}, SHOWS);
    rows(at, () => { const l = see(all); return new P(l, 0, l.length); }, (v) => v, (o) => {
      const s = { key: o.key_, in_: signal(0) };
      living.add(s);
      on_gone(() => living.delete(s));
      effect(() => see(turn), (v) => { s.turn = v; }, SHOWS);
      effect(() => see(unit), (v) => { s.unit = v; }, SHOWS);
      effect(() => see(twice), (v) => { s.twice = v; }, SHOWS);
      effect(() => (see(turn) % 2 ? see(is(s.key)) : null), (v) => { s.is = v; }, SHOWS);
      return tag("li");
    });
  });
  const look = () => {
    settle();
    const now = open.length ? turn.v : ends.length ? ends.at(-1).as : turned;
    if (!open.length && (told.v !== now * 2 || told_again.v !== now * 2)) say(`who was told says ${told.v} and ${told_again.v}, not ${now * 2}`, i);
    if (!open.length && late !== now * 2) say(`the answer about the newest is ${late} and not ${now * 2}`, i);
    for (const s of living) {
      if (waits_to_land(s.in_)) continue;
      had.seen++;
      const is = now % 2 ? chosen.v === s.key : null;
      const said = [s.turn, s.twice, s.unit, s.is].join(), wanted = [now, now * 2, all_of_it.v.unit, is].join();
      if (said !== wanted) say(`row ${s.key} says ${said} and not ${wanted}`, i);
    }
  };
  const answer_one = async () => { open.splice(below(open.length), 1)[0](); for (let n = 0; n < 3; n++) await tick(); };
  settle();
  while (open.length) await answer_one();
  await tick_often();
  give(alone, 1);
  settle();
  for (let k = 1; k < 12; k++) {
    for (let n = below(3); n >= 0; n--) {
      const how = below(10);
      if (how === 0) { answers.push(changed(answers.at(-1), fresh)); give(question, answers.length - 1); }
      else if (how === 1) give(here, changed(here.v, fresh));
      else if (how === 2) give(chosen, 1 + below(next));
      else if (how === 3) give(turn, (turned = k));
      else if (how === 8) { const as = below(6); ends.push({ as, end: guess(turn, () => as) }); had.guessed++; }
      else if (how === 9 && ends.length) ends.splice(below(ends.length), 1)[0].end();
      else if (how === 4) give(slow, k);
      else if (how === 7) give(all_of_it, { unit: k });
      else if (how === 5) { const v = 1 + below(next); had.asked++; if (see(is(v)) !== (chosen.v === v)) say(`from outside, ${v} isn't what it was`, i); }
      else if (open.length) await answer_one();
    }
    if (below(3)) look();
    had.held += open.length > 0;
  }
  settle();
  while (open.length) { await answer_one(); look(); }
  if (held.size > (i % 3 === 0 ? 1 : 0)) say(`${held.size} changes still wait`, i);
  held.clear();
}
if (had.held < 2000 || had.asked < 2000 || had.seen < 5000 || had.guessed < 1000) say(`too little happened: ${JSON.stringify(had)}`);
const answers_to = (open) => (v) => new Promise((f) => open.push(() => f(v)));
{
  // A question about the newest of something makes whoever tells the newest wait. However often something happens then, they don't pile up.
  const a = signal(1), b = signal(0), open = [], said = [];
  const sum = memo(() => see(a) * 10), soon = ask(() => see(newest(sum)), answers_to(open));
  effect(() => see(soon), (v) => said.push(v), SHOWS);
  effect(() => see(sum) + see(b), () => {}, SHOWS);
  settle();
  open.pop()();
  await tick_often();
  const ends = [guess(a, () => 2), guess(a, () => 3)];
  for (let n = 1; n < 20; n++) { give(b, n); give(a, n); settle(); }
  if (held.size > 2) say(`${held.size} changes wait for the answer about one value`);
  while (open.length) { open.shift()(); await tick_often(); }
  ends.forEach((f) => f());
  await tick_often();
  while (open.length) { open.shift()(); await tick_often(); }
  if (said.at(-1) !== 190 || held.size) say(`the answer about the newest is ${said}, and ${held.size} changes wait`);
}
{
  // What never equals itself isn't told for ever, and an answer without a value is one.
  const a = signal(NaN), nan = memo(() => see(a)), open = [], said = [];
  const nothing = ask(() => 1, () => new Promise((f) => open.push(() => f(undefined))));
  effect(() => see(newest(nan)), () => said.push("nan"), SHOWS);
  effect(() => see(newest(nothing)), () => said.push("nothing"), SHOWS);
  settle();
  open.pop()();
  await tick_often();
  give(a, NaN);
  settle();
  if (said.join() !== "nan,nothing") say(`what is told: ${said}`);
}
{
  // A row that goes in a change that waits, and comes back because of something else that lands before it, says what there is by then.
  const asked = signal(0), less = signal(false), those = signal([1]), turn = signal(0), open = [], said = {}, found = [], at = tag("end");
  tag("ul").append(at);
  in_a_change(() => {
    const answer = ask(() => see(asked), answers_to(open));
    effect(() => see(answer), () => {}, SHOWS);
    effect(() => see(turn), () => found.push(`${said[1]} ${said[2]}`), ACTS);
    rows(at, () => { const l = see(less) ? see(those) : [1, 2]; return new P(l, 0, l.length); }, (v) => v, (o) => { effect(() => see(turn), (v) => { said[o.key_] = v; }, SHOWS); return tag("li"); });
  });
  settle();
  open.pop()();
  await tick_often();
  give(asked, 1);
  give(less, true);
  give(turn, 1);
  settle();
  give(those, [1, 2]);
  settle();
  while (open.length) { open.pop()(); await tick_often(); }
  if (found.join() !== "0 0,1 1") say(`whoever acts finds these in two rows, of which one came back: ${found}`);
}
