// Whether a program that serves a page holds against whoever is there: a-program.mjs <the program>
import { spawn } from "node:child_process";
import { createHash, createPublicKey, verify } from "node:crypto";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";

// The second one can have so little memory that it can't answer all who come at once.
const own = fs.mkdtempSync(path.join(os.tmpdir(), "frde-program-"));
const [program, file, small_file] = [path.resolve(process.argv[2]), path.join(own, "a"), path.join(own, "b")];
const server = spawn(program, [file, "framed"], { stdio: ["ignore", "pipe", "pipe"] });
const small = spawn("sh", ["-c", 'ulimit -v 1000000; exec "$0" "$1"', program, small_file], { stdio: ["ignore", "pipe", "inherit"] });
let complained = "";
server.stderr.on("data", (b) => (complained += b));
const ended = new Promise((f) => server.on("exit", f));
const port_of = (s) => new Promise((f) => s.stdout.once("data", (b) => f(Number(b))));
const [port, small_port] = await Promise.all([server, small].map(port_of));
const here = `127.0.0.1:${port}`;
let bad = 0;
const is = (what, a, b) => { if (JSON.stringify(a) !== JSON.stringify(b)) { bad++; console.log(`${what}: ${JSON.stringify(a)?.slice(0, 300)} and not ${JSON.stringify(b)}`); } };
const sleep = (ms) => new Promise((f) => setTimeout(f, ms));

// All that comes back until the other side closes, or nothing more is said for a moment.
const raw = (text, { quiet = 0, ends = false, to = { port, host: "127.0.0.1" } } = {}) => new Promise((f) => {
  const s = net.connect(to);
  let all = "", timer;
  const over = () => { clearTimeout(timer); s.destroy(); f(all); };
  s.on("data", (b) => { all += b.toString("latin1"); if (quiet) { clearTimeout(timer); timer = setTimeout(over, quiet); } });
  s.on("close", over).on("error", () => {});
  s.write(Buffer.from(text, "latin1"));
  if (ends) s.end();
});
const statuses = (all) => [...all.matchAll(/HTTP\/1\.1 (\d+) /g)].map((m) => Number(m[1]));
const only_status = async (text) => statuses(await raw(text));
const get = (more = "", at = "/hello") => `GET ${at} HTTP/1.1\r\nhost: ${here}\r\n${more}connection: close\r\n\r\n`;
const post = (at, body, more = "content-type: application/json\r\n") => `POST ${at} HTTP/1.1\r\nhost: ${here}\r\n${more}content-length: ${Buffer.byteLength(body)}\r\nconnection: close\r\n\r\n${body}`;
const call = async (name, body, more) => { const a = await raw(post(`/_call/a-program.${name}`, body, more)); return [statuses(a)[0], a.split("\r\n\r\n")[1]]; };

const written_wrong = async () => {
  for (const [what, text] of Object.entries({
    "no version": `GET /\r\nhost: ${here}\r\n\r\n`,
    "another version": `GET / HTTP/2.0\r\nhost: ${here}\r\n\r\n`,
    "two spaces": `GET  / HTTP/1.1\r\nhost: ${here}\r\n\r\n`,
    "a small method": `get / HTTP/1.1\r\nhost: ${here}\r\n\r\n`,
    "no method": ` / HTTP/1.1\r\nhost: ${here}\r\n\r\n`,
    "a whole address": `GET http://evil.example/ HTTP/1.1\r\nhost: ${here}\r\n\r\n`,
    "a byte that is no letter in the address": `GET /\x80 HTTP/1.1\r\nhost: ${here}\r\n\r\n`,
    "a space before the colon": `GET / HTTP/1.1\r\nhost: ${here}\r\ncontent-length : 5\r\n\r\n`,
    "a line that goes on": `GET / HTTP/1.1\r\nhost: ${here}\r\nx: a\r\n b\r\n\r\n`,
    "a header without a name": `GET / HTTP/1.1\r\nhost: ${here}\r\n: a\r\n\r\n`,
    "no colon": `GET / HTTP/1.1\r\nhost: ${here}\r\nhello\r\n\r\n`,
    "a line that only has half an end": `GET / HTTP/1.1\r\nhost: ${here}\r\nx: a\ncontent-length: 5\r\n\r\n`,
    "the other half": `GET / HTTP/1.1\r\nhost: ${here}\r\nx: a\rb\r\n\r\n`,
    "a zero": `GET / HTTP/1.1\r\nhost: ${here}\r\nx: a\0b\r\n\r\n`,
    "two lengths": `POST /hello HTTP/1.1\r\nhost: ${here}\r\ncontent-length: 5\r\ncontent-length: 6\r\n\r\nhello!`,
    "the same length twice": `POST /hello HTTP/1.1\r\nhost: ${here}\r\ncontent-length: 5\r\ncontent-length: 5\r\n\r\nhello`,
    "a length with a sign": `POST /hello HTTP/1.1\r\nhost: ${here}\r\ncontent-length: +5\r\n\r\nhello`,
    "a list of lengths": `POST /hello HTTP/1.1\r\nhost: ${here}\r\ncontent-length: 5, 5\r\n\r\nhello`,
    "a length that no number holds": `POST /hello HTTP/1.1\r\nhost: ${here}\r\ncontent-length: 99999999999999999999999\r\n\r\nhello`,
  })) is(what, await only_status(text), [400]);
  is("a length in pieces too", await only_status(`POST /hello HTTP/1.1\r\nhost: ${here}\r\ncontent-length: 5\r\ntransfer-encoding: chunked\r\n\r\n0\r\n\r\nGET /hello HTTP/1.1\r\nhost: ${here}\r\n\r\n`), [411]);
  is("a long head", await only_status(`GET / HTTP/1.1\r\nhost: ${here}\r\nx: ${"a".repeat(40000)}\r\n\r\n`), [431]);
  is("a head without an end", await only_status(`GET / HTTP/1.1\r\nhost: ${here}\r\nx: ${"a".repeat(40000)}`), [431]);
  is("a long body", await only_status(`POST /hello HTTP/1.1\r\nhost: ${here}\r\ncontent-length: 2097153\r\n\r\n`), [413]);
  const taken = await raw(get("", "/taken"));
  is("another status with why", [statuses(taken), taken.endsWith("someone else has it")], [[409], true]);
  is("one that is as long as it may be", await only_status(post("/hello", "a".repeat(2 << 20))), [200]);
  const junk = await Promise.all(Array.from({ length: 60 }, (_, i) => raw(Array.from({ length: 40 + i * 7 }, (_, k) => String.fromCharCode((i * 131 + k * k * 17 + k) % 256)).join("") + "\r\n\r\n", { ends: true })));
  is("junk", junk.every((a) => statuses(a).every((s) => s === 400)), true);
};
const frames = async (port) => (await raw(get("", "/").replace(here, `127.0.0.1:${port}`), { to: { port, host: "127.0.0.1" } })).match(/content-security-policy: .*frame-ancestors ([^;\r]*)/)?.[1];
const several = async () => {
  const one = (n) => `POST /hello?${n} HTTP/1.1\r\nhost: ${here}\r\ncontent-length: 5\r\n\r\nhello`;
  const all = await raw(one(1) + one(2) + get("", "/hello?3"));
  is("three at once", [statuses(all), all.match(/(POST|GET) \d someone \d/g)], [[200, 200, 200], ["POST 1 someone 5", "POST 2 someone 5", "GET 3 someone 0"]]);
  is("a head without a body", (await raw(get("").replace("GET", "HEAD"))).endsWith("\r\n\r\n"), true);
  is("an older one", (await raw(`GET /hello HTTP/1.0\r\nhost: ${here}\r\n\r\n`)).includes("connection: close"), true);
  is("one that waits before it sends", (await raw(`POST /hello HTTP/1.1\r\nhost: ${here}\r\nexpect: 100-continue\r\ncontent-length: 5\r\n\r\n`, { quiet: 300 })).startsWith("HTTP/1.1 100 Continue\r\n\r\n"), true);
  is("one who writes it by hand", (await raw(get("", "/wire"))).endsWith("by hand"), true);
  is("one that is said and heard at once", await raw(get("", "/both") + "hello").then((a) => [a.slice(0, 3), a.slice(-5)]), ["012", "hello"]);
  const h = await raw(get("", "/header"));
  is("a header", h.includes("x-good: c"), true);
  is("one with a line in it", await raw(get("", "/bad")).then((a) => [statuses(a), a.includes("set-cookie")]), [[500], false]);
  is("who may put it into a frame, if it says so", await frames(port), "'self'");
  is("much", (await raw(get("", "/much"))).length > 40 << 20, true);
};
const who = async () => {
  for (const host of ["evil.example", `evil.example:${port}`, "127.0.0.1", `127.0.0.1:${port}.evil.example`, `localhost.evil.example:${port}`, "", `${here}, ${here}`]) {
    is(`a page, as ${host}`, await only_status(`GET / HTTP/1.1\r\nhost: ${host}\r\n\r\n`), [421]);
    is(`a call, as ${host}`, await only_status(post("/_call/a-program.who", "[]").replace(here, host)), [421]);
  }
  is("without a name", await only_status("GET / HTTP/1.1\r\n\r\n"), [421]);
  is("two names", await only_status(`GET / HTTP/1.1\r\nhost: ${here}\r\nhost: ${here}\r\n\r\n`), [421]);
  is("its other name", await only_status(get().replace("127.0.0.1", "LocalHost")), [200]);
  const json = "content-type: application/json\r\n";
  is("a call", await call("who", "[]", `${json}authorization: me\r\n`), [200, '[0,"me"]']);
  for (const from of ["cross-site", "same-site", "none", ""]) is(`a call from ${from}`, (await call("who", "[]", `${json}sec-fetch-site: ${from}\r\n`))[0], 403);
  is("a call from here", (await call("who", "[]", `${json}sec-fetch-site: same-origin\r\n`))[0], 200);
  for (const kind of ["text/plain", "application/x-www-form-urlencoded", "multipart/form-data", "application/jsonx", "text/plain; application/json"]) is(`a call as ${kind}`, (await call("who", "[]", `content-type: ${kind}\r\n`))[0], 403);
  is("a call without a kind", (await call("who", "[]", ""))[0], 403);
  is("a call that only asks", await only_status(get("", "/_call/a-program.who")), [405]);
  for (const name of ["nothing", "who.", "Who", "%77ho", "../who", ""]) is(`a call of ${name}`, (await call(name, "[]"))[0], 404);
  const through_a_file = await raw(post("/_call/a-program.who", "[]"), { to: { path: file } });
  is("who comes through a file", through_a_file.split("\r\n\r\n")[1], JSON.stringify([0, `user ${process.getuid()} in ${process.pid}`]));
  is("and says to be someone else", (await raw(get("authorization: me\r\n"), { to: { path: file } })).includes(`user ${process.getuid()} in ${process.pid}`), true);
  is("one who may not be here, before anything is read", await only_status(`POST /_call/a-program.who HTTP/1.1\r\nhost: ${here}\r\nauthorization: nobody\r\n${json}content-length: 1000000\r\n\r\n`), [401]);
  for (const at of ["/a-program", "/a-program.page/a-program.js", "/../a-program", "//a-program.js", "/a-program.js/", "/%61-program.js", "/etc/passwd"]) is(`a file ${at}`, await only_status(get("", at)), [404]);
  is("the script", await only_status(get("", "/a-program.js?1")), [200]);
};
const values = async () => {
  const deep = (n) => `[0,"",[0],[],[${"0,0,0,[true,[0,0]],[[".repeat(n)}`;
  for (const [name, body] of [["who", ""], ["who", "[] "], ["who", "[0]"], ["who", "null"], ["who", "{}"], ["late", "[]"], ["late", '["a"]'], ["late", '["a",1,2]'], ["late", '["a",-1]'], ["late", '["a",4294967296]'], ["late", '["a",1.5]'], ["late", '["a",01]'], ["late", '["a","1"]'], ["late", '["a\n",1]'],
    ["late", '["\\x",1]'], ["late", '["\\u12",1]'], ["late", '["a,1]'], ["late", "[1,1]"], ["same", "[[[1]]]"], ["same", `[[${deep(1)}`], ["same", `[[${deep(30000)}`], ["same", "[".repeat(1000000)], ["same", `[${"[],".repeat(1000)}]`]]) is(`${name} given ${body.slice(0, 40)}`, (await call(name, body))[0], 400);
  is("half a pair of letters", await call("late", '["\\ud83d\\ude00 \\ud83d",0]'), [200, JSON.stringify([0, "😀 \ufffd came"]).replace(/[^\0-\x7f]/gu, (c) => Buffer.from(c).toString("latin1"))]);
  is("what a function refuses", await call("late", '["wrong",0]'), [200, '[1,"it went wrong"]']);
};
const follows = async () => {
  const [, first] = await call("count", "[0]");
  const [, [seen, n]] = JSON.parse(first);
  is("what is there", n, 5);
  const from = Date.now();
  is("nothing new", await call("count", `[${seen}]`), [200, first]);
  is("takes a while", Date.now() - from >= 390, true);
  const next = call("count", `[${seen}]`);
  await sleep(100);
  await call("count_more", "[]");
  is("something new comes at once", [JSON.parse((await next)[1])[1][1], Date.now() - from < 750], [6, true]);
};
const things = () => [...["task", "fd"].map((w) => fs.readdirSync(`/proc/${server.pid}/${w}`).length), fs.readFileSync(`/proc/${server.pid}/maps`, "utf8").split("\n").length];
// Someone takes only a part of a long answer, so the server waits to write when it's stopped for a moment.
const goes_on_to_write = async () => {
  const s = net.connect(port, "127.0.0.1", () => s.write(get("", "/much")));
  await new Promise((f) => s.once("readable", f));
  await sleep(200);
  // The first time it may have written a part. After that there is no room for anything.
  for (let i = 0; i < 3; i++) {
    server.kill("SIGSTOP");
    await sleep(50);
    server.kill("SIGCONT");
    await sleep(50);
  }
  let n = 0;
  for await (const b of s) n += b.length;
  is("all of an answer, also after a signal", n > 40 << 20, true);
};
const come = (many, port) => Promise.all(Array.from({ length: many }, () => new Promise((f) => { const s = net.connect(port, "127.0.0.1", () => f(s)); s.on("error", () => {}); s.on("close", () => (s.is_gone = true)); })));
const goes_on = async () => {
  const slow = call("late", '["slow",700]');
  is("several that panic", (await Promise.all(Array.from({ length: 150 }, (_, i) => (i % 2 ? call("one_of", "[9]") : raw(get("", "/panic")).then((a) => [statuses(a)[0]]))))).every((a) => a[0] === 500), true);
  is("others go on meanwhile", await slow, [200, '[0,"slow came"]']);
  is("and after it", await call("one_of", "[1]"), [200, "[0,2]"]);
  // Who only comes to take a place keeps others out for as long as they are there, and no longer.
  const all = await come(700, port);
  await sleep(300);
  is("how many can stay", all.filter((s) => !s.is_gone).length <= 512, true);
  all.forEach((s) => s.destroy());
  await sleep(300);
  is("then there is room", await only_status(get()), [200]);
  // They are gone before the server gets to them. It has to stand still for that, or it would be luck.
  server.kill("SIGSTOP");
  // A Mac lets no more than 128 wait.
  (await come(process.platform === "darwin" ? 100 : 200, port)).forEach((s) => s.resetAndDestroy());
  await sleep(100);
  server.kill("SIGCONT");
  const then = Date.now();
  is("who left early", await only_status(get()), [200]);
  is("holds nobody up", Date.now() - then < 5000, true);
  // They ask for much, and don't wait for the answer.
  for (let i = 0; i < 100; i++) await new Promise((f) => { const s = net.connect(port, "127.0.0.1", () => { s.write(get("", "/a-program.js").repeat(20), () => { s.resetAndDestroy(); f(); }); }); s.on("error", () => {}); });
  // Only Linux tells others what a program has.
  if (process.platform === "darwin") return;
  let left;
  for (let i = 0; i < 100 && (left = things(), left[0] > 4 || left[1] > 9 || left[2] > 60); i++) { await only_status(get()); await sleep(50); }
  is("what is left behind", left[0] <= 4 && left[1] <= 9 && left[2] <= 60 ? "little" : left, "little");
};
const with_little = async () => {
  // A Mac never says no to a program that wants more memory.
  if (process.platform === "darwin") { small.kill(); return; }
  is("who may put it into a frame", await frames(small_port), "'none'");
  for (let i = 0; i < 3; i++) {
    const all = await come(400, small_port);
    await sleep(200);
    is("not all have a place", all.some((s) => s.is_gone), true);
    all.forEach((s) => s.destroy());
    await sleep(200);
    is("with little memory", statuses(await raw(get().replace(here, `127.0.0.1:${small_port}`), { to: { port: small_port, host: "127.0.0.1" } })), [200]);
  }
  small.kill();
};
const too_slow = async () => {
  const from = Date.now();
  const slow = only_status(`GET / HTTP/1.1\r\nhost: ${here}\r\n`);
  // Linux wakes whoever waits when the program goes on, and that isn't the end of the time.
  await sleep(500);
  server.kill("SIGSTOP");
  await sleep(50);
  server.kill("SIGCONT");
  is("a head that never ends", await slow, [408]);
  const took = Date.now() - from;
  is("when its time is over", took > 9500 && took < 13000 ? "then" : took, "then");
};
const in_chrome = async () => {
  const chrome = spawn(process.env.CHROME ?? "google-chrome", ["--headless=new", `--user-data-dir=${own}`, "--no-first-run", "--disable-gpu", "--disable-background-networking", "--remote-debugging-port=0", `http://${here}/`], { stdio: "ignore" });
  const gone = new Promise((f) => chrome.on("exit", f));
  const at = path.join(own, "DevToolsActivePort");
  for (let i = 0; i < 400 && !(fs.existsSync(at) && fs.readFileSync(at, "utf8").includes("\n")); i++) await sleep(50);
  const [its_port] = fs.readFileSync(at, "utf8").split("\n");
  let page;
  for (let i = 0; i < 200 && !page; i++) { page = (await (await fetch(`http://127.0.0.1:${its_port}/json/list`)).json()).find((t) => t.type === "page" && t.url.includes(here)); await sleep(20); }
  const to = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((f) => (to.onopen = f));
  let n = 0;
  const waits = new Map();
  to.onmessage = ({ data }) => { const m = JSON.parse(data); waits.get(m.id)?.(m.result ?? m); };
  const send = (method, params = {}) => new Promise((f) => { waits.set(++n, f); to.send(JSON.stringify({ id: n, method, params })); });
  // What is asked while the page comes is asked of the one before it, and goes with that.
  const asks = async (expression) => {
    let r;
    for (let i = 0; i < 20 && (!r?.result?.value || r.exceptionDetails); i++) r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    return r.exceptionDetails ?? r.result?.value ?? r;
  };
  const looks = `(async () => {
    if (location.hostname === "localhost") return null;
    const all = () => ["#same", "#who", "button", "#count"].map((s) => document.querySelector("body > main " + s)?.textContent);
    const until = async (words) => { const each_came = () => { const [same, who, late, count] = all(); return same === "the same" && who && late === words && count; }; for (let i = 0; i < 400 && !each_came(); i++) await new Promise((f) => setTimeout(f, 20)); return all(); };
    const before = await until("0 came");
    document.querySelector("body > main button")?.click();
    const after = await until("1 came");
    await fetch("/_call/a-program.count_more", { method: "POST", headers: { "content-type": "application/json" }, body: "[]" });
    for (let i = 0; i < 100 && all()[3] === before[3]; i++) await new Promise((f) => setTimeout(f, 20));
    const more = all()[3], forEach = () => document.querySelector("#count-for").textContent;
    for (let i = 0; i < 100 && forEach() !== more.trim() + " for 1"; i++) await new Promise((f) => setTimeout(f, 20));
    const more_for_another = forEach();
    // Nobody looks at it, so what comes after the answer that it waits for isn't asked for until someone does.
    const look = (is) => { Object.defineProperty(document, "hidden", { value: is, configurable: true }); document.dispatchEvent(new Event("visibilitychange")); };
    const count = () => fetch("/_call/a-program.count_more", { method: "POST", headers: { "content-type": "application/json" }, body: "[]" });
    look(true);
    await count(); for (let i = 0; i < 400 && all()[3] === more; i++) await new Promise((f) => setTimeout(f, 20));
    const hidden = all()[3];
    await count(); await new Promise((f) => setTimeout(f, 600));
    const still = all()[3] === hidden;
    look(false);
    for (let i = 0; i < 200 && all()[3] === hidden; i++) await new Promise((f) => setTimeout(f, 20));
    const caught_up = [hidden, still, all()[3]].join();
    // Whoever has a lock and panics leaves half of something behind, so then all of it ends, and the page says so.
    fetch("/_call/a-program.locked", { method: "POST", headers: { "content-type": "application/json" }, body: "[9]" }).catch(() => {});
    for (let i = 0; i < 200 && all()[3] === '9'; i++) await new Promise((f) => setTimeout(f, 20));
    return [before, after, more, more_for_another, caught_up, all()[3], document.title];
  })()`;
  const inside = `(async () => {
    if (location.hostname !== "localhost") return null;
    const f = document.body.appendChild(Object.assign(document.createElement("iframe"), { src: "/inside" }));
    const q = (s) => f.contentDocument?.querySelector(s), until = async (g) => { for (let i = 0; i < 400 && !g(); i++) await new Promise((f) => setTimeout(f, 20)); return g(); };
    const press = (s) => q(s).click(), said = () => q("#said").textContent;
    await until(() => q("#where"));
    press("#hide"); const hidden = f.style.display; press("#show"); const seen = f.style.display;
    f.contentWindow.focus();
    press("#make"); await until(() => said().startsWith("new")); const made = said().split(" ");
    press("#sign"); await until(() => said().startsWith("signed")); const signed = said().split(" ");
    press("#other"); const wrong = await until(() => q("#wrong").textContent);
    f.remove();
    // As a style of a library brings them, in itself.
    const letters = await new FontFace("Ours", "url(data:font/otf;base64,${fs.readFileSync("libraries/web-ui/fonts/ui-regular-common.otf", "base64")})").load().then((l) => l.status, (e) => e.name);
    return { hidden, seen, made, signed, wrong, letters };
  })()`;
  await send("WebAuthn.enable");
  await send("WebAuthn.addVirtualAuthenticator", { options: { protocol: "ctap2", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true } });
  await send("Page.navigate", { url: `http://localhost:${port}/` });
  const p = await asks(inside);
  is("a page in a frame", [p.hidden, p.seen, p.wrong], ["none", "", "NotAllowedError"]);
  is("letters that come along in a style", p.letters, "loaded");
  const [, id, client, auth, key] = p.made ?? [], [, by, client2, auth2, signature] = p.signed ?? [], of = (s) => Buffer.from(s ?? "", "base64url");
  is("what a passkey signs", [client, client2].map((c) => { const { type, challenge, origin } = JSON.parse(of(c) + "" || "{}"); return [type, challenge, origin]; }), ["create", "get"].map((t) => [`webauthn.${t}`, "BwcH_-A", `http://localhost:${port}`]));
  const site = createHash("sha256").update("localhost").digest("hex");
  is("for which site, and that someone is there", [auth, auth2].map((a) => [of(a).subarray(0, 32).toString("hex"), of(a)[32] & 5]), [[site, 5], [site, 5]]);
  is("the same one", by === id, true);
  is("a signature that is right", key !== undefined && verify("sha256", Buffer.concat([of(auth2), createHash("sha256").update(of(client2)).digest()]), createPublicKey({ key: of(key), format: "der", type: "spki" }), of(signature)), true);
  // Another site puts it into a frame. What says nothing of frames is there to see that this would show it.
  await send("Page.navigate", { url: `http://${here}/header` });
  await asks(`(async () => {
    if (location.pathname !== "/header") return null;
    await Promise.all(["hello", "inside"].map((at) => new Promise((f) => document.body.appendChild(Object.assign(document.createElement("iframe"), { src: "http://localhost:${port}/" + at, onload: f })))));
    return true;
  })()`);
  const framed = (await (await fetch(`http://127.0.0.1:${its_port}/json/list`)).json()).filter((t) => t.type === "iframe");
  const is_there = (t) => new Promise((f) => {
    const to = new WebSocket(t.webSocketDebuggerUrl);
    to.onopen = () => to.send(JSON.stringify({ id: 1, method: "Runtime.evaluate", params: { expression: "location.href" } }));
    to.onmessage = ({ data }) => { to.close(); f(JSON.parse(data).result.result.value === t.url); };
  });
  is("what another site can frame", await Promise.all(["hello", "inside"].map((at) => framed.find((t) => t.url === `http://localhost:${port}/${at}`)).map((t) => t && is_there(t))), [true, false]);
  await send("Page.navigate", { url: `http://${here}/` });
  const said = await asks(looks);
  is("the page", said, [["the same", "someone", "0 came", "6"], ["the same", "someone", "1 came", "6"], "7", "7 for 1", "8,true,9", "9 but nobody is there", "Someone's page"]);
  chrome.kill();
  await gone;
  fs.rmSync(own, { recursive: true, force: true, maxRetries: 9 });
};
await Promise.all([written_wrong().then(several).then(who).then(values).then(follows).then(goes_on_to_write).then(goes_on), too_slow(), with_little()]);
await in_chrome();
is("what else it complained of", complained.replaceAll(/panicked at [^ ]*\/(a-program|serve).frde:\d+:\n(on purpose|a line break in `x-bad` would begin another header, or another answer|index out of bounds: the len is 3 but the index is 9)\n/g, ""), "");
is("a panic with a lock", await Promise.race([ended, sleep(5000)]), 101);
server.kill();
process.exit(bad ? 1 : 0);
