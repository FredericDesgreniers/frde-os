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

const NO_SCREEN_BEFORE = -1;
function visit({ luck, size, sharp, graphics, files, theDiskIsNew, canLock = true, isLocked = false, screen = NO_SCREEN_BEFORE, calm = false, does }) {
  let w, now = 1.8e12 + luck * 40_000_000, up = 0, last = luck, words = [], asked = [];
  const bytes = (at, n) => new Uint8Array(w.memory.buffer, at, n);
  const page = {
    log: (at, n) => { const said = Buffer.from(bytes(at, n)).toString(); if (/PANIC|REFUSED/.test(said)) throw new Error(said); },
    disk_read: (from, at, n) => (bytes(at, n).set(files.subarray(from, from + n)), 1),
    disk_write: (to, at, n) => (files.set(bytes(at, n), to), 1),
    disk_flush: () => 1,
    // WHY: hash tables look for things in another order each time, but the same visit has to run the same.
    fill_with_random: (at, n) => bytes(at, n).forEach((_, i, all) => (all[i] = (last = Math.imul(last, 1103515245) + 12345) >>> 16)),
    words: (at, n) => { words = JSON.parse(Buffer.from(bytes(at, n)).toString()); },
    request: (at, n) => { asked.push(JSON.parse(Buffer.from(bytes(at, n)).toString()).id); },
    ask() { throw new Error("the first screen needs what runs the apps"); },
  };
  const imports = { page: new Proxy(page, { get: (o, k) => o[k] ?? (() => 0) }) };
  imports.rest = { wait: () => {
    const [, , ...from] = new Error().stack.split("\n").map((l) => l.trim().split(" (")[0]);
    waits.set(luck, from.slice(0, 3).join(" "));
    new WebAssembly.Instance(rest, { ...imports, first: w });
  } };
  w = new WebAssembly.Instance(code, imports).exports;
  const event = (e, body = "") => {
    const [j, b] = [JSON.stringify(e), body].map((t) => new TextEncoder().encode(t)), all = j.length + b.length;
    bytes(w.inbox(all), all).set([...j, ...b]);
    w.event(now, j.length);
  };
  const steps = (seconds) => { for (let i = 0; i < seconds * PICTURES_IN_A_SECOND; i++) { now += 1000 / PICTURES_IN_A_SECOND; up += 1000 / PICTURES_IN_A_SECOND; w.step(now, up); } };
  if (graphics) w.graphics();
  bytes(w.inbox(3), 3).set([116, 97, 98]);
  w.start(3, screen, 0);
  if (graphics) event({ graphics: null });
  for (const e of [{ size }, { online: true }, { seen: true }, { can_connect: null }]) event(e);
  const WHILE_THE_DISK_IS_OPENED = isLocked ? 3 : 0.05;
  steps(WHILE_THE_DISK_IS_OPENED);
  if (isLocked) event({ unlocked: null }), steps(0.05);
  w.take(now, 7, files ? files.length - 8192 : 0, theDiskIsNew ? 1 : 0, isLocked ? 1 : 0);
  steps(0.1);
  for (const e of [{ size }, { touch_first: size[0] < 1000 }, { online: true }, { seen: true }, { sharp }, { covered: 0 }, { calm }]) event(e);
  if (isLocked) event({ lock_question: { open: false } });
  else if (theDiskIsNew && canLock) event({ lock_question: { open: true } });
  steps(FIRST_SECONDS);
  const pressAt = (at) => {
    const NOWHERE = [-1, -1], withAFinger = [{ touch: at }, { touch: NOWHERE }, { click: at }], withAMouse = [{ hover: at }, { down: at }, { drag: at }, { up: at }];
    for (const e of size[0] < 1000 ? withAFinger : withAMouse) event(e), steps(0.1);
    steps(1);
  };
  const press = (label) => {
    const found = words.find(([, text]) => text === label) ?? words.find(([, text]) => text.startsWith(label));
    if (!found) throw new Error(`there is no ${label} in ${words.map(([, text]) => text).join(" | ")}`);
    const [x, y, wide, high] = found[2];
    pressAt([x + (wide >> 1), y + (high >> 1)]);
  };
  const answers = (says) => {
    if (!asked.length) throw new Error("nothing was asked");
    for (const id of asked.splice(0)) says(id);
  };
  const whatIsCalled = (label) => { const i = words.findIndex(([, text]) => text === label); return [i, words[i][5]]; };
  const whatCanBePressed = () => words.flatMap(([role, , , , , key], i) => (role === "button" ? [[i, key]] : []));
  does?.(event, steps, { press, pressAt, whatCanBePressed, whatIsCalled, answers });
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
const locks = (event, steps, { press }) => {
  const goes = (locking) => (event({ locking }), steps(1));
  press("Set up passkey");
  for (const how of ["asks_for_passkey", "failed"]) goes(how);
  press("Set up passkey");
  for (const how of ["asks_for_passkey", "needs_another_passkey", "asks_for_passkey", "asks_again", "unsure", "done"]) goes(how);
  event({ locked: null }), steps(2.4);
  event({ lock_question: { open: false } }), steps(1);
};
const locksLater = (event, steps, { press }) => press("Not now");
const locksLaterWithKeys = (event, steps) => { for (const key of ["Tab", "Tab", "Enter"]) event({ key }), steps(1); };
const locksLaterWithAScreenReader = (event, steps, { whatIsCalled }) => (event({ choose: whatIsCalled("Not now") }), steps(1));
const skipsTheTour = (event, steps, { press }) => press("Skip");
const asksForAnApp = (event, steps, { press, answers }) => {
  for (const idea of ["A tiny pet", "A map of your town", "Connect Four"]) press(idea);
  for (const key of ["End", " ", "p", "l", "e", "a", "s", "e", ",", "Backspace", "?"]) event({ key }), steps(0.05);
  press("Send"), steps(3);
  const answer = JSON.stringify({ say: "Here it is.", commands: [], done: true });
  answers((id) => {
    for (const part of [answer.slice(0, 12), answer.slice(12)]) event({ part: { id } }, part), steps(0.3);
  });
  steps(1);
};
const typesAndSends = (text) => (event, steps) => { for (const key of [...text, "Enter"]) event({ key }), steps(0.05); steps(3); };
const stops = (event, steps, { press }) => press("Stop");
const playsAround = ([w, h]) => (event, steps, { press, pressAt, whatCanBePressed }) => {
  const middle = [w >> 1, h >> 1], NOWHERE = [-1, -1];
  for (const by of [60, -60]) event({ wheel: [...middle, 0, by] }), steps(0.3);
  event({ touch: middle }), event({ pan: [...middle, 0, -40] }), steps(0.1), event({ touch: NOWHERE }), event({ fling: [...middle, 0, -600] }), steps(1);
  pressAt([10, h >> 1]);
  press("Use the dark theme"), press("Use the light theme");
  for (const key of ["Tab", "Tab", "BackTab", "a", "b", "ArrowLeft", "ArrowRight", "Home", "End", "Backspace", "Backspace", "Escape"]) event({ key }), steps(0.2);
  for (const [i, key] of whatCanBePressed()) event({ stand: [i, key] }), steps(0.2);
  for (let i = 0; i < 8; i++) event({ key: "Tab" }), steps(0.2);
  event({ key: "Escape" }), event({ back: null }), steps(0.5);
  event({ covered: h >> 2 }), steps(0.5), event({ covered: 0 }), steps(0.5);
  event({ online: false }), steps(0.5), event({ online: true }), steps(0.5);
};
const WHAT_NEEDS_THE_APPS = ["ask", "begin"];
const isBlamedOnAnAppIfTheRestDoesNotArrive = !tells && WebAssembly.Module.imports(code).some(({ name }) => WHAT_NEEDS_THE_APPS.includes(name));
if (isBlamedOnAnAppIfTheRestDoesNotArrive) throw new Error("the first file runs apps, which may still need the rest meanwhile");
const files = new Uint8Array(BYTES), visits = [];
const comes = (size, sharp, how) => visits.push({ size, sharp, graphics: true, files, theDiskIsNew: true, does: pointsAndTypes(size), ...how });
const SCREENS = !others ? [[[1280, 720], 1], [[1512, 860], 2], [[1920, 970], 1], [[2560, 1300], 1], [[1536, 730], 1], [[820, 1180], 2], [[390, 844], 3], [[430, 932], 3], [[360, 780], 3]]
  : [[[1366, 650], 1], [[1440, 790], 2], [[1728, 1000], 2], [[1680, 930], 1], [[3440, 1300], 1], [[768, 1024], 2], [[412, 915], 3], [[375, 667], 2]];
for (const [size, sharp] of SCREENS) comes(size, sharp), comes(size, sharp, { theDiskIsNew: false });
for (const [size, sharp] of [SCREENS[0], SCREENS[5], SCREENS.at(-1)]) comes(size, sharp, { graphics: false }), comes(size, sharp, { graphics: false, theDiskIsNew: false });
comes(...SCREENS[1], { canLock: false, calm: true });
comes(...SCREENS[0], { files: undefined });
const oneAfterTheOther = (...all) => (...how) => all.forEach((does) => does(...how));
for (const [size, sharp] of [SCREENS[0], SCREENS.at(-1)]) {
  const plays = playsAround(size);
  for (const all of [[plays, locks, asksForAnApp], [locksLater, plays], [locksLaterWithKeys, plays], [locksLaterWithAScreenReader, plays], [skipsTheTour, plays], [typesAndSends("a small counter, please"), stops]]) comes(size, sharp, { does: oneAfterTheOther(...all) });
}
for (const isLocked of [true, false]) comes(...SCREENS[0], { does: locks }), comes(...SCREENS[0], { theDiskIsNew: false, isLocked }), comes(...SCREENS[0], { theDiskIsNew: false, isLocked, screen: 1 });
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
