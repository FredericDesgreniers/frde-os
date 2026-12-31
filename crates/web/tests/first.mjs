import fs from "node:fs";

const [, , program, to] = process.argv, others = to === "others", tells = to && !others;
if (!program) {
  console.error(`first.mjs program list     writes which blocks of which functions ran in some visits, for a program that was made with --tells
first.mjs program          fails if one of these visits with a finished program waits for the rest of it, and says for what
first.mjs program others   the same for visits that weren't in the list. If one of these waits, visits like it should be`);
  process.exit(2);
}
const code = new WebAssembly.Module(fs.readFileSync(program)), ran = new Map(), waits = new Map();
const rest = tells ? undefined : new WebAssembly.Module(fs.readFileSync(`${program}.rest`));
const functions = rest ? [] : Buffer.from(WebAssembly.Module.customSections(code, "blocks")[0]).toString().trimEnd().split("\n").map((line) => ({ blocks: parseInt(line), name: line.slice(line.indexOf(" ") + 1) }));
const BYTES = (64 << 20) + 8192, FIRST_SECONDS = 4, PICTURES_IN_A_SECOND = 60;

function visit({ luck, size, sharp, graphics, files, theDiskIsNew, canLock = true, calm = false, does }) {
  let w, now = 1.8e12 + luck * 40_000_000, up = 0, last = luck;
  const bytes = (at, n) => new Uint8Array(w.memory.buffer, at, n);
  const page = {
    log: (at, n) => { const said = Buffer.from(bytes(at, n)).toString(); if (/PANIC|REFUSED/.test(said)) throw new Error(said); },
    disk_read: (from, at, n) => (bytes(at, n).set(files.subarray(from, from + n)), 1),
    disk_write: (to, at, n) => (files.set(bytes(at, n), to), 1),
    disk_flush: () => 1,
    // WHY: hash tables look for things in another order each time, but the same visit has to run the same.
    fill_with_random: (at, n) => bytes(at, n).forEach((_, i, all) => (all[i] = (last = Math.imul(last, 1103515245) + 12345) >>> 16)),
    ask() { throw new Error("the first screen needs what runs the apps"); },
  };
  const imports = { page: new Proxy(page, { get: (o, k) => o[k] ?? (() => 0) }) };
  imports.rest = { wait: () => {
    const [, , ...from] = new Error().stack.split("\n").map((l) => l.trim().split(" (")[0]);
    waits.set(luck, from.slice(0, 3).join(" "));
    new WebAssembly.Instance(rest, { ...imports, first: w });
  } };
  w = new WebAssembly.Instance(code, imports).exports;
  const event = (e) => { const j = new TextEncoder().encode(JSON.stringify(e)); bytes(w.inbox(j.length), j.length).set(j); w.event(now, j.length); };
  const steps = (seconds) => { for (let i = 0; i < seconds * PICTURES_IN_A_SECOND; i++) { now += 1000 / PICTURES_IN_A_SECOND; up += 1000 / PICTURES_IN_A_SECOND; w.step(now, up); } };
  if (graphics) w.graphics();
  bytes(w.inbox(3), 3).set([116, 97, 98]);
  w.start(3, -1, 0);
  if (graphics) event({ graphics: null });
  for (const e of [{ size }, { online: true }, { seen: true }, { can_connect: null }]) event(e);
  const WHILE_THE_DISK_IS_OPENED = 0.05;
  steps(WHILE_THE_DISK_IS_OPENED);
  w.take(now, 7, files ? files.length - 8192 : 0, theDiskIsNew ? 1 : 0, 0);
  steps(0.1);
  for (const e of [{ size }, { online: true }, { seen: true }, { sharp }, { covered: 0 }, { calm }]) event(e);
  if (theDiskIsNew && canLock) event({ lock_question: { open: true } });
  steps(FIRST_SECONDS);
  does?.(event, steps);
  let at = w.ran?.value;
  functions.forEach(({ blocks }, i) => {
    bytes(at, blocks).forEach((itRan, b) => itRan && (ran.get(i) ?? ran.set(i, new Set()).get(i)).add(b));
    at += blocks;
  });
}

const pointsAndTypes = ([w, h]) => (event, steps) => {
  const ACROSS = 7, DOWN = 9;
  for (let i = 0; i < ACROSS * DOWN; i++) event({ hover: [Math.round(((i % ACROSS) + 0.5) * w / ACROSS), Math.round((Math.floor(i / ACROSS) + 0.5) * h / DOWN)] }), steps(0.02);
  for (const key of "hi") event({ key }), steps(0.1);
  event({ key: "Backspace" });
  for (const by of [40, -300, 200, 7, 0]) event({ size: [w - by, h - by] }), steps(0.05);
};
const files = new Uint8Array(BYTES), visits = [];
const comes = (size, sharp, how) => visits.push({ size, sharp, graphics: true, files, theDiskIsNew: true, does: pointsAndTypes(size), ...how });
const SCREENS = !others ? [[[1280, 720], 1], [[1512, 860], 2], [[1920, 970], 1], [[2560, 1300], 1], [[1536, 730], 1], [[820, 1180], 2], [[390, 844], 3], [[430, 932], 3], [[360, 780], 3]]
  : [[[1366, 650], 1], [[1440, 790], 2], [[1728, 1000], 2], [[1680, 930], 1], [[3440, 1300], 1], [[768, 1024], 2], [[412, 915], 3], [[375, 667], 2]];
for (const [size, sharp] of SCREENS) comes(size, sharp), comes(size, sharp, { theDiskIsNew: false });
for (const [size, sharp] of [SCREENS[0], SCREENS[5], SCREENS.at(-1)]) comes(size, sharp, { graphics: false }), comes(size, sharp, { graphics: false, theDiskIsNew: false });
comes(...SCREENS[1], { canLock: false, calm: true });
comes(...SCREENS[0], { files: undefined });
visits.forEach((v, i) => {
  if (v.theDiskIsNew) v.files?.fill(0);
  visit({ ...v, luck: others ? 1000 + i : i });
});
if (tells) {
  const inOrder = (a, b) => a - b;
  fs.writeFileSync(to, [...ran.keys()].sort(inOrder).map((i) => `${i} ${[...ran.get(i)].sort(inOrder).join()} ${functions[i].name}\n`).join(""));
  console.log(`${ran.size} of ${functions.length} functions run first`);
} else {
  console.log(`${waits.size} of ${visits.length} visits wait for the rest`, [...waits.values()]);
  process.exit(waits.size ? 1 : 0);
}
