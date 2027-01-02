// Does the same in an app and in Chrome, and compares where everything is then and what it says: node app.mjs <app> <page.html> <name>
import { spawn, execFileSync } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";

const [app, page, name] = process.argv.slice(2);
const a_button = (says) => `[...document.querySelectorAll("button")].find((b) => b.textContent === ${JSON.stringify(says)})`;
const a_tag = (s) => `document.querySelector(${JSON.stringify(s)})`;
const todo = {
  look: [
    [1100, 900, "light"], ["press", a_button("Three")], ["scroll", 700, 500, 800], ["press", a_tag(".ui-field input")], ["write", "Ada, é"], ["key", "Backspace"], ["key", "ArrowLeft"], ["write", "!"],
    ["press", a_tag(".ui-slider"), 0.25], ["press", a_button("Go")],
  ],
  look_dark: [[420, 800, "dark"], ["scroll", 200, 400, 300]],
  data: [[1300, 800, "light"], ["press", a_tag(".data-fold:last-of-type > button")], ["scroll", 800, 500, 300],
    ["drag", a_tag(".data-edge"), 60, 5], ["key", "ArrowLeft"], ["drag", a_tag(".data-edge"), -900, 0], ["twice", a_tag(".data-edge")], ["drag", a_tag(".data-edge"), 40, 300]],
  data_narrow: [[700, 600, "dark"]],
};
const [[w, h, mode], ...steps] = todo[name];

const own = fs.mkdtempSync(path.join(os.tmpdir(), "frde-app-"));
const kinds = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css" };
const server = http.createServer((q, a) => {
  const f = path.join(path.dirname(page), path.basename(q.url));
  if (!fs.existsSync(f)) return a.writeHead(404).end();
  a.setHeader("Content-Type", kinds[path.extname(f)] ?? "text/plain").end(fs.readFileSync(f));
}).listen(0, "127.0.0.1");
await new Promise((f) => server.on("listening", f));
const chrome = spawn(process.env.CHROME ?? "google-chrome", ["--headless=new", `--user-data-dir=${own}`, "--no-first-run", "--disable-gpu", "--hide-scrollbars", "--force-prefers-reduced-motion", "--remote-debugging-port=0", "about:blank"], { stdio: "ignore", detached: true });
const end = (code) => {
  chrome.on("exit", () => { fs.rmSync(own, { recursive: true, force: true, maxRetries: 9, retryDelay: 100 }); process.exit(code); });
  process.kill(-chrome.pid, "SIGKILL");
};
setTimeout(() => { console.error("Chrome said nothing in 60 seconds"); end(1); }, 60_000).unref();
const sleep = (ms) => new Promise((f) => setTimeout(f, ms));
const port = path.join(own, "DevToolsActivePort");
while (!fs.existsSync(port) || !fs.readFileSync(port, "utf8").includes("\n")) await sleep(20);
const tab = (await (await fetch(`http://127.0.0.1:${fs.readFileSync(port, "utf8").split("\n")[0]}/json/list`)).json()).find((t) => t.type === "page");
const to = new WebSocket(tab.webSocketDebuggerUrl);
await new Promise((f) => (to.onopen = f));
const waits = new Map();
to.onmessage = (m) => { const { id, result, error } = JSON.parse(m.data); waits.get(id)?.(error ? Promise.reject(new Error(error.message)) : result); };
const ask = (method, params = {}) => new Promise((f) => { waits.set(waits.size + 1, f); to.send(JSON.stringify({ id: waits.size, method, params })); });
const value = async (expression) => (await ask("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true })).result.value;
const WHERE = `[...document.body.querySelectorAll("*")].flatMap((e) => {
  const s = getComputedStyle(e), b = e.getBoundingClientRect(), tag = e.tagName.toLowerCase();
  const isnt_a_box = s.display === "contents" || s.display.startsWith("table-row") || s.display === "table-header-group" || (s.display === "inline" && tag !== "svg") || (e.closest("svg") && tag !== "svg");
  return isnt_a_box || s.visibility === "hidden" || !e.checkVisibility() || tag === "script" ? [] : [[tag + " " + (e.getAttribute("class") ?? "").trim().replaceAll(" ", "."), b.x, b.y, b.width, b.height]];
})`;
const settles = `document.fonts.ready.then(() => new Promise((f) => setTimeout(() => requestAnimationFrame(() => requestAnimationFrame(f)), 400)))`;

await ask("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: 2, mobile: false });
await ask("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: mode }] });
await ask("Page.navigate", { url: `http://127.0.0.1:${server.address().port}/${path.basename(page)}` });
await sleep(300);
await value(settles);
const lines = [`size ${w} ${h} 2 ${mode}`, "mistakes", "wait 600"], wanted = [];
const look = async (after) => { lines.push("where", "says"); wanted.push([after, await value(WHERE), await value(`[...document.body.querySelectorAll("script")].forEach((s) => s.remove()), document.body.textContent.split(/\\s+/).filter(Boolean).join(" ")`)]); };
await look("at first");
for (const [what, ...with_] of steps) {
  const middle_of = (tag, part = 0.5) => value(`(() => { const b = ${tag}.getBoundingClientRect(); return [Math.round(b.x + b.width * ${part}), Math.round(b.y + b.height / 2)]; })()`);
  const mouse = (type, x, y, clickCount = 1) => ask("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount });
  if (what === "press" || what === "twice") {
    const [x, y] = await middle_of(...with_);
    await ask("Input.dispatchMouseEvent", { type: "mouseMoved", x, y, button: "none" });
    for (const n of what === "twice" ? [1, 2] : [1]) { await mouse("mousePressed", x, y, n); await mouse("mouseReleased", x, y, n); }
    lines.push(`${what} ${x} ${y}`);
  } else if (what === "drag") {
    const [x, y] = await middle_of(with_[0]), to = [x + with_[1], y + with_[2]];
    await ask("Input.dispatchMouseEvent", { type: "mouseMoved", x, y, button: "none" });
    await mouse("mousePressed", x, y); await mouse("mouseMoved", ...to); await value(settles); await mouse("mouseReleased", ...to);
    lines.push(`down ${x} ${y}`, `move ${to.join(" ")}`, `up ${to.join(" ")}`);
  } else if (what === "write") {
    await ask("Input.insertText", { text: with_[0] });
    lines.push(`write ${with_[0]}`);
  } else if (what === "key") {
    for (const type of ["keyDown", "keyUp"]) await ask("Input.dispatchKeyEvent", { type, key: with_[0], code: with_[0], windowsVirtualKeyCode: { Backspace: 8, ArrowLeft: 37 }[with_[0]] });
    lines.push(`key ${with_[0]}`);
  } else {
    const [x, y, by] = with_;
    await ask("Input.dispatchMouseEvent", { type: "mouseWheel", x, y, deltaX: 0, deltaY: by });
    lines.push(`scroll ${x} ${y} ${by}`);
  }
  await value(settles);
  lines.push("wait 600");
  await look(`after ${what} ${with_.join(" ")}`);
}

const run = (lines) => execFileSync(app, ["--script"], { input: lines.join("\n") + "\n", encoding: "utf8", timeout: 30_000, maxBuffer: 1 << 26, env: { ...process.env, HOME: own } }).trimEnd().split("\n");
const said = run(lines);
if (name === "data") {
  const sidebar = (said) => said.findLast((l) => l.includes("data-sidebar")), again = sidebar(run([...lines.slice(0, 2), "where"])), first = sidebar(said.slice(0, said.findIndex((l) => l.startsWith("says"))));
  if (again !== sidebar(said) || again === first) { console.error(`${name}: who comes back finds ${again}, was ${sidebar(said)}, and first ${first}`); end(1); }
}
let bad = 0, good = 0, now = [];
const is_wrong = (...why) => { if (bad++ < 12) console.error(...why); };
for (const line of said) {
  if (!line.startsWith("says")) { const p = line.split(" "); now.push([`${p[0]} ${p[1]}`, ...p.slice(2).map(Number)]); continue; }
  const [when, boxes, says] = wanted.shift();
  if (line.slice(5) !== says) is_wrong(`${name} ${when}: it says\n${line.slice(5)}\nand not\n${says}`);
  if (now.length !== boxes.length) is_wrong(`${name} ${when}: ${now.length} boxes and not ${boxes.length}`);
  boxes.forEach(([tag, ...at], i) => {
    const [my_tag, ...mine] = now[i] ?? ["nothing"];
    if (tag === my_tag && at.every((v, k) => Math.abs(v - mine[k]) <= 1)) good++;
    else is_wrong(`${name} ${when}: ${my_tag} is at ${mine} and not ${tag} at ${at.map((v) => Math.round(v * 10) / 10)}`);
  });
  now = [];
}
if (wanted.length) is_wrong(`${name}: the app stopped before ${wanted[0][0]}`);
if (!bad) console.log(`${name}: ${good} boxes are where Chrome has them`);
end(bad ? 1 : 0);
