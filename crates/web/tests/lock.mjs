// Locks a machine in Chrome and opens it again, with a passkey that Chrome plays: lock.mjs folder, with what the website has in it.
// The page, the disk and the encryption are real. It looks at the browser's files itself, because a lock that only asks nicely
// would pass any other test.
import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";

const site = process.argv[2], WORD = "xyzzy-plum-9341";
const TYPES = { html: "text/html", js: "text/javascript", bin: "application/wasm" };
const server = http.createServer((q, a) => {
  const { pathname } = new URL(q.url, "http://localhost"), file = path.join(site, path.basename(pathname === "/os" ? "index.html" : pathname));
  if (pathname === "/blank") return a.setHeader("Content-Type", "text/html"), a.end("<p>blank</p>");
  if (q.method !== "GET" || !fs.existsSync(file) || pathname === "/") return (a.statusCode = 404), a.end();
  a.setHeader("Content-Type", TYPES[path.extname(file).slice(1)]);
  a.end(fs.readFileSync(file));
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const HERE = `http://localhost:${server.address().port}`;

const folder = fs.mkdtempSync(path.join(os.tmpdir(), "fos-lock-"));
const args = ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${folder}`, "--no-first-run", "--no-default-browser-check", "--disable-background-networking", "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE localhost", "about:blank"];
const chrome = spawn(process.env.CHROME ?? "google-chrome", args, { stdio: ["ignore", "ignore", "pipe"], detached: true });
let noise = "", done = false, awaited = "Chrome", part = "the start";

function over(wrong) {
  if (done) return;
  done = true;
  if (wrong) console.error(`During ${part}: ${wrong}`);
  const end = () => {
    fs.rmSync(folder, { recursive: true, force: true, maxRetries: 9, retryDelay: 100 });
    process.exit(wrong ? 1 : 0);
  };
  if (!chrome.pid || chrome.exitCode !== null) return end();
  chrome.on("exit", end);
  process.kill(-chrome.pid, "SIGKILL");
}
process.on("unhandledRejection", (e) => over(e.stack ?? e));
chrome.on("error", (e) => over(`Chrome has to be there to try the lock, as google-chrome or what CHROME says: ${e.message}`));
chrome.on("exit", () => over(`Chrome ended.\n${noise}`));
const debug = await new Promise((r) => chrome.stderr.on("data", (d) => {
  noise = (noise + d).slice(-4000);
  const found = noise.match(/ws:\/\/[^/]+/);
  if (found) r(found[0].replace("ws:", "http:"));
}));
/** Ends the test, and never goes on after that. */
const fail = (why) => (over(why), new Promise(() => {}));
const pause = (ms) => new Promise((r) => setTimeout(r, ms));

const PAGE = `
  const text = (one) => one.ariaLabel ?? one.textContent;
  const shown = () => [...document.querySelectorAll("#words > *")].map(text).join("\\n");
  const off = () => document.querySelector("#off").hidden ? "" : document.querySelector("#below p").textContent;
  const sheet = () => document.querySelector("#lock").open ? document.querySelector("#lock").innerText : "";
  const type = (line) => [...line, "Enter"].forEach((key) => document.querySelector("#typed").dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true })));
  const press = (label) => {
    const one = [...document.querySelectorAll("#off button, dialog[open] button")].find((b) => !b.hidden && !b.disabled && b.textContent === label && b.checkVisibility());
    one?.click();
    return !!one;
  };
`;
class Tab {
  static async open(url = "about:blank") {
    const { id, webSocketDebuggerUrl } = await (await fetch(`${debug}/json/new?about:blank`, { method: "PUT" })).json();
    const t = Object.assign(new Tab(), { id, count: 0, waiting: new Map(), socket: new WebSocket(webSocketDebuggerUrl) });
    await new Promise((r) => (t.socket.onopen = r));
    t.socket.onmessage = ({ data }) => {
      const { id, method, params, result, error } = JSON.parse(data);
      if (id) t.waiting.get(id)(error ? fail(error.message) : result);
      else if (method === "Runtime.exceptionThrown") over(`the page failed: ${params.exceptionDetails.exception?.description}`);
      // "Erase this machine and everything on it?"
      else if (method === "Page.javascriptDialogOpening") t.does("Page.handleJavaScriptDialog", { accept: true });
    };
    for (const part of ["Runtime", "Page", "WebAuthn"]) await t.does(`${part}.enable`);
    if (url !== "about:blank") await t.go(url);
    return t;
  }
  does(method, params = {}) {
    return new Promise((r) => {
      this.waiting.set(++this.count, r);
      this.socket.send(JSON.stringify({ id: this.count, method, params }));
    });
  }
  async run(expression) {
    const { result, exceptionDetails: wrong } = await this.does("Runtime.evaluate", { expression: `(async () => { ${PAGE} return (${expression}); })()`, returnByValue: true, awaitPromise: true, userGesture: true });
    if (wrong) return fail(`${expression}: ${wrong.exception?.description}`);
    return result.value;
  }
  async until(expression) {
    awaited = expression;
    for (const end = Date.now() + 40_000; !(await this.run(expression));) {
      if (Date.now() > end) return fail(`waited for ${expression}\nThe page: ${await this.run(`[location.pathname, off(), sheet(), shown()].join(" | ")`)}`);
      await pause(40);
    }
  }
  async go(url) {
    await this.does("Page.navigate", { url: HERE + url });
    await this.until(`location.pathname === ${JSON.stringify(url)} && document.readyState === "complete"`);
  }
  /** The machine is on the screen. */
  ready = () => this.until(`!off() && shown().length > 20`);
  press = (label) => this.until(`press(${JSON.stringify(label)})`);
  async shows(name, word) {
    await this.run(`type(${JSON.stringify(`/show ${name}`)})`);
    await this.until(`shown().includes(${JSON.stringify(word)})`);
  }
  async writes(name, word) {
    await this.run(`type(${JSON.stringify(`/write ${name} ${word}`)})`);
    await this.shows(name, word);
  }
  device = async (hasPrf = true) => (await this.does("WebAuthn.addVirtualAuthenticator", { options: {
    protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true, hasPrf,
  } })).authenticatorId;
  async lock() {
    await this.run(`type("/lock")`);
    await this.press("Make a passkey");
    await this.press("Use it and lock");
    await this.until(`sheet().includes("The next time you open this page")`);
    await this.press("Close");
  }
  async close() {
    this.socket.close();
    await fetch(`${debug}/json/close/${this.id}`);
  }
}
/** The files that the browser keeps for the page, and which of them this word is in. */
const files = (tab) => tab.run(`await (async () => {
  const all = {}, word = new TextEncoder().encode(${JSON.stringify(WORD)});
  for await (const [name, handle] of (await navigator.storage.getDirectory()).entries()) {
    const b = new Uint8Array(await (await handle.getFile()).arrayBuffer());
    let has = false;
    for (let i = b.indexOf(word[0]); i >= 0 && !has; i = b.indexOf(word[0], i + 1)) has = word.every((c, k) => b[i + k] === c);
    all[name] = has;
  }
  return JSON.stringify(Object.fromEntries(Object.entries(all).sort()));
})()`);
async function has(tab, wanted) {
  // Once its worker is gone, the browser needs a moment to let go of them.
  for (let i = 0; i < 100; i++, await pause(50)) if (await files(tab) === JSON.stringify(wanted)) return;
  return fail(`the files are ${await files(tab)} instead of ${JSON.stringify(wanted)}`);
}
/** Changes a file as someone would who can write to the disk. */
const spoil = (tab, name, how) => tab.run(`await (async () => {
  const handle = await (await navigator.storage.getDirectory()).getFileHandle(${JSON.stringify(name)}, { create: true });
  const b = new Uint8Array(await (await handle.getFile()).arrayBuffer()), w = await handle.createWritable();
  await w.write((${how})(b));
  await w.close();
})()`);
const LOCKED = { "frde_os.lock": false, "frde_os.sealed": false }, OPEN = { "frde_os.disk": true };
const asks = `off() === "This machine is locked."`;

setTimeout(() => over(`Chrome wasn't done after 4 minutes. It waited for ${awaited}`), 240_000).unref();

part = "locking";
const a = await Tab.open("/os");
await a.ready();
await a.writes("note.txt", WORD);
await has(a, OPEN);
const useless = await a.device(false);
await a.run(`type("/lock")`);
await a.press("Make a passkey");
await a.until(`sheet().includes("not lock a disk")`);
await a.press("Cancel");
await a.does("WebAuthn.removeVirtualAuthenticator", { authenticatorId: useless });
await has(a, OPEN);
await a.device();
await a.lock();
await has(a, LOCKED);
await a.writes("later.txt", `${WORD}-later`);
await has(a, LOCKED);
await a.run(`type("/lock")`);
await a.until(`sheet().startsWith("This machine is locked")`);
await a.press("Close");

part = "another tab, which gets the key from the first one";
const b = await Tab.open("/os");
await b.ready();
await b.shows("note.txt", WORD);
await a.go("/blank");
await b.writes("third.txt", `${WORD}-third`);
await b.go("/blank");
await has(b, LOCKED);

part = "opening it again";
await a.go("/os");
await a.until(asks);
if (await a.run(`shown()`)) await fail("the page shows something of a locked machine");
await a.run(`type("/write no.txt no")`);
// It can be opened in any tab, and then it's open in all.
await b.go("/os");
await b.until(asks);
await b.device();
await b.press("Unlock");
await b.until(`off().startsWith("That didn't work")`);
await a.press("Unlock");
await a.ready();
await b.ready();
for (const [name, more] of [["note.txt", ""], ["later.txt", "-later"], ["third.txt", "-third"]]) await a.shows(name, WORD + more);
await b.close();

part = "a damaged disk";
await a.go("/blank");
await has(a, LOCKED);
// All that was written to the first of the two mirrors, but for its layout. The log has the other one.
await spoil(a, "frde_os.sealed", `(b) => { for (let i = 66 * 4136 + 99; i < b.length / 2; i += 4136) if (b[i]) b[i] ^= 1; return b; }`);
await a.go("/os");
await a.until(asks);
await a.press("Unlock");
await a.ready();
await a.shows("third.txt", `${WORD}-third`);

part = "a start after locking was stopped at the end";
await a.go("/blank");
await has(a, LOCKED);
await spoil(a, "frde_os.disk", `() => new TextEncoder().encode(${JSON.stringify(WORD)})`);
await has(a, { "frde_os.disk": true, ...LOCKED });
await a.go("/os");
await a.until(asks);
await a.press("Unlock");
await a.ready();
await has(a, LOCKED);
await a.shows("note.txt", WORD);

part = "a lock that is damaged";
await a.go("/blank");
await spoil(a, "frde_os.lock", `(b) => b.subarray(0, 99)`);
await a.go("/os");
await a.until(`off().includes("is damaged")`);
await has(a, LOCKED);

part = "starting over";
await a.press("Start over");
await a.ready();
await a.writes("note.txt", WORD);
await has(a, OPEN);

part = "a start after locking was stopped halfway";
await a.go("/blank");
await spoil(a, "frde_os.sealed", `() => new Uint8Array(9000).fill(7)`);
await spoil(a, "frde_os.lock", `() => new TextEncoder().encode('{"id":[1,2')`);
await a.go("/os");
await a.ready();
await a.shows("note.txt", WORD);
await has(a, OPEN);

part = "locking from a tab without the machine";
const c = await Tab.open("/os");
await c.ready();
await c.device();
await c.lock();
await has(c, LOCKED);
await a.writes("last.txt", `${WORD}-last`);
await a.go("/blank");
await c.shows("last.txt", `${WORD}-last`);
await c.go("/blank");
await c.go("/os");
await c.until(asks);
await c.press("Unlock");
await c.ready();
await c.shows("last.txt", `${WORD}-last`);
over();
