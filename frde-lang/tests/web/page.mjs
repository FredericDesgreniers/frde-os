// Opens a page that frde made in Chrome, runs a test in it, and says what came of it: node page.mjs <page.html or page.server.js> <test.mjs> [<width>,<height>]
import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { serve } from "../../serve.mjs";

const [page, test, size = "780,580"] = process.argv.slice(2);
const folder = path.dirname(page);
fs.accessSync(page);
const kinds = { ".html": "text/html", ".js": "text/javascript", ".mjs": "text/javascript", ".css": "text/css" };
const own = fs.mkdtempSync(path.join(os.tmpdir(), "frde-chrome-"));
const start = `const wide = (await (await fetch("/size")).text()).split(",")[0];
if (parent === window && innerWidth !== Number(wide)) await fetch("/said", { method: "POST", body: "the window is " + innerWidth + " wide and not " + wide });
import test from "/${path.basename(test)}";
const is_taken_over = async () => { while (globalThis.$f && !$f.over) await new Promise((f) => setTimeout(f, 1)); };
const said = await Promise.race([wrong, (test.at_once ? test() : is_taken_over().then(test))]).then(() => "well", (e) => String(e?.stack ?? e));
fetch("/said", { method: "POST", body: said });`;
const listen = `<script>var wrong = new Promise((_, no) => { const say = (e) => globalThis.may_panic || no(e); addEventListener("error", (e) => say(e.error ?? e.message)); console.error = say; })</script>`;
let chrome;
// WHY: what a script sends isn't what a browser does when someone presses a key, as nothing else runs between its handlers.
async function press(key, code) {
  const [port] = fs.readFileSync(path.join(own, "DevToolsActivePort"), "utf8").split("\n");
  const page = (await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()).find((t) => t.type === "page");
  const to = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((f) => (to.onopen = f));
  for (const [id, type] of ["keyDown", "keyUp"].entries()) {
    const done = new Promise((f) => (to.onmessage = f));
    to.send(JSON.stringify({ id, method: "Input.dispatchKeyEvent", params: { type, key, code: key, windowsVirtualKeyCode: code } }));
    await done;
  }
  to.close();
}
const own_files = (q, a) => {
  if (q.url === "/down") return press("ArrowDown", 40).then(() => a.end(), (e) => over(String(e))), true;
  if (q.url === "/size") return a.end(size), true;
  if (q.url === "/said") {
    let all = "";
    q.on("data", (p) => (all += p)).on("end", () => { a.end(); over(all); });
    return true;
  }
  const name = path.basename(q.url);
  const text = name === "start.mjs" ? start : name === path.basename(test) ? fs.readFileSync(test) : ["run.js", "words.js", "live.js", "page.js", "cross.js", "names.js", "over.js", "asks.js", "server.js", "small.frde"].includes(name) ? fs.readFileSync(new URL(`../../src/js/${name}`, import.meta.url)) : null;
  if (text === null) return false;
  a.setHeader("content-type", "text/javascript").end(text);
  return true;
};
const open = (server) => {
  const args = ["--headless=new", `--user-data-dir=${own}`, "--no-first-run", "--disable-background-networking", "--disable-gpu", "--remote-debugging-port=0", `--window-size=${size}`];
  chrome = spawn(process.env.CHROME ?? "google-chrome", [...args, `http://127.0.0.1:${server.address().port}/${page.endsWith(".html") ? path.basename(page) : ""}`], { stdio: "ignore", detached: true });
  chrome.on("error", (e) => over(`Chrome has to be there, as google-chrome or what CHROME says: ${e.message}`));
  setTimeout(() => over("Chrome said nothing in 60 seconds"), 60_000).unref();
};
if (page.endsWith(".server.js")) {
  // WHY: the test has to be there from the first part of the page on, and see it before all of it has come.
  let go;
  const may_go = new Promise((f) => (go = f));
  const script = page.replace(/server\.js$/, "js");
  const waits = fs.readFileSync(test, "utf8").includes('fetch("/go")');
  const with_test = (q, a) => {
    if (own_files(q, a)) return true;
    if (q.url === "/go") return go(), a.end();
    if (waits && q.url === `/${path.basename(script)}`) return may_go.then(() => a.setHeader("content-type", "text/javascript").end(fs.readFileSync(script)));
    if (path.extname(q.url)) return null;
    // Styles in a test can name any address, and each would make a page of its own.
    if (q.url !== "/" && !q.url.startsWith("/_call/")) return a.writeHead(404).end();
    const write = a.write.bind(a);
    let is_first = true;
    a.write = (p) => {
      if (!is_first) return write(p);
      is_first = false;
      return write(Buffer.from(p).toString().replace("<body>", `$&${listen}`) + `<script type="module" async src="/start.mjs"></script>`);
    };
    return null;
  };
  open(await serve(page, 0, { also: with_test }));
} else {
  const server = http.createServer((q, a) => {
    if (own_files(q, a)) return;
    const file = path.join(folder, path.basename(q.url));
    if (!fs.existsSync(file)) return a.writeHead(404).end();
    a.setHeader("Content-Type", kinds[path.extname(file)] ?? "text/plain");
    if (file !== page) return a.end(fs.readFileSync(file));
    a.end(fs.readFileSync(file, "utf8").replace("<body>", `$&${listen}`) + `<script type="module" src="/start.mjs"></script>`);
  }).listen(0, "127.0.0.1", () => open(server));
}
let is_over = false;
function over(said) {
  if (is_over) return;
  is_over = true;
  if (said !== "well") console.error(said);
  const end = () => { fs.rmSync(own, { recursive: true, force: true, maxRetries: 9, retryDelay: 100 }); process.exit(said === "well" ? 0 : 1); };
  if (!chrome?.pid) return end();
  chrome.on("exit", end);
  process.kill(-chrome.pid, "SIGKILL");
}
