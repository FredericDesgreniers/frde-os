// Locks a machine in Chrome and opens it again, with a passkey that Chrome plays: lock.mjs folder, with what the website has in it.
// The page, the disk and the encryption are real. It looks at the browser's files itself, because a lock that only asks nicely
// would pass any other test.
import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";

// Chrome only asks for a passkey in one tab at a time, so each of these gets a Chrome of its own. Without a name, all of them run.
const PARTS = ["uses", "asks_first", "twice", "moves", "stop", "fail", "lie"], [, me, site, only] = process.argv;
if (!only) {
  const run = (part) => new Promise((r) => {
    const child = spawn(process.execPath, [me, site, part], { stdio: ["ignore", "inherit", "inherit"] });
    child.on("exit", (code) => r(code === 0));
  });
  process.exit((await Promise.all(PARTS.map(run))).every(Boolean) ? 0 : 1);
}
const WORD = "xyzzy-plum-9341";
/** Comes before `worker.js`. Told to, it breaks one of the things that locking does to files: the one after `left` others. */
const TROUBLE = `{
  // "stop": the power goes, so nothing works from there on. "fail": only this one doesn't. "lie": it writes something else, and says that it worked.
  let left = Infinity, how, dead = false;
  const its = new WeakSet(), said = new BroadcastChannel("trouble"), tell = postMessage;
  said.onmessage = ({ data }) => {
    if (data.how) ({ left, how } = data);
    // As when the machine asks for something.
    if (data.carry) carry({ id: 1, method: "GET", headers: [], body: "", ...data.carry });
    // Files that the tab with the machine wants to open from now on wait, and go on one by one.
    if (data.hold && held) waiting = [];
    if (data.next) waiting?.shift()?.();
    if (data.rest) waiting?.splice(0).forEach((go) => go()), waiting = undefined;
  };
  let waiting;
  function next(name, f, args) {
    if (dead) throw new Error("The power is off");
    if (left-- > 0) return f(...args);
    left = Infinity;
    said.postMessage({ hit: name });
    dead = how === "stop";
    if (how !== "lie") throw new Error("This " + name + " was made to fail");
    if (name !== "write") return f(...args);
    const other = args[0].slice();
    other[other.length >> 1] ^= 1;
    return f(other, ...args.slice(1));
  }
  const wrap = (type, name, counts) => {
    const real = type.prototype[name];
    type.prototype[name] = function (...args) {
      const f = (...args) => real.apply(this, args);
      if (counts(this)) return next(name, f, args);
      if (dead) throw new Error("The power is off");
      return f(...args);
    };
  };
  const open = FileSystemFileHandle.prototype.createSyncAccessHandle;
  FileSystemFileHandle.prototype.createSyncAccessHandle = async function () {
    if (waiting) await new Promise((r) => (waiting.push(r), said.postMessage({ hit: "wait " + waiting.length })));
    const armed = left < Infinity, one = await (armed ? next("open", () => open.call(this), []) : open.call(this));
    if (armed) its.add(one);
    return one;
  };
  for (const name of ["write", "truncate", "flush", "close"]) wrap(FileSystemSyncAccessHandle, name, (one) => its.has(one));
  wrap(FileSystemDirectoryHandle, "removeEntry", () => left < Infinity);
  // It's over once the person hears how it went.
  self.postMessage = (what, ...more) => {
    if (what?.lockUp) left = Infinity;
    if (what?.disk) said.postMessage({ took: true });
    tell.call(self, what, ...more);
  };
}
`;
let missing = false;
const TYPES = { html: "text/html", js: "text/javascript", bin: "application/wasm" };
const serve = (q, a) => {
  const { pathname } = new URL(q.url, "http://localhost"), file = path.join(site, path.basename(pathname === "/os" ? "index.html" : pathname));
  // What a browser may keep. A long answer, so that it gets a file of its own.
  if (pathname.startsWith("/keep/")) return a.setHeader("Cache-Control", "private, max-age=9999"), a.end(`${pathname.slice(6)} `.repeat(3000));
  if (pathname === "/blank") return a.setHeader("Content-Type", "text/html"), a.end("<p>blank</p>");
  if (missing && pathname === "/os/vault.bin") return (a.statusCode = 503), a.end();
  if (q.method !== "GET" || !fs.existsSync(file) || pathname === "/") return (a.statusCode = 404), a.end();
  a.setHeader("Content-Type", TYPES[path.extname(file).slice(1)]);
  a.end(pathname === "/os/worker.js" ? TROUBLE + fs.readFileSync(file, "utf8") : fs.readFileSync(file));
};
const server = http.createServer(serve);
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
  async answers(label) {
    await this.until(`shown().includes("Keep this just for you")`);
    await this.run(`(() => {
      const one = [...document.querySelectorAll("#words button")].find((b) => text(b) === ${JSON.stringify(label)});
      one.click();
      return !!one;
    })()`);
  }
  async close() {
    this.socket.close();
    await fetch(`${debug}/json/close/${this.id}`);
  }
}
/** The files that the browser keeps for the page: whether this word is in them, and if not, what the head says that the key is behind. */
const files = (tab) => tab.run(`await (async () => {
  const all = {}, word = new TextEncoder().encode(${JSON.stringify(WORD)});
  for await (const [name, handle] of (await navigator.storage.getDirectory()).entries()) {
    const written_while_read = (e) => { if (e.name !== "NotReadableError") throw e; };
    const read = await (await handle.getFile()).arrayBuffer().catch(written_while_read);
    if (!read) { all[name] = "changing"; continue; }
    const b = new Uint8Array(read);
    let has = false;
    for (let i = b.indexOf(word[0]); i >= 0 && !has; i = b.indexOf(word[0], i + 1)) has = word.every((c, k) => b[i + k] === c);
    all[name] = has ? "readable" : b[136] || b[137] ? "locked" : "open";
  }
  return JSON.stringify(Object.fromEntries(Object.entries(all).sort()));
})().catch((e) => {
  if (e.name === "NotReadableError") return "written to while they were read";
  throw e;
})`);
async function has(tab, wanted) {
  // Once its worker is gone, the browser needs a moment to let go of them.
  for (let i = 0; i < 100; i++, await pause(50)) if (await files(tab) === JSON.stringify(wanted)) return;
  return fail(`the files are ${await files(tab)} instead of ${JSON.stringify(wanted)}`);
}
/** Changes a file as someone would who can write to the disk. */
const spoil = (tab, name, how) => tab.run(`await (async () => {
  const handle = await (await navigator.storage.getDirectory()).getFileHandle(${JSON.stringify(name)}, { create: true });
  const b = new Uint8Array(await (await handle.getFile()).arrayBuffer()), w = await handle.createWritable();
  await w.write(await (${how})(b));
  await w.close();
})()`);
/** Changes the heads of a disk, and makes the hashes right again. */
const behead = (how) => `async (b) => {
  for (const at of [0, 4096]) {
    const head = b.subarray(at, at + 4096);
    (${how})(head);
    head.set(new Uint8Array(await crypto.subtle.digest("SHA-256", head.subarray(32))));
  }
  return b;
}`;
const locked = (n) => ({ [`frde_os.${n}`]: "locked" }), open = (n) => ({ [`frde_os.${n}`]: "open" });
/** Someone else's file, which stays. It also shows that words are found. */
const OTHER = { "other.txt": "readable" };
const asks = `off() === "This machine is locked."`;

setTimeout(() => over(`Chrome wasn't done after 4 minutes. It waited for ${awaited}`), 240_000).unref();

if (only === "uses") {
part = "a new machine";
const a = await Tab.open("/blank");
await spoil(a, "other.txt", `() => new TextEncoder().encode(${JSON.stringify(WORD)})`);
// As an earlier version left it.
await spoil(a, "frde_os.disk", `() => new TextEncoder().encode(${JSON.stringify(WORD)})`);
await a.go("/os");
await a.ready();
await a.writes("note.txt", WORD);
await has(a, { ...open(1), ...OTHER });

part = "what the browser keeps besides the disk";
const kept = (word) => fs.readdirSync(folder, { recursive: true, withFileTypes: true }).filter((f) => f.isFile()).some((f) => {
  try {
    return fs.readFileSync(path.join(f.parentPath, f.name)).includes(`${word} ${word}`);
  } catch { return false; } // It's gone already.
});
await a.run(`(window.trouble = new BroadcastChannel("trouble"), trouble.postMessage({ carry: { url: "/keep/machine-9341" } }), 0)`);
await pause(300);
// The browser's own request shows that this finds what is kept, and that it had the time.
await a.run(`await fetch("/keep/plain-9341").then((r) => r.text()), 0`);
for (let i = 0; !kept("plain-9341"); i++, await pause(100)) if (i > 100) await fail("the browser kept nothing at all");
if (kept("machine-9341")) await fail("the browser kept what the machine asked for");
// It writes down what a tab was called.
if (await a.run(`document.title.includes("note.txt")`)) await fail("the tab says what is on the screen");

part = "locking";
const useless = await a.device(false);
await a.run(`type("/lock")`);
await a.press("Make a passkey");
await a.until(`sheet().includes("not lock a disk")`);
await a.press("Cancel");
await a.does("WebAuthn.removeVirtualAuthenticator", { authenticatorId: useless });
await has(a, { ...open(1), ...OTHER });
await a.device();
await a.lock();
await has(a, { ...locked(2), ...OTHER });
await a.run(`type("/about")`);
await a.until(`shown().includes("It's locked")`);
await a.writes("later.txt", `${WORD}-later`);
await has(a, { ...locked(2), ...OTHER });
await a.run(`(async () => (await navigator.storage.getDirectory()).removeEntry("other.txt"))(), 0`);
await a.run(`type("/lock")`);
await a.until(`sheet().startsWith("This machine is locked")`);
await a.press("Close");

part = "another tab, which gets the key from the first one";
const b = await Tab.open("/os");
await b.ready();
await b.shows("note.txt", WORD);
await a.go("/blank");
// Until it notices that the machine is gone, what is typed can get lost. It says so, and then someone types it again.
await b.until(`(type("/write third.txt ${WORD}-third"), await new Promise((r) => setTimeout(r, 500)), type("/show third.txt"), await new Promise((r) => setTimeout(r, 500)), shown().includes("${WORD}-third"))`);
await b.go("/blank");
await has(b, locked(2));

part = "opening it again";
await a.go("/os");
await a.until(asks);
if (await a.run(`shown()`)) await fail("the page shows something of a locked machine");
await a.run(`type("/write no.txt no")`);
// A tab from before may still have a key, and it's not for this disk.
await a.run(`(window.fake = new BroadcastChannel("frde_os " + document.scripts[document.scripts.length - 1].textContent.match(/BUILD = "([^"]+)"/)[1]), fake.postMessage({ known: { key: new Uint8Array(32), salt: new Uint8Array(32), locked: true } }), 0)`);
await pause(300);
if (!(await a.run(asks))) await fail("another disk's key opens it");
// It can be opened in any tab, and then it's open in all.
await b.go("/os");
await b.until(asks);
await b.device();
await b.press("Unlock");
await b.until(`off().startsWith("That didn't work")`);
await a.press("Unlock");
await a.ready();
await b.ready();
await a.run(`type("/about")`);
await a.until(`shown().includes("It's locked")`);
for (const [name, more] of [["note.txt", ""], ["later.txt", "-later"], ["third.txt", "-third"]]) await a.shows(name, WORD + more);
await b.run(`type("/about")`);
await b.until(`shown().includes("It's locked")`);
await b.close();

part = "a damaged disk";
await a.go("/blank");
await has(a, locked(2));
// The first head, and all that was written to the first of the two mirrors, but for its layout. There is another one of each.
await spoil(a, "frde_os.2", `(b) => { b[50] ^= 1; for (let i = 8192 + 66 * 4608 + 99; i < b.length / 2; i += 4608) if (b[i]) b[i] ^= 1; return b; }`);
await a.go("/os");
await a.until(asks);
await a.press("Unlock");
await a.ready();
await a.shows("third.txt", `${WORD}-third`);

part = "a start after locking was stopped at the end";
await a.go("/blank");
await has(a, locked(2));
await spoil(a, "frde_os.1", `() => new TextEncoder().encode(${JSON.stringify(WORD)})`);
await a.go("/os");
await a.until(asks);
await a.press("Unlock");
await a.ready();
await has(a, locked(2));
await a.shows("note.txt", WORD);

part = "a key that someone emptied";
await a.go("/blank");
await spoil(a, "frde_os.2", behead(`(head) => head.fill(0, 32, 104)`));
await a.go("/os");
await a.until(asks);
await a.press("Unlock");
await a.until(`off() === "This passkey doesn't open the lock."`);

part = "a head that is damaged";
await a.go("/blank");
await spoil(a, "frde_os.2", `(b) => { b[50] ^= 1; b[4096 + 50] ^= 1; return b; }`);
// One from before the lock doesn't take its place.
await spoil(a, "frde_os.1", `() => new Uint8Array(9000)`);
await a.go("/os");
await a.until(`off().includes("is damaged")`);
await has(a, { ...open(1), ...locked(2) });

part = "starting over";
await a.press("Start over");
await a.ready();
await a.writes("note.txt", WORD);
await has(a, open(1));

part = "a start after locking was stopped halfway";
await a.go("/blank");
await spoil(a, "frde_os.2", `() => new Uint8Array(20_000).fill(7, 0, 4000)`);
await a.go("/os");
await a.ready();
await a.shows("note.txt", WORD);
await has(a, open(1));

part = "a start without what opens the disk";
missing = true;
await a.go("/blank");
await a.go("/os");
await a.until(`off().startsWith("This browser couldn't load")`);
missing = false;
await a.go("/blank");
await a.go("/os");
await a.ready();
await a.shows("note.txt", WORD);

part = "a passkey that isn't the same each time";
// As some browsers do: it says nothing while it's made, and then something else each time.
await a.run(`(() => {
  const real = PublicKeyCredential.prototype.getClientExtensionResults;
  window.odd = 1;
  PublicKeyCredential.prototype.getClientExtensionResults = function () {
    const said = real.call(this);
    if (this.response.attestationObject) return { prf: { enabled: true } };
    const first = new Uint8Array(said.prf.results.first).slice();
    first[0] ^= window.odd++;
    return { prf: { results: { first: first.buffer } } };
  };
})()`);
await a.run(`type("/lock")`);
await a.press("Make a passkey");
await a.press("Use it and lock");
await a.until(`sheet().startsWith("And once more")`);
await a.press("Use it and lock");
await a.until(`sheet().includes("isn't the same each time")`);
await a.press("Cancel");
await has(a, open(1));
await a.go("/blank");
await a.go("/os");
await a.ready();
await a.shows("note.txt", WORD);

part = "locking from a tab without the machine";
const c = await Tab.open("/os");
await c.ready();
await c.device();
await c.lock();
await has(c, locked(2));
await a.writes("last.txt", `${WORD}-last`);
await a.go("/blank");
await c.shows("last.txt", `${WORD}-last`);
await c.go("/blank");
// The tab that has the machine goes while both of them wait for the passkey.
await Promise.all([a.go("/os"), c.go("/os")]);
await a.until(asks);
await c.until(asks);
// A tab that waits for the machine says so after 3 seconds, and the lock is what matters.
await pause(3500);
if (!(await a.run(asks)) || !(await c.run(asks))) await fail("a locked machine doesn't say so for long");
await a.go("/blank");
await pause(500);
await c.until(asks);
await c.press("Unlock");
await c.ready();
await c.shows("last.txt", `${WORD}-last`);
}

/** A new machine at this address, with a file in it. */
async function fresh(t) {
  await without_a_disk(t);
  await t.ready();
  await t.writes("note.txt", WORD);
  await t.run(`(window.hit = "", window.trouble = new BroadcastChannel("trouble"), trouble.onmessage = ({ data }) => (window.hit ||= data.hit, window.took ||= data.took), 0)`);
}
async function without_a_disk(t) {
  await t.go("/blank");
  await t.until(`await (async () => {
    const folder = await navigator.storage.getDirectory();
    try {
      for await (const name of folder.keys()) await folder.removeEntry(name);
      return true;
    } catch { return false; }
  })()`);
  await t.go("/os");
}
/** Whatever happened, the machine is whole after a start. Returns whether it's locked. */
async function whole(t, names, what) {
  await t.go("/blank");
  await t.go("/os");
  await t.until(`${asks} || !off() && shown().length > 20`);
  const is = await t.run(asks);
  if (is) await t.press("Unlock");
  await t.ready();
  for (const name of names) await t.shows(name, WORD);
  await has(t, is ? locked(2) : open(1));
  return is;
}
/** Locks a machine while one step after another goes wrong in this way, until locking has no more steps. */
async function each(how) {
  const t = await Tab.open("/blank");
  await t.device();
  let steps = 0, many = 0;
  for (let n = 0; ; n++) {
    const what = `${how} at step ${n}`;
    await fresh(t);
    await t.run(`type("/lock")`);
    await t.press("Make a passkey");
    await t.until(`sheet().startsWith("Now use it once")`);
    await t.run(`(trouble.postMessage({ left: ${n}, how: "${how}" }), 0)`);
    await t.press("Use it and lock");
    const ends = `/^(This machine is locked|It isn't locked)/.test(sheet())`;
    await t.until(how === "stop" ? `hit || ${ends}` : ends);
    const hit = await t.run(`hit`), says = await t.run(`sheet().startsWith("This machine is locked")`), names = ["note.txt"];
    if (how !== "stop") {
      await t.press("Close");
      await t.writes("more.txt", WORD);
      names.push("more.txt");
      if (hit === "write" && says) await fail(`${what}: it says that it's locked`);
    }
    const is = await whole(t, names, what);
    if (how !== "stop" && is !== says) await fail(`${what}: it says that it's ${says ? "" : "not "}locked, and it's the other way around`);
    many += is;
    if (!hit) break;
    steps++;
  }
  // It has to have come at least before the lock counted, and after.
  if (steps < 9 || many < { stop: 5, fail: 2, lie: 2 }[how] || steps - many < 6 && how !== "lie") await fail(`only ${steps} steps went wrong, and ${many} machines were locked`);
  console.log(`${how}: ${steps} steps, and ${many} times the machine was locked anyway`);
}
const CHANNEL = `new BroadcastChannel("frde_os " + document.scripts[document.scripts.length - 1].textContent.match(/BUILD = "([^"]+)"/)[1])`;
/** What the worker hears when someone locks, and `said`: what came of it. */
const listens = (t) => t.run(`(window.said = [], window.channel = ${CHANNEL}, window.keys = [], channel.onmessage = ({ data }) => {
  if (data.known) keys.push(data.known.key.join());
  if (data.lockUp) said.push([data.lockUp.n, !!data.lockUp.done, !!data.lockUp.already]);
}, 0)`);
const LOCKS = `((n) => channel.postMessage({ lock: { n, id: [n], salt: new Uint8Array(32).fill(n), secret: new Uint8Array(32).fill(n) } }))`;
/** The passkey that a disk is behind. */
const whose = (t, n) => t.run(`await (async () => new Uint8Array(await (await (await (await navigator.storage.getDirectory()).getFileHandle("frde_os.${n}")).getFile()).slice(136, 139).arrayBuffer()).join())()`);
/** Two tabs that lock at the same time, as the worker hears it. One of them does it, and the other one hears that. */
async function twice() {
  const t = await Tab.open("/blank");
  for (const gap of [0, 1, 3, 5, 8, 20]) {
    await fresh(t);
    await listens(t);
    await t.run(`(channel.postMessage({ wants: "key" }), 0)`);
    await t.until(`keys.length === 1`);
    await t.run(`(${LOCKS}(1), ${gap} ? setTimeout(() => ${LOCKS}(2), ${gap}) : ${LOCKS}(2), 0)`);
    await t.until(`said.length === 2`);
    const said = await t.run(`JSON.stringify(said)`);
    if (said !== "[[1,true,false],[2,false,true]]") await fail(`two at once, ${gap} ms apart: ${said}`);
    await has(t, locked(2));
    if (await whose(t, 2) !== "1,0,1") await fail(`two at once, ${gap} ms apart: the lock isn't that of the first`);
    // What the browser may have kept of the old file says what its key was.
    if (await t.run(`new Set(keys).size`) !== 2) await fail("a lock doesn't get a key of its own");
  }
}
/** The machine goes to another tab while the first one is about to open the file for its lock. That can be the other tab's lock by then. */
async function moves() {
  const a = await Tab.open("/blank"), b = await Tab.open("/blank");
  for (const also of [false, true]) {
    await fresh(a);
    await listens(a);
    await a.run(`(trouble.postMessage({ hold: true }), ${LOCKS}(1), 0)`);
    await a.until(`hit`);
    await a.run(`(hit = "", took = false, 0)`);
    // The machine goes to the tab that the person sees.
    await b.go("/os");
    await a.until(`took`);
    if (also) {
      await a.run(`(${LOCKS}(2), 0)`);
      await a.until(`said.length === 1`);
    }
    // Then nobody has the files, until the first tab gets the machine back.
    await b.go("/blank");
    await a.until(`hit === "wait 2"`);
    await a.run(`(trouble.postMessage({ next: true }), 0)`);
    await a.until(`said.length === ${also ? 2 : 1}`);
    const said = await a.run(`JSON.stringify(said)`);
    if (said !== (also ? "[[2,true,false],[1,false,true]]" : "[[1,false,false]]")) await fail(`the machine moved: ${said}`);
    await a.run(`(took = false, trouble.postMessage({ rest: true }), 0)`);
    await a.until(`took`);
    await a.shows("note.txt", WORD);
    await has(a, also ? locked(2) : open(1));
    if (also && await whose(a, 2) !== "1,0,2") await fail("the machine moved: the lock isn't that of the second");
  }
}
async function asks_first() {
  const LOCK = "Keep this just for you", NEXT = "What should we do first?";
  const t = await Tab.open("/blank");
  const starts = async () => {
    await t.go("/blank");
    await t.go("/os");
  };
  const shows = async (title, not) => {
    await t.until(`shown().includes(${JSON.stringify(title)})`);
    if (await t.run(`shown().includes(${JSON.stringify(not)})`)) await fail(`it shows ${title} and ${not}`);
  };
  const watches = (tells) => t.run(`(() => {
    const own = navigator.credentials, [create, get] = [own.create.bind(own), own.get.bind(own)];
    const real = PublicKeyCredential.prototype.getClientExtensionResults;
    [window.made, window.used, window.refuses] = [0, 0, true];
    own.create = (...all) => (window.made++, create(...all));
    own.get = (...all) => (window.used++, window.refuses ? Promise.reject(new Error("no")) : get(...all));
    PublicKeyCredential.prototype.getClientExtensionResults = function () {
      const said = real.call(this);
      if (!this.response.attestationObject) return said;
      if (${tells} && !said.prf.results?.first) throw new Error("this Chrome says no secret while it makes a passkey");
      return ${tells} ? said : { prf: { enabled: true } };
    };
  })()`);
  const locks = async (made, used, leaves_at_once) => {
    await t.until(`shown().includes("Only your passkey opens it now.")`);
    const touches = await t.run(`JSON.stringify([made, used, sheet()])`);
    if (touches !== JSON.stringify([made, used, ""])) await fail(`it made, used and showed ${touches}`);
    if (!leaves_at_once) {
      await shows(NEXT, LOCK);
      await t.run(`type("/about")`);
      await t.until(`shown().includes("It's locked")`);
      await t.run(`type("/home")`);
      await shows(NEXT, "It's locked");
    }
    await starts();
    await has(t, locked(2));
    await t.press("Unlock");
    await shows(NEXT, LOCK);
  };
  await t.device();
  part = "a browser that gives the secret while it makes the passkey";
  await t.go("/os");
  await watches(true);
  await t.answers("Set up passkey");
  await locks(1, 0, false);
  part = "a browser that only gives it once the passkey is used";
  await without_a_disk(t);
  await watches(false);
  await t.answers("Set up passkey");
  await t.until(`shown().includes("That didn't work.")`);
  await t.run(`(window.refuses = false, 0)`);
  await t.answers("Set up passkey");
  await locks(1, 2, true);
  part = "not now";
  await without_a_disk(t);
  await t.answers("Not now");
  await shows(NEXT, LOCK);
  await starts();
  await shows(NEXT, LOCK);
  await has(t, open(1));
}
if (only !== "uses") {
  part = only;
  await ({ twice, moves, asks_first }[only] ?? each)(only);
}
over();
