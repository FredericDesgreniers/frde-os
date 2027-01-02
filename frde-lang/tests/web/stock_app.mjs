// What an app shows of the database in its server: node stock_app.mjs <app made of Stock.frde> <folder>
import { spawn } from "node:child_process";
import path from "node:path";
import fs from "node:fs";

const [app, folder] = process.argv.slice(2);
let bad = 0;
const is = (what, yes, saw) => { if (!yes && ++bad) console.error(`${what}: ${saw}`); };
const home = path.join(folder, "home");
fs.mkdirSync(home, { recursive: true });
// WHY: what the database has to do takes as long as it takes, so each step waits until the page shows it.
async function run(steps) {
  const c = spawn(app, ["--script"], { env: { ...process.env, HOME: home, FRDE_DB: undefined } });
  const over = new Promise((done) => c.once("exit", done));
  let out = "", err = "";
  c.stdout.on("data", (d) => { out += d; });
  c.stderr.on("data", (d) => { err += d; });
  c.stdin.on("error", () => {});
  c.stdin.write("size 500 600 1\n");
  for (const [what, lines, shows] of steps) {
    c.stdin.write(lines.map((l) => `${l}\n`).join(""));
    const is_shown = () => shows.test(out.split("\n").slice(0, -1).at(-1) ?? "");
    for (const until = Date.now() + 15_000; !is_shown() && Date.now() < until && c.exitCode === null;) { c.stdin.write("wait 50\nsays\n"); await new Promise((r) => setTimeout(r, 100)); }
    is(what, is_shown(), `${out.split("\n").at(-2)} ${err.slice(0, 300)}`);
  }
  c.stdin.end();
  is("it ends well", await over === 0, err.slice(0, 300));
}
const [adds, one_more, one_less] = [(name) => ["press input", `write ${name}`, "key Enter"], ["press li button:last-child"], ["press li button"]];
await run([
  ["nothing is there at first", [], /0 pieces.*There is nothing in stock/], ["a new one", adds("Nails"), /1 pieces.*Nails/], ["one more", one_more, /2 pieces.*Before: 1/], ["and one more", one_more, /3 pieces.*Before: 2, 1/],
  ["one less", one_less, /2 pieces.*Before: 3, 2, 1/], ["one without a name", ["press input", "key Enter"], /Type a name first/],
]);
await run([["all of it is there again, and what was before", [], /2 pieces.*Before: 3, 2, 1/], ["and goes on", one_less, /1 pieces.*Before: 2, 3, 2, 1/], ["down to none", one_less, /0 pieces.*Before: 1, 2, 3, 2, 1/], ["but not below", one_less, /There is no Nails left/]]);
if (!bad) console.log("stock: an app remembers");
process.exit(bad ? 1 : 0);
