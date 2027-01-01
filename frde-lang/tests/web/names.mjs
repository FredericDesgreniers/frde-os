// What we write ourselves may only use a name of JavaScript that `small.frde` knows, because it gives all others a shorter one.
import fs from "node:fs";

const here = new URL("../../src/js/", import.meta.url);
const known = new Set(["undefined", .../OF_THE_BROWSER[^"]*"([^"]*)"/.exec(fs.readFileSync(new URL("small.frde", here), "utf8"))[1].split(" ")]);
const globals = new Set(Object.getOwnPropertyNames(globalThis));
let wrong = 0;
for (const f of fs.readdirSync(here).filter((f) => f.endsWith(".js"))) {
  const code = fs.readFileSync(new URL(f, here), "utf8").replace(/^\s*\/\/.*$/gm, "").replace(/"(\\.|[^"\\])*"/g, "\"\"");
  for (const [, before, name] of code.matchAll(/(\.\s*)?(?<![\w$])([A-Za-z_$][\w$]*)/g)) {
    if (before || !globals.has(name) || known.has(name)) continue;
    console.log(`${f}: \`${name}\` belongs to JavaScript, so it has to be in the list of small.frde`);
    wrong++;
  }
  // `{ a }` would be `{ e }` after that, which is another part. So a part is always written out, as `{ a: a }`.
  const open = [];
  let last = "";
  for (const { 0: word } of code.matchAll(/[\w$]+|=>|\S/g)) {
    const [in_an_object, begins] = open.at(-1) ?? [];
    if (in_an_object && (word === "," || word === "}") && begins && /^[A-Za-z_$]/.test(last)) { console.log(`${f}: \`{ ${last} }\` has to be \`{ ${last}: .. }\``); wrong++; }
    if ("([{".includes(word)) open.push([word === "{" && /^([(,=:[?]|return|const|let)$/.test(last), true]);
    else if (")]}".includes(word)) { open.pop(); if (open.length) open.at(-1)[1] = false; }
    else if (open.length) open.at(-1)[1] = word === "," || (open.at(-1)[1] && (last === "{" || last === ",") && /^[A-Za-z_$]/.test(word));
    last = word;
  }
}
process.exit(wrong ? 1 : 0);
