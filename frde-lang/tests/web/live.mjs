// Random programs of values that change and answers that come late, against a version that works everything out from scratch:
// node live.mjs [how many] [seed]
import fs from "node:fs";
import vm from "node:vm";

const source = ["run.js", "live.js", "page.js", "signs.js"].map((f) => fs.readFileSync(new URL(`../../src/js/${f}`, import.meta.url), "utf8")).join("\n");
const NAMES = "signal memo effect ask ask_again give see settle newest is_changing is_the_one guess until in_a_change shown held P SHOWS ACTS on_gone Failure";
const fresh_library = vm.runInThisContext(`() => { ${source}\nreturn { ${NAMES.split(" ").join(", ")} }; }`);

let seed;
const random = (n) => {
  seed = (Math.imul(seed, 1103515245) + 12345) >>> 0;
  return (seed >>> 8) % n;
};
const WAITS = Symbol("waits");
const later = () => new Promise((f) => setImmediate(f));

async function one(first) {
  const { signal, memo, effect, ask, give, see, settle, newest, is_changing, is_the_one, guess, until, held, on_gone, in_a_change, SHOWS, ACTS } = fresh_library();
  seed = first;
  const signals = [], parts = [], asks = [], ends = [], open = [];
  // What throws in an effect is only written down by the library.
  const wrong = [];
  const say = (why) => { throw new Error(`${why} (SEED=${first})`); };
  const answer_of = (i, q) => q * 7 + i;
  const pick = () => random(3) === 0 || parts.length === 0 ? { signal: random(signals.length) } : { part: random(parts.length) };
  const live = (r) => ("signal" in r ? signals[r.signal].live : parts[r.part].live);
  const all_at_once = random(2) === 0, is_small = random(2) === 0;
  const make_signals = () => { for (let i = 0; i < 1 + random(is_small ? 3 : 5); i++) signals.push({ live: signal(i), now: i, base: i }); };
  const how = (r, read) => {
    const a = read(r.a);
    if (r.kind === 0) return (a + read(r.b)) % 17;
    if (r.kind === 1) return a % 2 ? read(r.b) : read(r.c);
    if (r.kind === 2) return a % 3;
    if (r.kind === 5) return a === r.k ? read(r.b) : read(r.c);
    return a === r.k;
  };
  const make_parts = () => { for (let i = 0, n = 2 + random(is_small ? 4 : 11); i < n; i++) {
    const r = { kind: random(6), a: pick(), b: pick(), c: pick(), k: random(5), i };
    if (r.kind === 4) {
      r.live = ask(() => see(live(r.a)), (q) => new Promise((done) => open.push({ r, q, done: () => done(answer_of(i, q)) })));
      asks.push(r);
    } else if (r.kind === 3) r.live = is_the_one(live(r.a), (v) => v, r.k);
    // As in `if opened.is(id).get()`, which asks for it anew each time.
    else if (r.kind === 5) r.live = memo(() => see(live(see(is_the_one(live(r.a), (v) => v, r.k)) ? r.b : r.c)));
    else r.live = memo(() => how(r, (x) => see(live(x))));
    parts.push(r);
  } };
  // From scratch: what it is with these signals, if every question had its answer or only those that came.
  const guesses = new Map();
  const guessed = (x, v, which) => {
    for (const k of which(live(x))) v = (v * 3 + k) % 7;
    return v;
  };
  const scratch = (values, came, which) => {
    const known = [];
    const read = (x) => {
      if ("signal" in x) return guessed(x, values[x.signal], which);
      const r = parts[x.part];
      if (known[x.part] === undefined) {
        if (r.kind === 4) {
          const q = read(r.a);
          known[x.part] = came(r, q) ? answer_of(r.i, q) : WAITS;
          if (known[x.part] === WAITS) throw WAITS;
        } else known[x.part] = how(r, read);
        known[x.part] = guessed(x, known[x.part], which);
      }
      if (known[x.part] === WAITS) throw WAITS;
      return known[x.part];
    };
    return (x) => { try { return read(x); } catch (e) { if (e !== WAITS) throw e; return WAITS; } };
  };
  // What an action waits for, which sees no guesses, and must not take those of others away either.
  const untils = [], has_untils = random(2) === 0;
  const pending = () => [...held].filter((h) => !h.sees_no_guesses_).length;
  const wait_until = (x, k) => {
    const w = { x, k, is_done: false };
    untils.push(w);
    until(() => see(live(x)) % 3 === k).then(() => (w.is_done = true));
  };
  const tree = [];
  const show = (depth) => {
    const s = { of: pick(), now: WAITS, inside: [], is_gone: false, only_if: null };
    on_gone(() => { s.is_gone = true; });
    effect(() => {
      const v = see(live(s.of));
      s.made = [];
      if (depth < 2 && v % 2) for (let i = 0; i < 1 + (v % 2); i++) s.made.push(show_as(s, depth + 1, (v + i) % parts.length));
      return [v, s.made];
    }, ([v, made]) => { s.now = v; s.inside = made; }, SHOWS);
    return s;
  };
  const show_as = (up, depth, part) => {
    const s = { of: { part }, now: WAITS, inside: [] };
    effect(() => {
      const v = see(live(s.of));
      const made = [];
      if (depth < 2 && v % 2) made.push(show_as(s, depth + 1, (v + 1) % parts.length));
      return [v, made];
    }, ([v, made]) => { s.now = v; s.inside = made; }, SHOWS);
    return s;
  };
  const all = [];
  const acts = [], given = new Set();
  let is_told_new = true;
  const act_on = (x) => effect(() => ({ v: see(live(x)) }), (o) => {
    if (given.has(o)) wrong.push("the same is given twice");
    given.add(o);
    if (!is_told_new && acts.at(-1) === o.v) wrong.push(`acted on ${o.v} again though only answers came`);
    is_told_new = pending() > 0;
    acts.push(o.v);
  }, ACTS);
  let acted;
  if (!all_at_once) {
    make_signals();
    make_parts();
  }
  in_a_change(() => {
    // As when a component makes them, so that they are there before what shows them has landed.
    if (all_at_once) {
      make_signals();
      make_parts();
      act_on((acted = pick()));
    }
    for (let i = 0; i < 1 + random(4); i++) all.push(show(0));
    effect(() => null, () => tree.push(...all), ACTS);
  });
  acted ??= pick();
  if (!all_at_once) act_on(acted);
  const look = (is_over) => {
    if (wrong.length) say(wrong[0]);
    const base = signals.map((s) => see(s.live.written_ ?? s.live));
    const landed = (n) => (n.guesses_ ? see(n.guesses_).map((g) => g.k) : []), last = (n) => guesses.get(n) ?? [];
    const at = scratch(base, () => true, landed);
    const newest_ = scratch(signals.map((s) => s.now), () => true, last);
    const check = (s) => {
      if (s.now === WAITS) return;
      const v = at(s.of);
      if (s.now !== v) say(`shows ${String(s.now)} and not ${String(v)}`);
      s.inside.forEach(check);
    };
    tree.forEach(check);
    if (!is_over) return;
    signals.forEach((s) => see(s.live.written_ ?? s.live) !== s.now && say("a change never landed"));
    if (pending()) say("something is still held");
    const bare = scratch(signals.map((s) => s.now), () => true, () => []);
    for (const w of untils) if (!w.is_done && bare(w.x) % 3 === w.k) say("waits for what is there");
    if (held.size !== untils.filter((w) => !w.is_done).length) say("something still looks");
    const all_there = (s) => {
      if (s.now !== newest_(s.of)) say(`ends with ${String(s.now)} and not ${String(newest_(s.of))}`);
      s.inside.forEach(all_there);
    };
    tree.forEach(all_there);
    if (acts.at(-1) !== newest_(acted)) say(`acted on ${acts.at(-1)} and not ${newest_(acted)}`);
    parts.forEach((r, i) => { if (see(r.live) !== newest_({ part: i })) say(`part ${i} is ${see(r.live)} and not ${newest_({ part: i })}`); });
    signals.forEach((s, i) => see(newest(s.live)) !== newest_({ signal: i }) && say("newest isn't"));
    if (asks.some((r) => see(is_changing(r.live)))) say("still says that it's changing");
  };
  settle();
  look(false);
  for (let step = 0; step < (is_small ? 7 : 25); step++) {
    if (random(2) || !open.length) {
      for (let i = 0; i < 1 + random(2); i++) {
        const s = signals[random(signals.length)];
        s.now = random(6);
        give(s.live, s.now);
        is_told_new = true;
      }
      if (random(3)) settle();
    } else {
      const [o] = open.splice(random(open.length), 1);
      o.done();
      await later();
    }
    if (random(4) === 0) await later();
    if (random(8) === 0) {
      is_told_new = true;
      let of = pick();
      // What `is` gives is shared by all who ask for the same.
      if (parts[of.part]?.kind === 3) of = { signal: 0 };
      const n = live(of), k = random(100000);
      const g = Object.assign((v) => (v * 3 + k) % 7, { k });
      ends.push([n, k, guess(n, g)]);
      guesses.set(n, [...(guesses.get(n) ?? []), k]);
    } else if (ends.length && random(6) === 0) {
      const [n, k, end] = ends.splice(random(ends.length), 1)[0];
      end();
      is_told_new = true;
      const all = guesses.get(n);
      const i = all.indexOf(k);
      guesses.set(n, all.filter((_, j) => j !== i));
    }
    // Nobody can press anything in a page that isn't there yet.
    if (has_untils && tree.length && random(5) === 0) wait_until(pick(), random(3));
    if (random(5) === 0) see(is_changing(parts[random(parts.length)].live));
    if (random(5) === 0) newest(signals[random(signals.length)].live);
    look(false);
  }
  settle();
  while (open.length) {
    open.splice(random(open.length), 1)[0].done();
    await later();
    look(false);
  }
  await later();
  look(true);
}

const from = Number(process.argv[3] ?? process.env.SEED ?? 1);
const many = Number(process.argv[2] ?? 3000);
let bad = 0;
const log = console.error;
for (let i = 0; i < many; i++) {
  try {
    await one(from + i);
  } catch (e) {
    log(String(e.stack).split("\n").slice(0, many === 1 ? 20 : 2).join("\n"));
    if (++bad === 5) break;
  }
}
if (bad) process.exit(1);
console.log(`${many} random programs were right`);
