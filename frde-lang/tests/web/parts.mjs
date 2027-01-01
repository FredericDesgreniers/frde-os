// Chooses which parts of a program come first, by chance but always the same: parts.mjs program.wasm where
import { readFileSync, writeFileSync } from "node:fs";
const [, , program, to] = process.argv;
const [section] = WebAssembly.Module.customSections(new WebAssembly.Module(readFileSync(program)), "blocks");
const functions = Buffer.from(section).toString().trimEnd().split("\n").map((line) => parseInt(line));
let seed = 1;
const chance = () => (seed = Math.imul(seed ^ (seed >>> 15), 0x2c1b3c6d) + 0x9e3779b9 | 0, (seed >>> 0) / 2 ** 32);
for (const [name, ofFunctions, ofParts] of [["none", 0, 0], ["starts", 1, 0], ["few", 0.7, 0.3], ["half", 0.8, 0.6], ["most", 1, 0.95]]) {
  // WHY: a part that isn't worth it stays where it was, so only a whole function that is left out is sure to make a second file.
  const parts = (n) => Array.from({ length: n }, (_, b) => b).filter((b) => b === 0 || chance() < ofParts).join();
  writeFileSync(`${to}.${name}`, functions.map((n, i) => chance() < ofFunctions && !(name === "most" && i === functions.length - 1) ? `${i} ${parts(n)} -\n` : "").join(""));
}
