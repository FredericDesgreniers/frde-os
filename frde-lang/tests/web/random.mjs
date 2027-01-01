// Runs what random.frde made, and compares what it does with what it has to do: random.mjs file
import { readFileSync } from "node:fs";
const f = process.argv[2], module = new WebAssembly.Module(readFileSync(f + ".wasm"));
const ROOM = 32, APART = 64;
let it, at, bytes, view, stack, traps = Infinity, returned = 0, stopped = 0;
for (const line of readFileSync(f + ".txt", "utf8").split("\n").filter(Boolean)) {
  const [seed, k, x, y, same, before, a, b, after] = line.split(" ");
  // One that stops leaves its part of the stack behind.
  if (traps > 500) {
    traps = 0; stack = undefined;
    it = new WebAssembly.Instance(module, {}).exports;
    at = it.memory.grow(1) * 65536;
    [bytes, view] = [new Uint8Array(it.memory.buffer), new DataView(it.memory.buffer)];
  }
  // What goes in and comes out, and then both areas, with something around them that has to stay.
  const area = i => at + APART * (2 * i + 2);
  bytes.fill(0xa5, at, at + 6 * APART);
  for (const i of [0, 1]) bytes.set(Buffer.from(before, "hex").subarray(i * ROOM, (i + 1) * ROOM), area(i));
  view.setBigInt64(at, BigInt(x), true); view.setUint32(at + 8, +y, true);
  view.setBigInt64(at + 16, BigInt(area(0)), true); view.setBigInt64(at + 24, BigInt(area(+same ? 0 : 1)), true);
  let is;
  try {
    it[k](at);
    const areas = [0, 1].map(i => Buffer.from(bytes.subarray(area(i), area(i) + ROOM)).toString("hex")).join("");
    const kept = bytes.subarray(at + 56, at + 6 * APART).every((b, i) => { const o = i + 56 - 2 * APART; return b === 0xa5 || o >= 0 && o % (2 * APART) < ROOM });
    const here = view.getBigInt64(at + 48, true); stack ??= here;
    is = `${view.getBigInt64(at + 32, true)} ${view.getUint16(at + 40, true)} ${areas}${kept ? "" : " and it wrote next to them"}${here === stack ? "" : " and the stack isn't as before"}`;
    returned++;
  } catch (e) {
    is = e.message === "unreachable" ? "stops - -" : e.message;
    traps++; stopped++; stack = undefined;
  }
  const want = `${a} ${b} ${after}`;
  if (is !== want) { console.log(`seed ${seed}, function ${k} with ${x}, ${y}, ${same}:\n  ${is}\nand it has to be\n  ${want}`); process.exit(1) }
}
console.log(`${returned} returned and ${stopped} stopped as WebAssembly.`);
// Otherwise it looks at nothing.
process.exit(returned > stopped && stopped > 0 ? 0 : 1);
