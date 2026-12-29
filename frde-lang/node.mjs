// Runs what `frde --node` made: node.mjs program.wasm [name of tests]. Each test gets a machine of its own.
import { readFileSync, writeSync } from "node:fs";
const module = new WebAssembly.Module(readFileSync(process.argv[2]));
const only = process.argv[3] ?? "";
class Stop { constructor(code) { this.code = code } }
let failed = 0, passed = 0;
function run(turn) {
  let memory, name, fails = false, said = [];
  const text = (at, n) => new Uint8Array(memory.buffer, at, n);
  const node = {
    write: (to, at, n) => { name ? said.push(text(at, n).slice()) : writeSync(to, text(at, n)); return n },
    stop: (code) => { throw new Stop(code) },
    now: () => performance.now(),
    turn: () => turn,
    test: (at, n, f) => { name = Buffer.from(text(at, n)).toString(); fails = !!f; if (!name.includes(only)) throw new Stop(-2) },
  };
  let code = 0;
  try {
    const it = new WebAssembly.Instance(module, { node });
    memory = it.exports.memory;
    it.exports.main();
  } catch (e) {
    if (e instanceof Stop) code = e.code; else { code = 134; said.push(Buffer.from(String(e.stack) + "\n")); if (!name) console.error(e) }
  }
  if (!name) return code;
  if (code !== -2) {
    if ((code !== 0) === fails) passed++; else { failed++; writeSync(1, Buffer.concat(said)); console.log(`${name} failed`) }
  }
  return undefined;
}
let turn = 0, code;
do code = run(turn++); while (code === undefined);
if (code === -1) { console.log(`${passed} passed, ${failed} failed`); code = failed ? 1 : 0 }
process.exit(code);
