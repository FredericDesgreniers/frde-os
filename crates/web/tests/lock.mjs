import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";

const PARTS_WITH_A_CHROME_FOR_THE_PASSKEYS_OF_EACH = ["uses", "asks_first", "quietly", "twice", "moves", "another_version", "another_page_itself", "another_version_of_a_locked_one", "stop", "fail", "lie"], [, me, folderOfTheWebsite, only] = process.argv;
const runsAll = !only;
if (runsAll) {
  const run = (part) => new Promise((r) => {
    const child = spawn(process.execPath, [me, folderOfTheWebsite, part], { stdio: ["ignore", "inherit", "inherit"] });
    child.on("exit", (code) => r(code === 0));
  });
  process.exit((await Promise.all(PARTS_WITH_A_CHROME_FOR_THE_PASSKEYS_OF_EACH.map(run))).every(Boolean) ? 0 : 1);
}
const WORD = "xyzzy-plum-9341";
const POWER_GOES = "stop", ONE_FAILS = "fail", ONE_WRITES_SOMETHING_ELSE_AND_SAYS_IT_WORKED = "lie";
const TROUBLE_WITH_FILES_BEFORE_THE_WORKER = `{
  let left = Infinity, how, dead = false;
  const its = new WeakSet(), said = new BroadcastChannel("trouble"), tell = postMessage;
  said.onmessage = ({ data }) => {
    if (data.how) ({ left, how } = data);
    if (data.carry) carryAsItMayGoOutNow({ id: 1, method: "GET", headers: [], body: "", ...data.carry });
    if (data.hold && held) waitToOpenAFile = [];
    if (data.next) waitToOpenAFile?.shift()?.();
    if (data.rest) waitToOpenAFile?.splice(0).forEach((go) => go()), waitToOpenAFile = undefined;
  };
  let waitToOpenAFile;
  function next(name, f, args) {
    if (dead) throw new Error("The power is off");
    if (left-- > 0) return f(...args);
    left = Infinity;
    said.postMessage({ hit: name });
    dead = how === "${POWER_GOES}";
    if (how !== "${ONE_WRITES_SOMETHING_ELSE_AND_SAYS_IT_WORKED}") throw new Error("This " + name + " was made to fail");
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
    if (waitToOpenAFile) await new Promise((r) => (waitToOpenAFile.push(r), said.postMessage({ hit: "wait " + waitToOpenAFile.length })));
    const armed = left < Infinity, one = await (armed ? next("open", () => open.call(this), []) : open.call(this));
    if (armed) its.add(one);
    return one;
  };
  for (const name of ["write", "truncate", "flush", "close"]) wrap(FileSystemSyncAccessHandle, name, (one) => its.has(one));
  wrap(FileSystemDirectoryHandle, "removeEntry", () => left < Infinity);
  self.postMessage = (what, ...more) => {
    const thePersonHearsHowItWent = what?.lockUp;
    if (thePersonHearsHowItWent) left = Infinity;
    if (what?.disk) said.postMessage({ took: true });
    tell.call(self, what, ...more);
  };
}
`;
let theVaultIsMissing = false, elsewhereWasAsked = false, online = { version: "", pageItself: "" };
const madeAs = JSON.parse(fs.readFileSync(path.join(folderOfTheWebsite, "index.html"), "utf8").match(/name="version" content='(.*?)'/)[1]);
const asItIsOnline = (text) => online.version ? text.replaceAll(madeAs.build, online.version).replaceAll(madeAs.page, online.pageItself || madeAs.page).replace("EVERY_MS = 600_000", "EVERY_MS = 300").replace("AGAIN_AFTER_MS = 30_000", "AGAIN_AFTER_MS = 1000").replace("WITHIN_MS = 4000", "WITHIN_MS = 500") : text;
const TYPES = { html: "text/html", js: "text/javascript", bin: "application/wasm" };
const serve = (q, a) => {
  const { pathname } = new URL(q.url, "http://localhost"), file = path.join(folderOfTheWebsite, path.basename(pathname === "/os" ? "index.html" : pathname));
  const LONG_ENOUGH_FOR_A_FILE_OF_ITS_OWN = 3000;
  if (pathname.startsWith("/keep/")) return a.setHeader("Cache-Control", "private, max-age=9999"), a.end(`${pathname.slice(6)} `.repeat(LONG_ENOUGH_FOR_A_FILE_OF_ITS_OWN));
  if (pathname === "/leads-elsewhere") return a.writeHead(302, { Location: "/elsewhere" }), a.end();
  if (pathname === "/elsewhere") return (elsewhereWasAsked = true), a.end();
  if (pathname === "/blank") return a.setHeader("Content-Type", "text/html"), a.end("<p>blank</p>");
  if (theVaultIsMissing && pathname.startsWith("/os/vault.")) return (a.statusCode = 503), a.end();
  if (q.method !== "GET" || !fs.existsSync(file) || pathname === "/") return (a.statusCode = 404), a.end();
  a.setHeader("Content-Type", TYPES[path.extname(file).slice(1)]);
  if (path.extname(file) === ".bin") return a.end(fs.readFileSync(file));
  a.end((pathname === "/os/worker.js" ? TROUBLE_WITH_FILES_BEFORE_THE_WORKER : "") + asItIsOnline(fs.readFileSync(file, "utf8")));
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
const neverGoOn = new Promise(() => {});
const fail = (why) => (over(why), neverGoOn);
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
      else if (method === "Page.javascriptDialogOpening" && params.message.startsWith("Erase this machine")) t.does("Page.handleJavaScriptDialog", { accept: true });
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
  showsTheMachine = () => this.until(`!off() && shown().length > 20`);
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
const whatTheFilesShow = (tab) => tab.run(`await (async () => {
  const all = {}, word = new TextEncoder().encode(${JSON.stringify(WORD)});
  for await (const [name, handle] of (await navigator.storage.getDirectory()).entries()) {
    const b = new Uint8Array(await (await handle.getFile()).arrayBuffer());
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
  const TRIES_UNTIL_THE_BROWSER_LETS_GO_OF_THEM = 100;
  for (let i = 0; i < TRIES_UNTIL_THE_BROWSER_LETS_GO_OF_THEM; i++, await pause(50)) if (await whatTheFilesShow(tab) === JSON.stringify(wanted)) return;
  return fail(`the files are ${await whatTheFilesShow(tab)} instead of ${JSON.stringify(wanted)}`);
}
const changeOnTheDisk = (tab, name, how) => tab.run(`await (async () => {
  const handle = await (await navigator.storage.getDirectory()).getFileHandle(${JSON.stringify(name)}, { create: true });
  const b = new Uint8Array(await (await handle.getFile()).arrayBuffer()), w = await handle.createWritable();
  await w.write(await (${how})(b));
  await w.close();
})()`);
const changeTheHeadsWithHashesThatFit = (how) => `async (b) => {
  for (const at of [0, 4096]) {
    const head = b.subarray(at, at + 4096);
    (${how})(head);
    head.set(new Uint8Array(await crypto.subtle.digest("SHA-256", head.subarray(32))));
  }
  return b;
}`;
const saltsSoFar = new Set();
async function hasASaltThatNoOtherDiskHad(tab, n) {
  const salt = await tab.run(`await (async () => new Uint8Array(await (await (await (await navigator.storage.getDirectory()).getFileHandle("frde_os.${n}")).getFile()).slice(104, 136).arrayBuffer()).join())()`);
  if (saltsSoFar.has(salt)) await fail("two disks have the same salt, so the same passkey has the same secret for both, and a tab takes the key of one for the other");
  saltsSoFar.add(salt);
}
const locked = (n) => ({ [`frde_os.${n}`]: "locked" }), open = (n) => ({ [`frde_os.${n}`]: "open" });
const FILE_OF_SOMEONE_ELSE_THAT_STAYS = { "other.txt": "readable" };
const CHANNEL = `new BroadcastChannel("frde_os " + JSON.parse(document.querySelector("meta[name=version]").content).build)`;
const asks = `off() === "This machine is locked."`;

setTimeout(() => over(`Chrome wasn't done after 4 minutes. It waited for ${awaited}`), 240_000).unref();

if (only.startsWith("another_")) {
const runs = (version) => `performance.getEntriesByType("resource").some((e) => e.name.includes("worker.js?v=${version}"))`;
const typesWithoutEnter = (tab, text) => tab.run(`[...${JSON.stringify(text)}].forEach((key) => document.querySelector("#typed").dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true })))`);
const isHidden = (tab, yes) => tab.run(`(Object.defineProperty(document, "hidden", { value: ${yes}, configurable: true }), document.dispatchEvent(new Event("visibilitychange")), 0)`);
online = { version: "111111111111" };

const a = await Tab.open("/os");
await a.showsTheMachine();
if (only === "another_version") {
part = "another version, while something is half typed in one of two tabs";
await a.writes("note.txt", WORD);
const b = await Tab.open("/os");
await b.showsTheMachine();
await typesWithoutEnter(a, "half a thought");
await a.until(`shown().includes("half a thought")`);
for (const t of [a, b]) await t.run(`(window.isStillTheSamePage = true, window.blinked = false, new MutationObserver(() => (window.blinked ||= !document.querySelector("#off").hidden)).observe(document.querySelector("#off"), { attributes: true }), 0)`);
online = { version: "222222222222" };
for (const t of [a, b]) {
  await t.until(runs("222222222222"));
  await t.showsTheMachine();
  if (!(await t.run(`window.isStillTheSamePage`))) await fail("the page was loaded again");
}
await a.until(`shown().includes("half a thought")`);
if (await a.run(`window.blinked`)) await fail("the sky came over the screen");
await b.shows("note.txt", WORD);

} else if (only === "another_page_itself") {
part = "another page itself, which only loads where that loses nothing";
await a.writes("note.txt", WORD);
const b = await Tab.open("/os"), both = [a, b];
await b.showsTheMachine();
for (const t of both) await t.run(`(window.isStillTheSamePage = true, 0)`);
const QUIET_AGAIN_MS = 17_000;
const nothingIsLoadedAlthough = async (as) => {
  await pause(QUIET_AGAIN_MS);
  for (const t of both) if (!(await t.run(`window.isStillTheSamePage`))) await fail(`the page was loaded although ${as}`);
};
await isHidden(a, true);
online = { version: "333333333333", pageItself: "another" };
await nothingIsLoadedAlthough("someone saw the second tab");
await a.run(`(new BroadcastChannel("frde_os pages").postMessage({ google: { token: "x", until: Date.now() + ${QUIET_AGAIN_MS + 2000} } }), 0)`);
await isHidden(b, true);
await nothingIsLoadedAlthough("someone was signed in to Google");
const erases = (tab) => typesWithoutEnter(tab, Array(4).fill("Backspace"));
await typesWithoutEnter(a, "more");
await nothingIsLoadedAlthough("something was half typed in the first tab");
await typesWithoutEnter(b, "more");
await erases(a);
await nothingIsLoadedAlthough("something was half typed in the second tab");
await erases(b);
for (const t of both) await t.until(`!window.isStillTheSamePage && document.readyState === "complete"`);
for (const t of both) await t.showsTheMachine();
for (const t of both) if (await t.run(`sessionStorage.getItem("goes on")`)) await fail("the browser kept what was half done in the clear");
} else {
part = "another version of a locked machine";
await a.writes("note.txt", WORD);
await a.device();
await a.lock();
await a.writes("later.txt", `${WORD}-later`);
await a.run(`(window.isStillTheSamePage = true, window.askedForThePasskey = false, new MutationObserver(() => (window.askedForThePasskey ||= ${asks})).observe(document.querySelector("#off"), { attributes: true, subtree: true, childList: true }), 0)`);
online = { version: "444444444444" };
const half = "never in the clear";
await typesWithoutEnter(a, half);
await a.until(runs("444444444444"));
await a.showsTheMachine();
await a.until(`shown().includes(${JSON.stringify(half)})`);
if (await a.run(`JSON.stringify([sessionStorage, localStorage]).includes(${JSON.stringify(half)})`)) await fail("the browser kept what was half typed in the clear");
await typesWithoutEnter(a, Array(half.length).fill("Backspace"));
await a.shows("later.txt", `${WORD}-later`);
if (await a.run(`window.askedForThePasskey`)) await fail("it asked for the passkey although the machine was open");
if (await a.run(`JSON.stringify([sessionStorage, localStorage]).includes(${JSON.stringify(WORD)})`)) await fail("the browser kept something of the machine in the clear");
await a.run(`type("/about")`);
await a.until(`shown().includes("It's locked")`);
online = { version: "555555555555", pageItself: "and another" };
await isHidden(a, true);
await pause(17_000);
if (!(await a.run(`window.isStillTheSamePage`))) await fail("the page was loaded, and now asks for the passkey");
await a.go("/os");
await a.until(asks);
}
}
if (only === "uses") {
part = "a new machine";
const a = await Tab.open("/blank");
await changeOnTheDisk(a, "other.txt", `() => new TextEncoder().encode(${JSON.stringify(WORD)})`);
const leftByAnEarlierVersion = "frde_os.disk";
await changeOnTheDisk(a, leftByAnEarlierVersion, `() => new TextEncoder().encode(${JSON.stringify(WORD)})`);
await a.go("/os");
await a.showsTheMachine();
await a.writes("note.txt", WORD);
await has(a, { ...open(1), ...FILE_OF_SOMEONE_ELSE_THAT_STAYS });

part = "what the browser keeps besides the disk";
const kept = (word) => fs.readdirSync(folder, { recursive: true, withFileTypes: true }).filter((f) => f.isFile()).some((f) => {
  try {
    return fs.readFileSync(path.join(f.parentPath, f.name)).includes(`${word} ${word}`);
  } catch (itIsGoneAlready) { return false; }
});
await a.run(`(window.trouble = new BroadcastChannel("trouble"), trouble.postMessage({ carry: { url: "/keep/machine-9341" } }), 0)`);
await pause(300);
const showThatWhatIsKeptIsFoundAndHadTheTime = () => a.run(`await fetch("/keep/plain-9341").then((r) => r.text()), 0`);
await showThatWhatIsKeptIsFoundAndHadTheTime();
for (let i = 0; !kept("plain-9341"); i++, await pause(100)) if (i > 100) await fail("the browser kept nothing at all");
if (kept("machine-9341")) await fail("the browser kept what the machine asked for");
const theBrowserWritesDownWhatATabWasCalled = `document.title.includes("note.txt")`;
if (await a.run(theBrowserWritesDownWhatATabWasCalled)) await fail("the tab says what is on the screen");

part = "who the visitor is";
const carries = (url, headers) => a.run(`(trouble.postMessage({ carry: ${JSON.stringify({ url, headers })} }), 0)`);
await carries(`${HERE}/leads-elsewhere`, [["Authorization", "Bearer of the visitor"]]);
await pause(300);
if (elsewhereWasAsked) await fail("a site that got proof of who the visitor is can lead it to another one");
await carries(`${HERE}/leads-elsewhere`, []);
for (let i = 0; !elsewhereWasAsked; i++, await pause(100)) if (i > 100) await fail("no site can lead elsewhere, so this shows nothing");

part = "locking";
const useless = await a.device(false);
await a.run(`type("/lock")`);
await a.press("Make a passkey");
await a.until(`sheet().includes("not lock a disk")`);
await a.press("Cancel");
await a.does("WebAuthn.removeVirtualAuthenticator", { authenticatorId: useless });
await has(a, { ...open(1), ...FILE_OF_SOMEONE_ELSE_THAT_STAYS });
await a.device();
await a.lock();
await has(a, { ...locked(2), ...FILE_OF_SOMEONE_ELSE_THAT_STAYS });
await a.run(`type("/about")`);
await a.until(`shown().includes("It's locked")`);
await a.writes("later.txt", `${WORD}-later`);
await has(a, { ...locked(2), ...FILE_OF_SOMEONE_ELSE_THAT_STAYS });
await a.run(`(async () => (await navigator.storage.getDirectory()).removeEntry("other.txt"))(), 0`);
await a.run(`type("/lock")`);
await a.until(`sheet().startsWith("This machine is locked")`);
await a.press("Close");

part = "another tab, which gets the key from the first one";
const b = await Tab.open("/os");
await b.showsTheMachine();
await b.shows("note.txt", WORD);
await a.go("/blank");
const typeAgainUntilItNoticesThatTheMachineIsGone = `(type("/write third.txt ${WORD}-third"), await new Promise((r) => setTimeout(r, 500)), type("/show third.txt"), await new Promise((r) => setTimeout(r, 500)), shown().includes("${WORD}-third"))`;
await b.until(typeAgainUntilItNoticesThatTheMachineIsGone);
await b.go("/blank");
await has(b, locked(2));

part = "opening it again";
await a.go("/os");
await a.until(asks);
if (await a.run(`shown()`)) await fail("the page shows something of a locked machine");
await a.run(`type("/write no.txt no")`);
const saysTheKeyOfAnotherDisk = `(window.fake = ${CHANNEL}, fake.postMessage({ known: { key: new Uint8Array(32), salt: new Uint8Array(32), locked: true } }), 0)`;
await a.run(saysTheKeyOfAnotherDisk);
await pause(300);
if (!(await a.run(asks))) await fail("another disk's key opens it");
await b.go("/os");
await b.until(asks);
await b.device();
await b.press("Unlock");
await b.until(`off().startsWith("That didn't work")`);
await a.press("Unlock");
await a.showsTheMachine();
await b.showsTheMachine();
await a.run(`type("/about")`);
await a.until(`shown().includes("It's locked")`);
for (const [name, more] of [["note.txt", ""], ["later.txt", "-later"], ["third.txt", "-third"]]) await a.shows(name, WORD + more);
await b.run(`type("/about")`);
await b.until(`shown().includes("It's locked")`);
await b.close();

part = "a damaged disk";
await a.go("/blank");
await has(a, locked(2));
await hasASaltThatNoOtherDiskHad(a, 2);
const firstHeadAndFirstMirrorButForItsLayout = `(b) => { b[50] ^= 1; for (let i = 8192 + 66 * 4608 + 99; i < b.length / 2; i += 4608) if (b[i]) b[i] ^= 1; return b; }`;
await changeOnTheDisk(a, "frde_os.2", firstHeadAndFirstMirrorButForItsLayout);
await a.go("/os");
await a.until(asks);
await a.press("Unlock");
await a.showsTheMachine();
await a.shows("third.txt", `${WORD}-third`);

part = "a start after locking was stopped at the end";
await a.go("/blank");
await has(a, locked(2));
await changeOnTheDisk(a, "frde_os.1", `() => new TextEncoder().encode(${JSON.stringify(WORD)})`);
await a.go("/os");
await a.until(asks);
await a.press("Unlock");
await a.showsTheMachine();
await has(a, locked(2));
await a.shows("note.txt", WORD);

part = "a key that someone emptied";
await a.go("/blank");
await changeOnTheDisk(a, "frde_os.2", changeTheHeadsWithHashesThatFit(`(head) => head.fill(0, 32, 104)`));
await a.go("/os");
await a.until(asks);
await a.press("Unlock");
await a.until(`off() === "This passkey doesn't open the lock."`);

part = "a head that is damaged";
await a.go("/blank");
await changeOnTheDisk(a, "frde_os.2", `(b) => { b[50] ^= 1; b[4096 + 50] ^= 1; return b; }`);
const fromBeforeTheLock = "frde_os.1";
await changeOnTheDisk(a, fromBeforeTheLock, `() => new Uint8Array(9000)`);
await a.go("/os");
await a.until(`off().includes("is damaged")`);
await has(a, { ...open(1), ...locked(2) });

part = "starting over";
await a.press("Start over");
await a.showsTheMachine();
await a.writes("note.txt", WORD);
await has(a, open(1));
await a.go("/blank");
await hasASaltThatNoOtherDiskHad(a, 1);

part = "a start after locking was stopped halfway";
await a.go("/blank");
await changeOnTheDisk(a, "frde_os.2", `() => new Uint8Array(20_000).fill(7, 0, 4000)`);
await a.go("/os");
await a.showsTheMachine();
await a.shows("note.txt", WORD);
await has(a, open(1));

part = "a start without what opens the disk";
theVaultIsMissing = true;
await a.go("/blank");
await a.go("/os");
await a.until(`off().startsWith("This browser couldn't load")`);
theVaultIsMissing = false;
await a.go("/blank");
await a.go("/os");
await a.showsTheMachine();
await a.shows("note.txt", WORD);

part = "a passkey that isn't the same each time";
const sayAnotherSecretEachTimeAsSomeBrowsersDo = `(() => {
  const real = PublicKeyCredential.prototype.getClientExtensionResults;
  window.odd = 1;
  PublicKeyCredential.prototype.getClientExtensionResults = function () {
    const said = real.call(this);
    if (this.response.attestationObject) return { prf: { enabled: true } };
    const first = new Uint8Array(said.prf.results.first).slice();
    first[0] ^= window.odd++;
    return { prf: { results: { first: first.buffer } } };
  };
})()`;
await a.run(sayAnotherSecretEachTimeAsSomeBrowsersDo);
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
await a.showsTheMachine();
await a.shows("note.txt", WORD);

part = "locking from a tab without the machine";
const c = await Tab.open("/os");
await c.showsTheMachine();
await c.device();
await c.lock();
await has(c, locked(2));
await a.writes("last.txt", `${WORD}-last`);
await a.go("/blank");
await c.shows("last.txt", `${WORD}-last`);
await c.go("/blank");
await hasASaltThatNoOtherDiskHad(c, 2);
await Promise.all([a.go("/os"), c.go("/os")]);
await a.until(asks);
await c.until(asks);
const UNTIL_IT_WOULD_SAY_THAT_IT_WAITS_FOR_THE_MACHINE_MS = 3500;
await pause(UNTIL_IT_WOULD_SAY_THAT_IT_WAITS_FOR_THE_MACHINE_MS);
if (!(await a.run(asks)) || !(await c.run(asks))) await fail("a locked machine doesn't say so for long");
const theTabWithTheMachineGoes = () => a.go("/blank");
await theTabWithTheMachineGoes();
await pause(500);
await c.until(asks);
await c.press("Unlock");
await c.showsTheMachine();
await c.shows("last.txt", `${WORD}-last`);
}

async function aNewMachineWithAFile(t) {
  await without_a_disk(t);
  await t.showsTheMachine();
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
async function isLockedAndWholeAfterAStart(t, names) {
  await t.go("/blank");
  await t.go("/os");
  await t.until(`${asks} || !off() && shown().length > 20`);
  const is = await t.run(asks);
  if (is) await t.press("Unlock");
  await t.showsTheMachine();
  for (const name of names) await t.shows(name, WORD);
  await has(t, is ? locked(2) : open(1));
  return is;
}
async function lockWhileOneStepAfterAnotherGoesWrong(how) {
  const t = await Tab.open("/blank");
  await t.device();
  let steps = 0, many = 0;
  for (let n = 0; ; n++) {
    const what = `${how} at step ${n}`;
    await aNewMachineWithAFile(t);
    await t.run(`type("/lock")`);
    await t.press("Make a passkey");
    await t.until(`sheet().startsWith("Now use it once")`);
    await t.run(`(trouble.postMessage({ left: ${n}, how: "${how}" }), 0)`);
    await t.press("Use it and lock");
    const ends = `/^(This machine is locked|It isn't locked)/.test(sheet())`;
    await t.until(how === POWER_GOES ? `hit || ${ends}` : ends);
    const hit = await t.run(`hit`), says = await t.run(`sheet().startsWith("This machine is locked")`), names = ["note.txt"];
    if (how !== POWER_GOES) {
      await t.press("Close");
      await t.writes("more.txt", WORD);
      names.push("more.txt");
      if (hit === "write" && says) await fail(`${what}: it says that it's locked`);
    }
    const is = await isLockedAndWholeAfterAStart(t, names);
    if (how !== POWER_GOES && is !== says) await fail(`${what}: it says that it's ${says ? "" : "not "}locked, and it's the other way around`);
    many += is;
    if (!hit) break;
    steps++;
  }
  const cameAfterTheLockCounted = many >= { [POWER_GOES]: 5, [ONE_FAILS]: 2, [ONE_WRITES_SOMETHING_ELSE_AND_SAYS_IT_WORKED]: 2 }[how];
  const cameBeforeTheLockCounted = steps - many >= 6 || how === ONE_WRITES_SOMETHING_ELSE_AND_SAYS_IT_WORKED;
  if (steps < 9 || !cameAfterTheLockCounted || !cameBeforeTheLockCounted) await fail(`only ${steps} steps went wrong, and ${many} machines were locked`);
  console.log(`${how}: ${steps} steps, and ${many} times the machine was locked anyway`);
}
const listens = (t) => t.run(`(window.said = [], window.channel = ${CHANNEL}, window.keys = [], channel.onmessage = ({ data }) => {
  if (data.known) keys.push(data.known.key.join());
  if (data.lockUp) said.push([data.lockUp.n, !!data.lockUp.done, !!data.lockUp.already]);
}, 0)`);
const LOCKS = `((n) => channel.postMessage({ lock: { n, id: [n], salt: new Uint8Array(32).fill(n), secret: new Uint8Array(32).fill(n) } }))`;
const passkeyThatTheDiskIsBehind = (t, n) => t.run(`await (async () => new Uint8Array(await (await (await (await navigator.storage.getDirectory()).getFileHandle("frde_os.${n}")).getFile()).slice(136, 139).arrayBuffer()).join())()`);
async function twoTabsLockAtTheSameTime() {
  const t = await Tab.open("/blank");
  for (const gap of [0, 1, 3, 5, 8, 20]) {
    await aNewMachineWithAFile(t);
    await listens(t);
    await t.run(`(channel.postMessage({ wants: "key" }), 0)`);
    await t.until(`keys.length === 1`);
    await t.run(`(${LOCKS}(1), ${gap} ? setTimeout(() => ${LOCKS}(2), ${gap}) : ${LOCKS}(2), 0)`);
    await t.until(`said.length === 2`);
    const said = await t.run(`JSON.stringify(said)`);
    if (said !== "[[1,true,false],[2,false,true]]") await fail(`two at once, ${gap} ms apart: ${said}`);
    await has(t, locked(2));
    if (await passkeyThatTheDiskIsBehind(t, 2) !== "1,0,1") await fail(`two at once, ${gap} ms apart: the lock isn't that of the first`);
    const twoDifferentKeysWereSaid = await t.run(`new Set(keys).size`) === 2;
    if (!twoDifferentKeysWereSaid) await fail("a lock has the key from before it, which the old file may still say");
  }
}
async function theMachineMovesWhileATabOpensTheFileForItsLock() {
  const a = await Tab.open("/blank"), b = await Tab.open("/blank");
  for (const theOtherTabLocksToo of [false, true]) {
    await aNewMachineWithAFile(a);
    await listens(a);
    await a.run(`(trouble.postMessage({ hold: true }), ${LOCKS}(1), 0)`);
    await a.until(`hit`);
    await a.run(`(hit = "", took = false, 0)`);
    const goToTheTabThatThePersonSees = () => b.go("/os");
    await goToTheTabThatThePersonSees();
    await a.until(`took`);
    if (theOtherTabLocksToo) {
      await a.run(`(${LOCKS}(2), 0)`);
      await a.until(`said.length === 1`);
    }
    await b.go("/blank");
    const nobodyHasTheFilesUntilTheFirstTabGetsThem = `hit === "wait 2"`;
    await a.until(nobodyHasTheFilesUntilTheFirstTabGetsThem);
    await a.run(`(trouble.postMessage({ next: true }), 0)`);
    await a.until(`said.length === ${theOtherTabLocksToo ? 2 : 1}`);
    const said = await a.run(`JSON.stringify(said)`);
    if (said !== (theOtherTabLocksToo ? "[[2,true,false],[1,false,true]]" : "[[1,false,false]]")) await fail(`the machine moved: ${said}`);
    await a.run(`(took = false, trouble.postMessage({ rest: true }), 0)`);
    await a.until(`took`);
    await a.shows("note.txt", WORD);
    await has(a, theOtherTabLocksToo ? locked(2) : open(1));
    if (theOtherTabLocksToo && await passkeyThatTheDiskIsBehind(a, 2) !== "1,0,2") await fail("the machine moved: the lock isn't that of the second");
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
async function unlockingAfterAWhileIsNoTrouble() {
  const UNTIL_THE_PERSON_WOULD_BE_TOLD_THAT_NOBODY_ANSWERS = 4500, SAYS_THAT = "that one doesn't answer";
  const t = await Tab.open("/blank");
  await t.device();
  await t.go("/os");
  await t.answers("Set up passkey");
  await t.until(`shown().includes("What should we do first?")`);
  const someoneHasTheMachineFor = async (ms) => (await t.does("Page.addScriptToEvaluateOnNewDocument", { source: `if (location.pathname === "/os") {
    navigator.locks.request("frde_os", () => new Promise((r) => setTimeout(r, ${ms})));
    window.alarms = [];
    addEventListener("DOMContentLoaded", () => new MutationObserver(() => {
      const off = document.querySelector("#off"), says = off.querySelector("#below p").textContent;
      if (!off.hidden && says.includes("answer")) alarms.push(says);
    }).observe(document.querySelector("#off"), { subtree: true, childList: true, attributes: true, characterData: true }));
  }` })).identifier;
  const forAMoment = await someoneHasTheMachineFor(1000);
  await t.go("/blank");
  await t.go("/os");
  await t.until(`off().includes("This machine is locked")`);
  await pause(UNTIL_THE_PERSON_WOULD_BE_TOLD_THAT_NOBODY_ANSWERS);
  await t.press("Unlock");
  await t.showsTheMachine();
  const alarms = await t.run(`alarms.join()`);
  if (alarms) await fail(`it says after unlocking: ${alarms}`);

  await t.does("Page.removeScriptToEvaluateOnNewDocument", { identifier: forAMoment });
  await someoneHasTheMachineFor(1e6);
  await t.go("/blank");
  await t.go("/os");
  await t.run(`(window.others = ${CHANNEL}, 0)`);
  const askUntilItListens = `others.postMessage({ locked: { id: [1], salt: [2] } })`;
  await t.until(`(${askUntilItListens}, off().includes("This machine is locked"))`);
  await pause(UNTIL_THE_PERSON_WOULD_BE_TOLD_THAT_NOBODY_ANSWERS);
  await t.run(`(others.postMessage({ known: { key: new Uint8Array(32), salt: [2] } }), 0)`);
  await t.until(`!off().includes("This machine is locked")`);
  if (await t.run(`off().includes(${JSON.stringify(SAYS_THAT)})`)) await fail("it says so at once");
  await t.until(`off().includes(${JSON.stringify(SAYS_THAT)})`);
}
if (only !== "uses" && !only.startsWith("another_")) {
  part = only;
  const others = { twice: twoTabsLockAtTheSameTime, moves: theMachineMovesWhileATabOpensTheFileForItsLock, asks_first, quietly: unlockingAfterAWhileIsNoTrouble };
  await (others[only] ?? lockWhileOneStepAfterAnotherGoesWrong)(only);
}
over();
