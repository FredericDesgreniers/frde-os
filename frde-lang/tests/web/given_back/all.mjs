// Pages that still use what an app gave back, or do something else than in a browser: node all.mjs, in the folder of the language. It isn't part of `./do language`, because these aren't right yet.
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const here = import.meta.dirname, language = path.join(here, "../../.."), to = fs.mkdtempSync(path.join(os.tmpdir(), "given-back-"));
const font = fs.readFileSync(path.join(language, "libraries/web-ui/fonts/mono.ttf"), "base64");
const made = (file, name) => {
  const app = path.join(to, name);
  execFileSync(path.join(language, "do"), ["app", file, "-o", app], { stdio: ["ignore", "ignore", "inherit"] });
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
  loading: ["press .in,wait 5,press .fill,wait 5,press .off,wait 5", ""], until: ["press .put,wait 50,press .n,wait 5,says", "says gon51"], stale: ["press #k,press #h,press #x,wait 10,says", "ran 1"],
  level: ["press #n,press #asks,press #n,wait 6,press #asks,wait 20,press #asks,wait 6,press #asks,wait 20", ""],
};
let wrong = 0;
for (const [name, [does, says]] of Object.entries(ALL)) {
  const app = made(path.join(here, name === "level" ? "../level.frde" : `${name}.frde`), name);
  for (const mistakes of [[], ["mistakes"]]) {
    const r = spawnSync(app, ["--script"], { input: ["size 500 900 1", ...mistakes, ...does.split(",")].join("\n") + "\n", encoding: "utf8", timeout: 20_000 });
    const garbage = /[\0\ufffd]/.test(r.stdout);
    if (r.status !== 0 || garbage || !r.stdout.includes(says)) { wrong++; console.log(`${name}${mistakes.length ? " with `mistakes`" : ""}: ${r.status ?? r.signal} ${JSON.stringify((r.stdout + r.stderr).slice(-160))}`); }
  }
}
fs.rmSync(to, { recursive: true });
console.log(`${wrong} wrong`);
process.exit(wrong ? 1 : 0);
