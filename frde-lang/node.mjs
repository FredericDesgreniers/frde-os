import { existsSync, readFileSync, writeSync } from "node:fs";
const [, , program, partOfTheNamesOfTests = ""] = process.argv;
const module = new WebAssembly.Module(readFileSync(program));
const rest = existsSync(`${program}.rest`) && new WebAssembly.Module(readFileSync(`${program}.rest`));
class Stop { constructor(code) { this.code = code } }
let failed = 0, passed = 0;
function runInAMachineOfItsOwn(turn) {
  let memory, name, fails = false, said = [];
  const text = (at, n) => new Uint8Array(memory.buffer, at, n);
  const node = {
    write: (to, at, n) => { name ? said.push(text(at, n).slice()) : writeSync(to, text(at, n)); return n },
    stop: (code) => { throw new Stop(code) },
    now: () => performance.now(),
    fill_with_random: (at, n) => void crypto.getRandomValues(text(at, n)),
    turn: () => turn,
    test: (at, n, f) => { name = Buffer.from(text(at, n)).toString(); fails = !!f; if (!name.includes(partOfTheNamesOfTests)) throw new Stop(-2) },
  };
  let code = 0;
  try {
    let waited = 0;
    const wait = () => { if (waited++) throw new Error("it still waits for what is there"); new WebAssembly.Instance(rest, { node, first: it.exports }) };
    const it = new WebAssembly.Instance(module, { node, rest: { wait } });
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
do code = runInAMachineOfItsOwn(turn++); while (code === undefined);
if (code === -1) { console.log(`${passed} passed, ${failed} failed`); code = failed ? 1 : 0 }
process.exit(code);
