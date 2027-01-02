// Whether all who look at something that's shared see the same, also when a change is refused, undone, or the server goes away: shared.mjs <the program>
import { spawn } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";

const own = fs.mkdtempSync(path.join(os.tmpdir(), "frde-shared-"));
const program = path.resolve(process.argv[2]), folder = path.join(own, "kept"), kept = path.join(folder, "Groceries.json");
const sleep = (ms) => new Promise((f) => setTimeout(f, ms));
let bad = 0, complained = "", server, chrome, port = 0;
setTimeout(() => { console.log("it takes too long"); server?.kill("SIGKILL"); chrome?.kill("SIGKILL"); process.exit(1); }, 90000).unref();
const is = (what, a, b) => { if (JSON.stringify(a) !== JSON.stringify(b)) { bad++; console.log(`${what}: ${JSON.stringify(a)?.slice(0, 500)} and not ${JSON.stringify(b)}`); } };
const begin = async () => {
  server = spawn(program, [folder, port], { stdio: ["ignore", "pipe", "pipe"] });
  const mine = server;
  mine.ended = new Promise((f) => mine.on("exit", f));
  mine.stderr.on("data", (b) => (complained += b));
  port = Number(await new Promise((f) => { mine.stdout.once("data", (b) => f(b)); mine.on("exit", () => f(0)); })) || port;
};
const ends = async () => { server.kill("SIGKILL"); await server.ended; };
const call = (name, ...given) => ask(`${name}-change`, ...given);
const ask = async (name, ...given) => {
  const a = await fetch(`http://127.0.0.1:${port}/_call/shared.${name}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(given) });
  return a.ok ? await a.json() : a.status;
};
const of_page = (page, nth) => page * 2 ** 21 + nth;
const names = () => JSON.parse(fs.readFileSync(kept, "utf8")).items.map((i) => i.name);

// What is on disk, without a browser.
const on_disk = async () => {
  is("the first change", await call("add", of_page(1, 1), "a"), null);
  is("is saved before anyone hears of it", names(), ["a"]);
  is("one that is refused", await call("add", of_page(1, 2), "a"), "There is a already");
  is("and one with a wrong type", await call("add", of_page(1, 3), 5), 400);
  const late = call("add", of_page(2, 2), "second"), at = Date.now();
  await sleep(150);
  is("the one before it comes first", [await call("add", of_page(2, 1), "first"), await late, names()], [null, null, ["a", "first", "second"]]);
  is("as soon as it's there", Date.now() - at < 1500, true);
  is("nobody waits for ever for one that is lost", [await call("add", of_page(3, 2), "alone"), names().at(-1)], [null, "alone"]);
  const none_before = [3, 4, 2].map((n) => call("add", of_page(7, n), `late${n}`));
  await Promise.all(none_before);
  is("and then they come in their order too", names().slice(-3), ["late2", "late3", "late4"]);
  const twice = await Promise.all([2, 2, 2, 3].map((n) => call("choose", of_page(8, n), [0])));
  is("one that is sent twice is made once, and nobody waits for ever", twice.sort(), ["This was sent before", "This was sent before", null, null]);
  is("also later", await call("add", of_page(1, 1), "again"), "This was sent before");
  is("a number that no page has", [await call("add", of_page(1, 0), "none"), await call("add", 0, "none"), names().includes("none")], ["This was sent before", "This was sent before", false]);
  is("one that was skipped can still come", [await call("add", of_page(3, 1), "skipped"), await call("add", of_page(3, 1), "skipped2")], [null, "This was sent before"]);
  is("one that panics", [await call("breaks", of_page(10, 1)), await call("count", of_page(10, 2)), JSON.parse(fs.readFileSync(path.join(folder, "Lamp.json"), "utf8")).times], ["The server couldn't do this", null, 10]);
  is("something with parts", await call("choose", of_page(4, 1), [1, "milk"]), null);
  for (const [what, name] of Object.entries({ "what it's told to a page with": "Groceries-shared", "what follows from a change": "press-effect" })) is(what, (await fetch(`http://127.0.0.1:${port}/_call/shared.${name}`, { method: "POST", headers: { "content-type": "application/json" }, body: "[0,0]" })).status, 404);
  // Killed in the middle of many changes. What was answered is there, in order, and nothing is half there.
  const before = names().length, answered = [];
  const many = (async () => { for (let i = 1; ; i++) if ((await call("add", of_page(5, i), `n${i}`).catch(() => "gone")) === null) answered.push(`n${i}`); else return; })();
  while (answered.length <= 3) await sleep(20);
  await ends();
  await many;
  const there = names().slice(before);
  is("all that was answered is still there", [answered.length > 3, there.slice(0, answered.length), there.length - answered.length <= 1], [true, answered, true]);
  // As deep as it may be, in one go and step by step.
  await begin();
  const tree = (deep) => { let t = null; for (let i = 0; i < deep; i++) t = [t]; return t; };
  const grown = [];
  for (const [i, deep] of [100, 300, 330, 400, 490, 600, 700, 990].entries()) grown.push(await call("grow", of_page(11, i + 1), tree(deep)));
  is("something deep, and something too deep", [grown[0], grown.at(-1) === null], [null, false]);
  let steps = 0;
  while (steps < 1500 && (await call("deeper", of_page(12, steps + 1))) === null) steps++;
  is("it ends somewhere", steps > 0 && steps < 1500, true);
  await ends();
  await begin();
  is("and the server begins with the deepest", await call("grow", of_page(13, 1), null), null);
  await ends();
  const text = fs.readFileSync(kept, "utf8");
  // Another program knew less of it, and something that this one doesn't know.
  fs.writeFileSync(kept, text.replace(',"most":null', "").replace(/"is_done":false,/, "").replace(/^\{/, '{"old":[1,{"x":"\\u00e9"}],'));
  await begin();
  is("what is new begins empty", await call("tick", of_page(6, 1), 1), null);
  is("and what has gone is kept aside", [fs.readFileSync(kept, "utf8") === text, fs.readdirSync(folder).filter((f) => f.startsWith("Groceries.before-")).map((f) => fs.readFileSync(path.join(folder, f), "utf8").includes('"old"'))], [true, [true]]);
  await ends();
  for (const wrong of [text.slice(0, -9), text.replace('"Only"', '"Never"'), "", "{}x", "[".repeat(5000)]) {
    fs.writeFileSync(kept, wrong);
    complained = "";
    await begin();
    await Promise.race([server.ended, sleep(3000)]);
    is(`it doesn't begin with what it can't read, ${wrong.slice(-8)}`, [server.exitCode !== 0 && server.exitCode !== null, complained.includes("doesn't fit"), fs.readFileSync(kept, "utf8") === wrong], [true, true, true]);
    await ends();
  }
  fs.rmSync(folder, { recursive: true });
  complained = "";
  await begin();
};
const shakes_hands = async () => {
  const ask = (more, query = "page=1&shared.Lamp-shared=0") => new Promise((f) => {
    const s = net.connect(port, "127.0.0.1");
    let all = "";
    s.on("data", (b) => { all += b.toString("latin1"); if (all.includes("\r\n\r\n")) { s.destroy(); f(Number(all.split(" ")[1])); } }).on("error", () => f(0));
    const heads = { host: `127.0.0.1:${port}`, origin: `http://127.0.0.1:${port}`, upgrade: "websocket", connection: "keep-alive, Upgrade", "sec-websocket-version": "13", "sec-websocket-key": "dGhlIHNhbXBsZSBub25jZQ==", ...more };
    s.write(`GET /_shared?${query} HTTP/1.1\r\n${Object.entries(heads).filter((h) => h[1]).map(([n, v]) => `${n}: ${v}\r\n`).join("")}\r\n`);
  });
  is("a page of ours", await ask({}), 101);
  is("who says nothing of where it's from", await ask({ origin: null }), 403);
  is("another site", await ask({ origin: "https://evil.example" }), 403);
  is("another port", await ask({ origin: `http://127.0.0.1:${port + 1}` }), 403);
  is("no WebSocket", await ask({ upgrade: null }), 400);
  is("an older one", await ask({ "sec-websocket-version": "8" }), 400);
  is("without a key", await ask({ "sec-websocket-key": null }), 400);
  is("something that isn't shared", await ask({}, "page=1&shared.add-change=0"), 404);
  is("nothing", [await ask({}, ""), await ask({}, "page=1")], [400, 404]);
  is("who doesn't say which page", await ask({}, "shared.Lamp-shared=0"), 400);
  is("the same twice", await ask({}, "page=1&shared.Lamp-shared=0&shared.Lamp-shared=0"), 400);
  is("who may not see it", await ask({}, "page=1&shared.Lamp-shared=0&nobody=1"), 401);
};
const in_chrome = async () => {
  chrome = spawn(process.env.CHROME ?? "google-chrome", ["--headless=new", `--user-data-dir=${path.join(own, "chrome")}`, "--no-first-run", "--disable-gpu", "--disable-background-networking", "--disable-renderer-backgrounding", "--remote-debugging-port=0", "about:blank"], { stdio: "ignore" });
  const gone = new Promise((f) => chrome.on("exit", f)), at = path.join(own, "chrome/DevToolsActivePort");
  for (let i = 0; i < 400 && !(fs.existsSync(at) && fs.readFileSync(at, "utf8").includes("\n")); i++) await sleep(50);
  const [its_port] = fs.readFileSync(at, "utf8").split("\n");
  const page = async () => {
    const { webSocketDebuggerUrl } = await (await fetch(`http://127.0.0.1:${its_port}/json/new`, { method: "PUT" })).json();
    const to = new WebSocket(webSocketDebuggerUrl), waits = new Map();
    await new Promise((f) => (to.onopen = f));
    let n = 0;
    to.onmessage = ({ data }) => { const m = JSON.parse(data); if (m.method === "Runtime.exceptionThrown") console.log(m.params.exceptionDetails.exception?.description ?? JSON.stringify(m)); waits.get(m.id)?.(m.result ?? m); };
    const send = (method, params = {}) => new Promise((f) => { waits.set(++n, f); to.send(JSON.stringify({ id: n, method, params })); });
    await send("Runtime.enable");
    await send("Emulation.setFocusEmulationEnabled", { enabled: true });
    await send("Page.navigate", { url: `http://127.0.0.1:${port}/` });
    const run = async (expression) => { const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true }); return r.exceptionDetails ?? r.result?.value; };
    const text = (s) => run(`document.querySelector(${JSON.stringify(s)})?.innerText`);
    return {
      send, run, text,
      all: () => run(`[...document.querySelectorAll("li")].map((l) => l.textContent + (l.className ? "!" : "")).join()`),
      // No timer can run in between, so this is what is shown before the server has said anything.
      click: (s) => run(`(async () => { document.querySelector(${JSON.stringify(s)}).click(); for (let i = 0; i < 30; i++) await null; return [...document.querySelectorAll("li")].map((l) => l.textContent + (l.className ? "!" : "")).join() + "|" + document.querySelector("#lamp").textContent; })()`),
      type: (v) => run(`(() => { const i = document.querySelector("#name"); i.value = ${JSON.stringify(v)}; i.dispatchEvent(new Event("input")); })()`),
      becomes: async (what, s, wanted) => { let now; for (let i = 0; i < 150 && (now = await (typeof s === "string" ? text(s) : s())) !== wanted; i++) await sleep(20); is(what, now, wanted); },
    };
  };
  const [a, b] = await Promise.all([page(), page()]);
  for (const p of [a, b]) await p.becomes("what everyone sees", "#lamp", "off 0");
  is("the title was there from the start", await a.text("h1"), "Groceries");
  await a.type("milk");
  is("a change shows at once", await a.click("#add"), "milk|off  0");
  await b.becomes("and to the others", b.all, "milk");
  await a.becomes("once", a.all, "milk");
  await a.click("#add");
  is("why it can't be is next to what was pressed", await a.run(`document.querySelector("#add + went-wrong").textContent`), "There is milk already");
  await a.type("");
  await a.click("#add");
  is("only the last one", await a.run(`[...document.querySelectorAll("went-wrong")].map((e) => e.textContent).join()`), "Type a name first");
  is("two at once, in their order", await a.click("#two"), "milk,one,two|off  0");
  await b.becomes("everywhere", b.all, "milk,one,two");
  is("with the same key on both sides", await a.click("li:nth-child(2)"), "milk,one!,two|off  0");
  await b.becomes("for everyone", b.all, "milk,one!,two");
  await b.click("#only");
  await a.becomes("a kind", "#kind", "milk");
  await b.click("#these");
  await a.becomes("another kind", "#kind", "3");
  is("what has to wait doesn't show early", await a.click("#clear"), "milk,one!,two|off  0");
  await b.becomes("but then", b.all, "");

  // What follows from a change, and what was changed while it went on.
  is("what is wanted shows at once", await a.click("#on"), "|off wants on 1");
  await b.becomes("for the others too", "#lamp", "off wants on 1");
  await a.becomes("until it is so", "#lamp", "on 1");
  fs.writeFileSync(path.join(folder, "how"), "It's broken");
  await a.click("#on");
  await b.becomes("again", "#lamp", "on wants on 2");
  await b.click("#count");
  await a.becomes("and something else meanwhile", "#lamp", "on wants on 12");
  await a.becomes("only what went wrong is undone", "#lamp", "on 11");
  await b.becomes("for everyone as well", "#lamp", "on 11");
  await a.becomes("and why", "#on + went-wrong", "It's broken");
  is("only to who pressed it", await b.run(`document.querySelectorAll("went-wrong").length`), 0);
  fs.writeFileSync(path.join(folder, "how"), "panic");
  await a.click("#on");
  await a.becomes("one that breaks", "#on + went-wrong", "The server couldn't do this");
  await a.becomes("is undone as well", "#lamp", "on 11");

  // Someone who sends without a pause doesn't keep what went wrong from being undone.
  fs.writeFileSync(path.join(folder, "how"), "It's broken");
  const not_yet = path.join(folder, "not-yet");
  fs.writeFileSync(not_yet, "");
  let goes_on = true, sent = 0;
  const busy = Promise.all([16, 17, 18, 19, 20].map(async (page) => { for (let i = 1; goes_on; i++) { sent++; await call("count", of_page(page, i)); } }));
  const pressed = call("press", of_page(15, 1), false);
  while (sent < 20) await sleep(5);
  fs.rmSync(not_yet);
  const before = sent;
  is("it's undone between all the others", await Promise.race([pressed, (async () => { while (sent < before + 100) await sleep(5); return "not within a hundred others"; })()]), "It's broken");
  goes_on = false;
  await busy;
  await pressed;
  is("and only that", [JSON.parse(fs.readFileSync(path.join(folder, "Lamp.json"), "utf8")).wanted], [null]);
  is("one within another is refused, and doesn't hold up the next", await ask("within"), "The server couldn't do this");
  await a.becomes("everyone has all the others", "#lamp", `on ${11 + sent * 10}`);
  const times = 11 + sent * 10;

  // One that is only within another when it's made again, without the one that is undone.
  const wanted = () => JSON.parse(fs.readFileSync(path.join(folder, "Lamp.json"), "utf8")).wanted;
  fs.writeFileSync(not_yet, "");
  const undone = call("press", of_page(15, 2), false);
  while (wanted() === null) await sleep(5);
  is("it's fine at first", await ask("sometimes_within"), null);
  fs.rmSync(not_yet);
  is("it doesn't hold up the undo", await undone, "It's broken");
  await a.becomes("and goes with it", "#lamp", `on ${times}`);

  // What can't be undone on the disk stays for everyone.
  fs.writeFileSync(path.join(folder, "how"), "It's broken");
  // WHY: nothing in the folder can be removed once nobody writes there, so what it waits for is next to it.
  const waits_for = `${folder}-waits`;
  fs.writeFileSync(waits_for, "");
  fs.symlinkSync(waits_for, not_yet);
  await a.click("#on");
  while (wanted() === null) await sleep(5);
  fs.chmodSync(folder, 0o500);
  fs.rmSync(waits_for);
  await a.becomes("why, and that it stays", "#on + went-wrong", "It's broken, and it couldn't be undone");
  fs.chmodSync(folder, 0o700);
  fs.rmSync(not_yet);
  is("as on the disk", JSON.parse(fs.readFileSync(path.join(folder, "Lamp.json"), "utf8")).times, times + 1);
  await b.becomes("and for everyone", "#lamp", `on wants on ${times + 1}`);
  await b.click("#count");
  await a.becomes("after the next one too", "#lamp", `on wants on ${times + 11}`);

  // Without a connection.
  const ours = (await a.run(`performance.getEntriesByType("resource").length`));
  await ends();
  await a.becomes("it says so", "is-lost", "Not connected. Trying again…");
  await a.type("lost");
  await a.click("#add");
  await a.becomes("a change that can't be", "#add + went-wrong", "The server can't be reached");
  is("isn't shown any more", await a.all(), "");
  await begin();
  await call("add", of_page(9, 1), "back");
  await a.becomes("it catches up by itself", a.all, "back");
  await a.becomes("and says nothing any more", "is-lost", undefined);
  await b.becomes("in both", b.all, "back");

  // The server made a change and was gone before it could tell. The next one doesn't know any more who made what.
  await a.run(`{ const real = WebSocket; window.listens = () => { window.WebSocket = real; }; window.WebSocket = class extends real { set onmessage(f) { window.is_deaf = true; } }; }`);
  await ends();
  await begin();
  await a.becomes("one that hears nothing", () => a.run("window.is_deaf"), true);
  await a.type("unheard");
  await a.click("#add");
  for (let i = 0; i < 400 && !names().includes("unheard"); i++) await sleep(20);
  is("it's made, and told to who doesn't hear it", names().includes("unheard"), true);
  await sleep(200);
  await a.run("listens()");
  await ends();
  await begin();
  await a.becomes("ends its guess when it hears again", () => a.run(`[...document.querySelectorAll("li")].map((l) => l.textContent).join() + document.querySelectorAll("[aria-busy=true]").length`), "back,unheard0");

  // Many at once from both, and a slow way there. In the end everyone has the same, and nobody sees anything twice.
  await a.send("Network.enable");
  await a.send("Network.emulateNetworkConditions", { offline: false, latency: 120, downloadThroughput: -1, uploadThroughput: -1 });
  const many = (p, name) => p.run(`(async () => {
    const seen = window.twice = [], look = () => { const all = [...document.querySelectorAll("li")].map((l) => l.textContent); if (new Set(all).size !== all.length) seen.push(all.join()); };
    new MutationObserver(look).observe(document.querySelector("ul"), { childList: true, subtree: true, characterData: true });
    const i = document.querySelector("#name");
    for (let n = 0; n < 15; n++) { i.value = "${name}" + n; i.dispatchEvent(new Event("input")); await new Promise((f) => setTimeout(f, n % 4 * 9)); document.querySelector("#add").click(); if (n % 5 === 4) [...document.querySelectorAll("li")].at(-1).click(); }
    for (let n = 0; n < 300 && document.querySelectorAll("li").length < 32; n++) await new Promise((f) => setTimeout(f, 20));
  })()`);
  await Promise.all([many(a, "a"), many(b, "b")]);
  const now = async () => [...await Promise.all([a.all(), b.all()]), JSON.parse(fs.readFileSync(kept, "utf8")).items.map((i) => i.name + (i.is_done ? "!" : "")).join()];
  const waits = async () => (await Promise.all([a, b].map((p) => p.run(`document.querySelectorAll("[aria-busy=true]").length`)))).some((n) => n > 0);
  for (let i = 0; i < 400 && (await waits() || new Set(await now()).size > 1); i++) await sleep(20);
  is("nothing is there twice", await Promise.all([a, b].map((p) => p.run(`twice.join(" and ")`))), ["", ""]);
  const [all_a, all_b, on_disk] = await now();
  is("the same for both, and on disk", [all_a, all_b], [on_disk, on_disk]);
  is("all of them, each page's in its order", ["a", "b"].map((p) => on_disk.replaceAll("!", "").split(",").filter((n) => n.startsWith(p) && !["back", "unheard"].includes(n)).join()), ["a", "b"].map((p) => Array.from({ length: 15 }, (_, i) => p + i).join()));
  chrome.kill();
  await gone;
};
await begin();
await on_disk();
await shakes_hands();
await in_chrome();
is("an effect that is given nothing", fs.readFileSync(path.join(folder, "noted"), "utf8"), "/_call/shared.add-change");
is("the one within another is explained", complained.includes("a change of Lamp within another change, which could wait for itself\n"), true);
is("what else it complained of", complained.replaceAll(/.*panicked at [^ ]*\/shared.frde:\d+:\d*\n?(on purpose|a change of Lamp within .*)\n/g, "").replaceAll(/thread .*panicked.*\non purpose\n/g, "").replaceAll(/Lamp can't be saved: .*\n/g, ""), "");
await ends();
fs.rmSync(own, { recursive: true, force: true, maxRetries: 9 });
process.exit(bad ? 1 : 0);
