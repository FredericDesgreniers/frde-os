// What we write ourselves may only use a name of JavaScript that `small.rs` knows, because it gives all others a shorter one.
import fs from "node:fs";

const here = new URL("../../src/js/", import.meta.url);
const known = new Set(["undefined", .../OF_THE_BROWSER[^"]*"([^"]*)"/.exec(fs.readFileSync(new URL("small.rs", here), "utf8"))[1].split(" ")]);
const globals = new Set(Object.getOwnPropertyNames(globalThis));
let wrong = 0;
for (const f of fs.readdirSync(here).filter((f) => f.endsWith(".js"))) {
  const code = fs.readFileSync(new URL(f, here), "utf8").replace(/^\s*\/\/.*$/gm, "").replace(/"(\\.|[^"\\])*"/g, "\"\"");
  for (const [, before, name] of code.matchAll(/(\.\s*)?(?<![\w$])([A-Za-z_$][\w$]*)/g)) {
    if (before || !globals.has(name) || known.has(name)) continue;
    console.log(`${f}: \`${name}\` belongs to JavaScript, so it has to be in the list of small.rs`);
    wrong++;
  }
}
process.exit(wrong ? 1 : 0);
