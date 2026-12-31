import fs from "node:fs";

const [, , program, to] = process.argv;
const code = new WebAssembly.Module(fs.readFileSync(program)), ran = new Map();
const functions = Buffer.from(WebAssembly.Module.customSections(code, "blocks")[0]).toString().trimEnd().split("\n").map((line) => ({ blocks: parseInt(line), name: line.slice(line.indexOf(" ") + 1) }));
const BYTES = (64 << 20) + 8192, FIRST_SECONDS = 4, PICTURES_IN_A_SECOND = 60;

function visit({ size, sharp, graphics, files, theDiskIsNew, canLock = true, calm = false, does }) {
  let w, now = 1.8e12, up = 0;
  const bytes = (at, n) => new Uint8Array(w.memory.buffer, at, n);
  const page = {
    log: (at, n) => { const said = Buffer.from(bytes(at, n)).toString(); if (/PANIC|REFUSED/.test(said)) throw new Error(said); },
    disk_read: (from, at, n) => (bytes(at, n).set(files.subarray(from, from + n)), 1),
    disk_write: (to, at, n) => (files.set(bytes(at, n), to), 1),
    disk_flush: () => 1,
    ask() { throw new Error("the first screen needs what runs the apps"); },
  };
  w = new WebAssembly.Instance(code, { page: new Proxy(page, { get: (o, k) => o[k] ?? (() => 0) }) }).exports;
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
  let at = w.ran.value;
  functions.forEach(({ blocks }, i) => {
    bytes(at, blocks).forEach((itRan, b) => itRan && (ran.get(i) ?? ran.set(i, new Set()).get(i)).add(b));
    at += blocks;
  });
}

const typesAndPoints = (event, steps) => {
  for (const hover of [[200, 200], [195, 420], [640, 360], [640, 700]]) event({ hover }), steps(0.1);
  for (const key of "hi") event({ key }), steps(0.1);
  event({ key: "Backspace" });
  steps(0.1);
};
const LARGE = [1280, 800], PHONE = [390, 844];
for (const graphics of [true, false]) {
  for (const [size, sharp] of [[LARGE, 1], [PHONE, 3]]) {
    const files = new Uint8Array(BYTES);
    for (const theDiskIsNew of [true, false]) visit({ size, sharp, graphics, files, theDiskIsNew, does: typesAndPoints });
  }
}
visit({ size: LARGE, sharp: 2, graphics: true, files: new Uint8Array(BYTES), theDiskIsNew: true, canLock: false, calm: true });
visit({ size: LARGE, sharp: 1, graphics: true, files: undefined, theDiskIsNew: true });
const inOrder = (a, b) => a - b;
fs.writeFileSync(to, [...ran.keys()].sort(inOrder).map((i) => `${i} ${[...ran.get(i)].sort(inOrder).join()} ${functions[i].name}\n`).join(""));
console.log(`${ran.size} of ${functions.length} functions run first`);
