// Whether hash tables start where the page or `node.mjs` says, and only a program that has some asks for that.
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
export function hashTables(is, withoutTables) {
  const run = (program, ...args) => execFileSync(program, args, { encoding: "utf8" });
  const made = (kind) => {
    const to = `target/run/start${kind}.wasm`;
    run(process.env.FRDE || "./target/frde", "a=tests/web/start.frde", kind, "-o", to);
    return to;
  };
  const inPage = new WebAssembly.Module(readFileSync(made("--web"))), inNode = made("--node");
  const imports = (m) => WebAssembly.Module.imports(m).map((i) => `${i.module}.${i.name}`).join(" ");
  const twoHashes = (...random) => {
    const asked = [];
    const fill_with_random = (at, n) => { asked.push(n); new BigUint64Array(it.memory.buffer, at, 2).set(random) };
    const it = new WebAssembly.Instance(inPage, { page: { fill_with_random } }).exports;
    const [a, b] = [it.hash_in_a_new_table(), it.hash_in_a_new_table()];
    is("bytes that are asked for, once", asked.join(" "), "16");
    is("two tables have the same hash", a === b, false);
    return a;
  };
  const hashes = [twoHashes(1n, 1n), twoHashes(2n, 1n), twoHashes(1n, 2n)];
  is("different hashes, as each word makes them", new Set(hashes).size, 3);
  is("the hash with the same words again", twoHashes(1n, 1n), hashes[0]);
  is("what a program with tables imports", imports(inPage), "page.fill_with_random");
  is("one without them imports it", imports(withoutTables).includes("random"), false);
  const said = [1, 2].flatMap(() => run("node", "node.mjs", inNode).trim().split(" "));
  is("different hashes of two starts in Node", new Set(said).size, 4);
}
