// What `signs.mjs` sees in a browser, in an app: node signs_app.mjs <app>
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

// The page brings no letters, and Linux has none of its own for everyone.
const app = process.argv[2], on_a_mac = path.join(path.dirname(app), "../Resources/page.css");
const style = fs.existsSync(path.dirname(on_a_mac)) ? on_a_mac : `${app}.css`;
fs.appendFileSync(style, `\n@font-face { font-family: own; src: url("data:font/ttf;base64,${fs.readFileSync("../assets/fonts/mono.ttf", "base64")}"); }\nbody { font-family: own; }\n`);

const steps = [
  ["press #open", "what isn't yet has a sign", ['<p id="name"><is-coming aria-hidden="true"></is-coming></p>', '<ul><is-coming aria-hidden="true" part=""></is-coming></ul>', "<h1>Here at once</h1>"], ["went-wrong"]],
  ["wait 200", "the answer", ['title="name 1">name 1</p>', "row 1 of 1", '<p id="own" aria-busy="true">', "2 1</p>"], ["is-coming"]],
  ["press #next", "what was pressed says so, and so does what will change", ['<p id="name" title="name 1" aria-busy="true">name 1', '<ul aria-busy="true"><li>row 0 of 1', '<button id="next" aria-busy="true">', '<div id="around" title="name 1"><i>', '<input id="empty" title="name 1" aria-busy="true">'], ["is-coming", "<main aria-busy"]],
  ["press #more", "both that were pressed", ['<button id="next" aria-busy="true">', '<button id="more" aria-busy="true">'], ["is-coming"]],
  ["wait 400", "the next", ["name 3</p>", "row 1 of 3", '<p id="own" aria-busy="true">', '<button id="next">', '<button id="more">', "<ul><li>"], ["is-coming"]],
  ["press #go", "a button whose action runs", ['<button id="go" aria-busy="true">'], []],
  ["wait 200", "until it's done", ['<button id="go">'], []],
  ["press #fail", "waits", ["is-coming"], ["went-wrong"]],
  ["wait 100", "says why, once", ['<went-wrong role="alert">try 1 went wrong <button type="button">Try again</button></went-wrong>', "<went-wrong>–</went-wrong>"], ["is-coming"]],
  ["press went-wrong button", "tries again", ['<button type="button" aria-busy="true">Try again', "try 1 went wrong"], []],
  ["wait 100", "in vain", ["try 2 went wrong", "–</went-wrong>"], ["try 1", "is-coming"]],
  ["press went-wrong button", "once more", ["try 2 went wrong"], []],
  ["wait 100", "and then it's right", ["<p>1</p><ul><li>right</li></ul>"], ["went-wrong", "aria-busy", "is-coming"]],
];
const input = ["size 900 800 1", ...steps.flatMap(([does]) => [does, "html"])].join("\n") + "\n";
const said = execFileSync(app, ["--script"], { input, encoding: "utf8", timeout: 30_000, stdio: ["pipe", "pipe", "ignore"] }).trimEnd().split("\n");
let bad = said.length === steps.length ? 0 : console.error(`${said.length} answers to ${steps.length} steps`) ?? 1;
steps.forEach(([does, what, has, hasnt], i) => {
  const now = said[i] ?? "";
  const wrong = [...has.filter((s) => !now.includes(s)).map((s) => `no ${s}`), ...hasnt.filter((s) => now.includes(s)).map((s) => `still ${s}`)];
  if (wrong.length && ++bad) console.error(`${what} (${does}): ${wrong.join(", ")} in\n${now}`);
});
if (!bad) console.log("signs: an app shows what waits and what went wrong");
process.exit(bad ? 1 : 0);
