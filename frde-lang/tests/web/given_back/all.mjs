// Pages that go on using what they could have lost: node all.mjs, in the folder of the language. Each has to do the same as in a browser.
import { execFile, spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { promisify } from "node:util";

const here = import.meta.dirname, language = path.join(here, "../../.."), to = fs.mkdtempSync(path.join(os.tmpdir(), "given-back-"));
const font = fs.readFileSync(path.join(language, "libraries/web-ui/fonts/mono.ttf"), "base64");
const made = async (file, name) => {
  const app = path.join(to, name);
  await promisify(execFile)(path.join(language, "do"), ["app", file, "-o", app]);
  const [program, style] = process.platform === "darwin" ? [`${app}.app/Contents/MacOS/${name}`, `${app}.app/Contents/Resources/page.css`] : [app, `${app}.css`];
  fs.appendFileSync(style, `\n@font-face { font-family: own; src: url("data:font/ttf;base64,${font}"); }\nbody { font-family: own; }\n`);
  return program;
};
// What is done in each, and what it has to say then.
const ALL = {
  rc: ["press .put,wait 60", 'has Some("a text of the first task")'], mixed: ["press .put,wait 60", 'has Some("a text of the first task") None'],
  from_mut: ["press .put,wait 60", 'has Some("a text of the first task")'], thread: ["press .put,wait 60", 'has Some("a text of the first task")'],
  action: ["press .give,wait 5,press .run,wait 5,wait 5,press .see", 'has ["a text"]'], children: ["press .give,wait 5,press .off,wait 5,wait 5,press .see", 'has ["a text"]'],
  failed: ["wait 10,press .again,wait 10,press .again,wait 10", 'has ["a text", "a text", "a text"]'], guess: ["press .put,wait 1,press .keep,wait 40,press .see", "has a text that is guessed"],
  address: ["press .put,wait 5,press .go,wait 5", ""], event: ["press .in,key a,wait 5", ""], drop: ["press .put,wait 5,press .see", ""], drop_task: ["press .put,wait 60", ""],
  assigned: ["press .put,wait 5,press .see", "6 are at a place of their own"], on_gone: ["press .off,wait 5,press .see", "has a text of a part that went"], on_gone_makes: ["press .off,wait 5,press .see", 'has ["a text"]'],
  loading: ["press .in,wait 5,press .fill,wait 5,press .off,wait 5", ""], until: ["press .put,wait 50,press .n,wait 5,says", "says gon51"], stale: ["wait 30,press #k,press #h,press #x,wait 10,says", "ran 1"],
  first_value: ["press .put,wait 5,press .see", "has a first text"], channel: ["press .put,wait 5,press .see", 'has Some("a text that is sent")'], once: ["press .put,wait 5,press .see", 'has Some("a text that came first")'],
  guard: ["press .give,wait 2,press .hold,wait 20,press .clear,wait 5,press .see", 'has ["a text given later"]'], compares: ["press .n,wait 5,press .n,wait 5,press .n,wait 5,press .see", 'has Some("a text that was compared")'],
  from_a_thread: ["press .put,wait 5,press .see", 'has Some("a text that a thread reads")'], leaked: ["press .put,wait 5,wait 5,press .see", 'has ["a text that is leaked"]'], dyn_drop: ["press .put,wait 5", ""],
  level: ["press #n,press #asks,press #n,wait 6,press #asks,wait 20,press #asks,wait 6,press #asks,wait 20", ""],
};
const run = (app, lines) => new Promise((done) => {
  const c = spawn(app, ["--script"], { timeout: 20_000 });
  let out = "", err = "";
  c.stdout.setEncoding("utf8").on("data", (d) => { out += d; });
  c.stderr.setEncoding("utf8").on("data", (d) => { err += d; });
  c.stdin.on("error", () => {});
  c.on("close", (code, signal) => done({ out, err, how: code ?? signal }));
  c.stdin.end(lines.join("\n") + "\n");
});
let wrong = 0;
const left = Object.entries(ALL);
await Promise.all([1, 2, 3].map(async () => {
  while (left.length) {
    const [name, [does, says]] = left.shift();
    const app = await made(path.join(here, name === "level" ? "../level.frde" : `${name}.frde`), name);
    for (const mistakes of [[], ["mistakes"]]) {
      const { out, err, how } = await run(app, ["size 500 900 1", ...mistakes, ...does.split(",")]);
      const garbage = /[\0\ufffd]/.test(out);
      if (how !== 0 || garbage || !out.includes(says)) { wrong++; console.error(`${name}${mistakes.length ? " with `mistakes`" : ""}: ${how} ${JSON.stringify((out + err).slice(-160))}`); }
    }
  }
}));
fs.rmSync(to, { recursive: true });
if (!wrong) console.log("nobody lost what they still use");
process.exit(wrong ? 1 : 0);
