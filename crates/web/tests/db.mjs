import { spawn } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";

const [, , folderOfTheWebsite, whereToPutPictures] = process.argv;
const TYPES = { html: "text/html", js: "text/javascript", bin: "application/wasm" };
const pause = (ms) => new Promise((r) => setTimeout(r, ms));
const fail = (why) => { throw new Error(why); };
const IN_THE_PAGE = `
  const all = (s) => [...document.querySelectorAll(s)], text = (s) => all(s).map((o) => o.textContent).join(" | ");
  const side = () => text(".data-sidebar") || text(".ui-page"), main = () => text(".data-page"), rows = (where = "main") => all(where + " tbody a").map((o) => o.textContent), versions = () => rows("[aria-label=History]"), code = () => text(".data-pane [aria-label=Value]");
  const button = (name) => all("button").find((b) => (b.ariaLabel ?? b.textContent) === name && !b.disabled);
  const shown = () => [...document.querySelectorAll("#words > *")].map((o) => o.ariaLabel ?? o.textContent).join(" | ");
  const off = () => document.querySelector("#off").hidden ? "" : document.querySelector("#below p").textContent;
  const type = (line) => [...line, "Enter"].forEach((key) => document.querySelector("#typed").dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true })));`;

async function inABrowser(part, does) {
  const aPageThatIsNotThere = new Set();
  const server = http.createServer((q, a) => {
    const { pathname } = new URL(q.url, "http://localhost"), pages = { "/os": "index.html", "/db": "db.html", "/linked/db": "db.html" }, name = pages[pathname] ?? path.basename(pathname), file = path.join(folderOfTheWebsite, name);
    if (aPageThatIsNotThere.has(pathname)) return (a.statusCode = 204), a.end();
    if (q.method !== "GET" || pathname === "/" || !fs.existsSync(file)) return (a.statusCode = 404), a.end();
    a.writeHead(200, { "Content-Type": TYPES[path.extname(name).slice(1)], "Cache-Control": "no-cache" });
    const isOnAnotherComputer = pathname === "/linked/db";
    a.end(isOnAnotherComputer ? fs.readFileSync(file, "utf8").replace("LINKED = false", "LINKED = true") : fs.readFileSync(file));
  });
  const anotherComputer = { heard: [], say: undefined };
  server.on("upgrade", ({ headers }, socket) => {
    const accepts = crypto.createHash("sha1").update(headers["sec-websocket-key"] + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").digest("base64");
    socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accepts}\r\n\r\n`);
    anotherComputer.say = (part) => {
      const text = Buffer.from(part), length = Buffer.alloc(2);
      length.writeUInt16BE(text.length);
      socket.write(Buffer.concat(text.length < 126 ? [Buffer.from([0x81, text.length]), text] : [Buffer.from([0x81, 126]), length, text]));
    };
    let bytes = Buffer.alloc(0);
    socket.on("error", () => {});
    socket.on("data", (d) => {
      bytes = Buffer.concat([bytes, d]);
      for (;;) {
        const isLong = (bytes[1] & 127) === 126, mask = isLong ? 4 : 2, length = isLong ? bytes.length >= 4 && bytes.readUInt16BE(2) : bytes[1] & 127, end = mask + 4 + length;
        if (bytes.length < mask + 4 || bytes.length < end) return;
        const text = bytes.subarray(mask + 4, end).map((b, i) => b ^ bytes[mask + (i & 3)]);
        if ((bytes[0] & 15) === 1) anotherComputer.heard.push(JSON.parse(Buffer.from(text).toString()));
        bytes = bytes.subarray(end);
      }
    });
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "fos-db-")), here = `http://localhost:${server.address().port}`;
  const args = ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${folder}`, "--no-first-run", "--no-default-browser-check", "--disable-background-networking", "--window-size=1200,900", "--use-angle=swiftshader", "--enable-unsafe-swiftshader", "about:blank"];
  const chrome = spawn(process.env.CHROME ?? "google-chrome", args, { stdio: ["ignore", "ignore", "pipe"] }), ended = new Promise((r) => chrome.on("exit", r));
  try {
    const debug = await new Promise((r, no) => {
      let noise = "";
      chrome.on("error", no);
      chrome.stderr.on("data", (d) => { const found = (noise += d).match(/ws:\/\/[^/]+/); if (found) r(found[0].replace("ws:", "http:")); });
    });
    const open = async (address) => {
      const { webSocketDebuggerUrl, id: target } = await (await fetch(`${debug}/json/new?about:blank`, { method: "PUT" })).json();
      const socket = new WebSocket(webSocketDebuggerUrl), answers = new Map(), said = [], wrote = [];
      await new Promise((r) => (socket.onopen = r));
      socket.onmessage = ({ data }) => {
        const { id, result, error, method, params } = JSON.parse(data);
        if (method === "Runtime.exceptionThrown") said.push(params.exceptionDetails.exception?.description ?? params.exceptionDetails.text);
        if (method === "Runtime.consoleAPICalled" && params.type === "error") wrote.push(params.args.map((a) => a.description ?? a.value).join(" "));
        answers.get(id)?.(error ?? result);
      };
      const cdp = (method, params = {}) => new Promise((r) => { const id = answers.size + 1; answers.set(id, r); socket.send(JSON.stringify({ id, method, params })); });
      const run = async (expression, isAPromise = false) => {
        const { result, exceptionDetails: wrong } = await cdp("Runtime.evaluate", { expression: `(() => { ${IN_THE_PAGE} return (${expression}); })()`, returnByValue: true, awaitPromise: isAPromise, userGesture: true });
        if (wrong) throw new Error(`${expression}: ${wrong.exception?.description}`);
        return result?.value;
      };
      const until = async (expression, seconds = 120) => {
        for (const end = Date.now() + seconds * 1000; !(await run(expression).catch(() => false)); await pause(20)) {
          if (Date.now() > end) fail(`${part}: waited for ${expression}, but the page says: ${await run(`document.querySelector("#words") ? off() + " / " + shown() : side() + " / " + main()`)} ${said} ${wrote}`);
        }
      };
      const picture = async (name) => whereToPutPictures && fs.writeFileSync(path.join(whereToPutPictures, `${name}.png`), Buffer.from((await cdp("Page.captureScreenshot")).data, "base64"));
      const go = (address) => cdp("Page.navigate", { url: here + address });
      await cdp("Page.enable");
      await cdp("Runtime.enable");
      await cdp("Emulation.setFocusEmulationEnabled", { enabled: true });
      await go(address);
      return { cdp, run, until, picture, go, close: () => fetch(`${debug}/json/close/${target}`), said };
    };
    const closeTheTabAt = async (address) => {
      let found;
      for (const end = Date.now() + 120_000; !(found = (await (await fetch(`${debug}/json/list`)).json()).find((t) => t.url === here + address)); await pause(20)) if (Date.now() > end) fail(`${part}: nothing opened ${address}`);
      await fetch(`${debug}/json/close/${found.id}`);
    };
    await does({ open, closeTheTabAt, aPageThatIsNotThere, anotherComputer });
  } finally {
    chrome.kill("SIGKILL");
    await ended;
    server.closeAllConnections();
    server.close();
    fs.rmSync(folder, { recursive: true, force: true, maxRetries: 9, retryDelay: 100 });
  }
}

async function press(tab, label, withAFinger = false) {
  await tab.until(`shown().includes(${JSON.stringify(label)})`);
  const [x, y] = await tab.run(`(() => { const r = [...document.querySelectorAll("#words > *")].find((o) => (o.ariaLabel ?? o.textContent) === ${JSON.stringify(label)}).getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`);
  if (withAFinger) {
    await tab.cdp("Page.bringToFront");
    await tab.cdp("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x, y }] });
    return void tab.cdp("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  }
  for (const type of ["mouseMoved", "mousePressed", "mouseReleased"]) await tab.cdp("Input.dispatchMouseEvent", { type, x, y, button: type === "mouseMoved" ? "none" : "left", clickCount: 1 });
}

const WHAT_IS_ON_THE_DISK = `(async () => {
  const folder = await navigator.storage.getDirectory(), all = [];
  for await (const [name, file] of folder.entries()) all.push(name + " " + [...new Uint8Array(await crypto.subtle.digest("SHA-256", await (await file.getFile()).arrayBuffer()))].join());
  return all.join("; ");
})()`;

const ONLY_OPEN_A_TAB_AS_SAFARI_DOES = `void (() => {
  const opens = window.open, waits = window.setTimeout, A_SECOND = 1000;
  let isInATimerOfAPress = false;
  const mayOpen = () => isInATimerOfAPress || ["click", "touchend", "keydown"].includes(event?.type);
  window.setTimeout = (does, ms, ...to) => {
    const isOfAPress = !isInATimerOfAPress && mayOpen() && ms <= A_SECOND;
    return waits(() => { isInATimerOfAPress = isOfAPress; try { does(...to); } finally { isInATimerOfAPress = false; } }, ms);
  };
  window.open = (...to) => (mayOpen() ? (window.opened = opens(...to)) : (window.refused = (window.refused ?? 0) + 1, null));
})()`;
async function itFollowsTheMachineAndGoesOnWithoutIt({ open, closeTheTabAt, aPageThatIsNotThere }) {
  const db = await open("/db#all");
  await db.until(`side().includes("There is no machine in this browser yet")`);
  if (await db.run(WHAT_IS_ON_THE_DISK, true)) fail("looking made a disk");
  let machine = await open("/os");
  await machine.until(`!off() && shown().includes("Skip the tour")`);
  await press(machine, "Skip the tour");
  await machine.until(`!shown().includes("Skip the tour")`);
  await machine.run(ONLY_OPEN_A_TAB_AS_SAFARI_DOES);
  for (const withAFinger of [false, true]) {
    await press(machine, "OS Database Opens in a new tab", withAFinger);
    await machine.until(`!!window.opened`, 20);
    if (await machine.run(`window.opened.opener !== null`)) fail("the page that opened can reach into the machine");
    await machine.run(`void (window.opened = undefined)`);
    await closeTheTabAt("/db");
  }
  if (!(await machine.run(`window.refused`))) fail("it never had to wait for a timer, so this shows nothing");
  await pause(1100);
  if ((await machine.run(`location.pathname`)) !== "/os") fail("the machine left its tab although another one opened");
  await db.until(`side().includes("Live") && main().includes("booted")`);
  await db.run(`location.hash = "#in/f/"`);
  await db.until(`rows().length === 0 && main().includes("Nothing here")`);
  await machine.run(`type("/write one hello there")`);
  await db.until(`rows().join() === "one" && main().includes("hello there")`);
  await machine.run(`type("/write two second")`);
  await db.until(`rows().join() === "one,two" && text("main .data-foot") === "2 rows"`);
  await db.picture("files");
  await db.run(`all("main tbody a")[0].click()`);
  await db.until(`location.hash === "#thing/f/one" && code() === "hello there" && versions().join() === "hello there" && rows().join() === "one,two"`);
  await machine.run(`type("/write one 'changed' again")`);
  await db.until(`code().includes("again") && versions().length === 2`);
  await db.picture("thing");
  const [before] = await db.run(`all("[aria-label=History] a").map((a) => a.hash).slice(1)`);
  await db.run(`(location.hash = ${JSON.stringify(before)})`);
  await db.until(`main().includes("After event") && code() === "hello there"`);
  await db.picture("then");
  await db.run(`button("What changed since").click()`);
  await db.until(`location.hash.startsWith("#between/") && rows().join() === "one,two" && main().includes("New") && main().includes("Changed")`);
  await db.picture("between");
  await db.run(`location.hash = "#room/"`);
  await db.until(`text(".data-bar h1") === "Events" && !side().includes("Storage")`);
  await db.run(`location.hash = "#all"`);
  await db.until(`rows()[0]?.includes("one")`);
  await db.picture("all");
  await db.run(`all("main tbody a")[0].click()`);
  await db.until(`rows("[aria-label=Changes]").join() === "one" && text(".data-pane").includes("file_written")`);
  await db.picture("event");

  await db.run(`location.hash = "#in/f/"`);
  await machine.close();
  await db.until(`side().includes("Not running") && rows().join() === "one,two"`);
  const asItWasLeft = await db.run(WHAT_IS_ON_THE_DISK, true);
  await db.run(`location.hash = "#thing/f/one"`);
  await db.until(`code().includes("again")`);
  await db.run(`location.hash = "#all"`);
  await db.until(`rows().length > 3`);
  const another = await open("/db");
  await another.until(`side().includes("Not running") && rows().length > 3`);
  await another.close();
  if (!asItWasLeft || await db.run(WHAT_IS_ON_THE_DISK, true) !== asItWasLeft) fail("looking changed the disk");

  machine = await open("/os");
  await machine.until(`!off() && shown().length > 20`);
  await db.until(`side().includes("Live")`);
  await db.run(`location.hash = "#in/f/"`);
  await db.until(`rows().join() === "one,two"`);
  await machine.run(`type("/write three 3")`);
  await db.until(`rows().join() === "one,three,two"`);
  const next = await open("/os");
  await next.until(`!off() && shown().length > 20`);
  await db.run(`location.hash = "#all"`);
  const starts = `rows().filter((r) => r.startsWith("booted")).length`;
  await db.until(`${starts} > 0`);
  const startsBefore = await db.run(starts);
  await machine.close();
  await db.until(`${starts} > ${startsBefore}`);
  await next.until(`!off() && shown().length > 20`);
  await next.run(`type("/write zero 0")`);
  await db.run(`location.hash = "#in/f/"`);
  await db.until(`side().includes("Live") && rows().join() === "one,three,two,zero"`);
  await next.run(`void (window.open = () => { window.refused = (window.refused ?? 0) + 1; return null; })`);
  aPageThatIsNotThere.add("/db");
  await press(next, "OS Database Opens in a new tab");
  await next.until(`window.refused > 1`);
  await pause(1100);
  const refused = await next.run(`window.refused`);
  await press(next, "Use the dark theme");
  await pause(1000);
  if ((await next.run(`window.refused`)) !== refused) fail("a press on something else still opens the link");
  aPageThatIsNotThere.clear();
  await press(next, "OS Database Opens in a new tab");
  await next.until(`location.pathname === "/db"`);
  if (db.said.length) fail(`the page of the database says ${db.said}`);
}

async function aLockedDiskOnlyOpensWithThePasskey({ open }) {
  const tab = await open("/os");
  await tab.cdp("WebAuthn.enable");
  await tab.cdp("WebAuthn.addVirtualAuthenticator", { options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true, hasPrf: true } });
  await press(tab, "Set up passkey");
  await tab.until(`shown().includes("Only your passkey opens it now.")`);
  await tab.run(`type("/write secret words")`);
  const live = await open("/db#in/f/");
  await live.until(`side().includes("Live") && rows().join() === "secret"`);
  await live.close();
  await tab.go("/db#in/f/");
  await tab.until(`side().includes("Your machine is locked")`);
  await tab.picture("locked");
  if ((await tab.run(`side() + main()`)).includes("secret")) fail("a locked disk is shown");
  await tab.run(`void (navigator.credentials.get = async () => { throw new Error("The person said no"); })`);
  await tab.run(`button("Unlock").click()`);
  await tab.until(`side().includes("That didn't work. Try again.")`);
  await tab.run(`delete navigator.credentials.get`);
  await tab.until(`!!button("Unlock")`);
  await tab.run(`button("Unlock").click()`);
  await tab.until(`side().includes("Not running") && rows().join() === "secret"`);
}

async function whatIsOnlyTrueForSomeTimeSaysSo({ open }) {
  const month = (n) => Date.UTC(2030, n, 15, 12), did = (number) => ({ number, at: month(0), who: "The desk", what: "priced the deal" });
  const version = (number, from, to, look) => ({ name: "deal/7", number, from, to, bytes: look.length, look, is: "kept" });
  const today = version(8, month(0), month(1), "premium 35"), planned = version(8, month(1), null, "premium 40"), before = version(7, month(0), month(1), "premium 31");
  const shown = {
    overview: { last: 8, at: month(0), oldest_transaction: 1, known_since: 1, used_bytes: 1, room_bytes: 4, kinds: [{ begins_with: "deal/", called: "Deals", icon: "banknote", how_many: 1, only_saved_until: null }] },
    transactions: { rows: [did(8)], has_more: false },
    value: { version: today, about: "", content: { text: "premium 35", bytes_left_out: 0 } },
    history: { rows: [today, planned, before].map((v) => ({ number_and_from: v.number + " " + v.from, version: v, by: did(v.number) })), has_more: false },
  };
  const [, channel] = fs.readFileSync(path.join(folderOfTheWebsite, "worker.js"), "utf8").match(/UNDERSTAND_US = "([^"]+)"/);
  const machine = await open("/worker.js");
  await machine.run(`void (() => {
    const shown = ${JSON.stringify(shown)}, others = new BroadcastChannel(${JSON.stringify(channel)});
    navigator.locks.request("frde_os", () => new Promise(() => {}));
    others.onmessage = ({ data }) => {
      const ask = data.note && JSON.parse(data.note).ask, what = ask && (typeof ask.question === "string" ? ask.question : Object.keys(ask.question)[0]);
      if (ask && ask.seen !== 8) others.postMessage({ note: JSON.stringify({ told: { tab: ask.tab, n: ask.n, looked: { upto: 8, shown: { [what]: shown[what] } } } }) });
    };
  })()`);
  const db = await open("/db#thing/deal/7");
  await db.until(`versions().join() === "premium 35,premium 40,premium 31"`);
  const times = await db.run(`all("[aria-label=History] tbody tr").map((r) => [...r.cells].slice(-2).map((c) => c.textContent.split(" ")[0]).join(" to "))`);
  if (!(await db.run(`side()`)).includes("Deals") || (await db.run(`side()`)).includes("Files")) fail("the kinds aren't those of the database");
  if (times.join("; ") !== "2030-01-15 to 2030-02-15; 2030-02-15 to ; 2030-01-15 to 2030-02-15") fail(`the times are ${times.join("; ")}`);
  await db.picture("planned");
  await db.cdp("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 2, mobile: true });
  await db.cdp("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "dark" }] });
  await db.picture("planned-on-a-phone-at-night");
  const isWiderThanThePhone = `document.documentElement.scrollWidth > innerWidth`;
  if (await db.run(isWiderThanThePhone)) fail("it's wider than a phone");
  await db.run(`location.hash = ""`);
  await db.until(`rows().length === 1 && !document.querySelector(".data-pane")`);
  await db.picture("events-on-a-phone-at-night");
  await db.run(`button("Sidebar").click()`);
  await db.until(`document.querySelector(".data-sidebar").getBoundingClientRect().left === 0`);
  await db.picture("on-a-phone-at-night");
  if (await db.run(isWiderThanThePhone)) fail("its first page is wider than a phone");
  await db.run(`all(".data-go").find((a) => a.textContent.startsWith("Events")).click()`);
  await db.until(`document.querySelector(".data-sidebar").getBoundingClientRect().right <= 0`);
  if (db.said.length) fail(`the page of the database says ${db.said}`);
}

async function whileALongAnswerComesItSaysThatItListens({ open, anotherComputer }) {
  const { heard } = anotherComputer;
  const db = await open("/linked/db#all"), heardSoon = async (is) => {
    for (const end = Date.now() + 120_000; !heard.some(is); await pause(20)) if (Date.now() > end) fail(`the other computer only heard ${JSON.stringify(heard)}`);
    return heard.find(is);
  };
  const { ask } = await heardSoon((note) => note.ask?.question === "overview");
  const overview = { last: 8, at: 1, oldest_transaction: 1, known_since: 1, used_bytes: 1, room_bytes: 4, kinds: [{ begins_with: "deal/", called: "Deals", icon: "banknote", how_many: 7, only_saved_until: null }] };
  const answer = JSON.stringify({ told: { tab: ask.tab, n: ask.n, looked: { upto: 8, shown: { overview } } } }), a = Math.floor(answer.length / 4);
  for (const part of [0, 1, 2]) anotherComputer.say(answer.slice(part * a, (part + 1) * a));
  const { got } = await heardSoon((note) => note.got);
  if (got.tab !== ask.tab) fail("it doesn't say who listens");
  await pause(300);
  if (heard.filter((note) => note.got).length !== 1) fail("it says that it listens for each part");
  if ((await db.run(`side()`)).includes("Deals")) fail("it shows an answer that hasn't come yet");
  anotherComputer.say(answer.slice(3 * a) + "\n");
  await db.until(`side().includes("Live") && side().includes("Deals")`);
  const { ask: again } = await heardSoon((note) => note.ask?.question === "overview" && note.ask.seen === 8);
  const [deals] = overview.kinds, later = { ...overview, last: 9, kinds: [{ ...deals, begins_with: "account/", called: "Accounts" }, { ...deals, called: "Trades" }] };
  anotherComputer.say(JSON.stringify({ told: { tab: again.tab, n: again.n, looked: { upto: 9, shown: { overview: later } } } }) + "\n");
  await db.until(`all(".data-fold > button").map((b) => b.querySelector("span").textContent).join() === "Browse,Accounts,Trades"`);
  if (!(await db.run(`all(".data-fold > button")[0].ariaExpanded === "true"`))) fail("the list of all begins folded");
  await heardSoon((note) => note.ask?.question.things?.under === "account/");
}

function thePageAndTheMachineMeanTheSame() {
  const read = (file) => fs.readFileSync(new URL(file, import.meta.url), "utf8");
  const [machine, forms, page, asksIt] = ["../../harness/src/look.frde", "../../../frde-db/page/src/questions.frde", "../db/machine.frde", "../page/db.html"].map(read);
  const [ofAScreen, ofAViewer] = [["../src/tabs.frde", /SAYS_THAT_IT_STILL_LISTENS_EVERY_MS: u64 = ([\d_]+)/], ["../page/look.js", /EVERY_MS_WHILE_A_LONG_ANSWER_COMES = ([\d_]+)/]].map(([file, says]) => read(file).match(says)[1]);
  if (ofAScreen !== ofAViewer) fail(`a screen says that it listens every ${ofAScreen} ms, and this page every ${ofAViewer}`);
  const names = (fields) => [...fields.matchAll(/(\w+): /g)].map((m) => m[1]).join();
  const structs = (text) => Object.fromEntries([...text.matchAll(/pub struct (\w+)(?:<T>)? \{\n([^}]*)\}/g)].map((m) => [m[1], names(m[2].replace(/\/\/.*/g, ""))]));
  const [ofTheMachine, ofThePage] = [structs(machine), structs(forms)];
  if (Object.keys(ofThePage).length < 9) fail("the page has fewer structs than it needs");
  for (const [name, fields] of Object.entries(ofThePage)) if (ofTheMachine[name] !== fields) fail(`${name} is ${ofTheMachine[name]} for the machine and ${fields} for the page`);
  const given = new Function(`return ${asksIt.match(/const GIVEN = (\{.*\});/)[1]}`)();
  for (const [what, fields] of Object.entries(given)) {
    const variant = what[0].toUpperCase() + what.slice(1);
    const [, asked = ""] = machine.match(new RegExp(`\\n    ${variant}(?: \\{([^}]*)\\})?,`));
    const [, said] = page.match(new RegExp(`fn ${what}\\(place: Place, seen: Seen(.*?)\\) ->`));
    if (names(asked) !== fields.join() || names(said) !== fields.join()) fail(`${what}: the machine is asked ${names(asked)}, the page says ${names(said)}, and db.html gives ${fields}`);
  }
}
thePageAndTheMachineMeanTheSame();

const parts = { whileALongAnswerComesItSaysThatItListens, whatIsOnlyTrueForSomeTimeSaysSo, itFollowsTheMachineAndGoesOnWithoutIt, aLockedDiskOnlyOpensWithThePasskey };
const how = await Promise.allSettled(Object.entries(parts).map(([part, does]) => inABrowser(part, does)));
const wrong = how.filter((h) => h.status === "rejected");
wrong.forEach((h) => console.error(h.reason));
if (!wrong.length) console.log("the page of the database follows the machine, reads the disk without it, changes nothing, and opens no lock without its passkey");
process.exit(wrong.length ? 1 : 0);
