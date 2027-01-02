// An app and its server, in the app or elsewhere, and a server that lies: node asks_app.mjs <compiler> <folder with letters.css> <app of Groceries.frde>
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import tls from "node:tls";

const [frde, folder, own] = process.argv.slice(2), letters = fs.readFileSync(path.join(folder, "letters.css"), "utf8");
const mac = process.platform === "darwin", groceries = "examples/app/Groceries.frde";
let bad = 0;
const is = (what, yes, saw) => { if (!yes && ++bad) console.error(`${what}: ${saw}`); };
const program_of = (app) => mac ? `${app}.app/Contents/MacOS/${path.basename(app)}` : app;
const style_of = (app) => mac ? `${app}.app/Contents/Resources/page.css` : `${app}.css`;
const home = (name) => { const at = path.join(folder, name); fs.mkdirSync(at, { recursive: true }); return at; };
// WHY: the name of a socket can only have about a hundred letters, and a checkout can be anywhere.
const short = fs.mkdtempSync(path.join(os.tmpdir(), "a-")), numbers = [], temporary = (at) => { const name = path.basename(at); if (!numbers.includes(name)) numbers.push(name); const t = path.join(short, `${numbers.indexOf(name)}`); fs.mkdirSync(t, { recursive: true }); return t; };
const ended = (child) => new Promise((done) => child.exitCode !== null || child.signalCode !== null ? done() : child.once("exit", done));
const soon = async (yes, most = 8000) => { for (const until = Date.now() + most; !yes() && Date.now() < until;) await new Promise((r) => setTimeout(r, 20)); return yes(); };
const free_port = () => new Promise((done) => { const s = net.createServer().listen(0, "127.0.0.1", () => { const { port } = s.address(); s.close(() => done(port)); }); });
const all = [];
process.on("exit", () => { all.forEach((c) => c.kill("SIGKILL")); fs.rmSync(short, { recursive: true, force: true }); });

class App {
  constructor(app, at, ...first) {
    this.child = spawn(program_of(app), ["--script"], { env: { ...process.env, HOME: at, TMPDIR: temporary(at) } });
    all.push(this.child);
    this.out = ""; this.err = "";
    this.child.stdout.on("data", (d) => { this.out += d; });
    this.child.stderr.on("data", (d) => { this.err += d; });
    this.child.stdin.on("error", () => {});
    this.says_so_far = 0;
    this.tell("size 500 600 1");
    this.tell(...(first.length ? first : ["mistakes"]));
  }
  tell(...lines) { this.child.stdin.write(lines.join("\n") + "\n"); }
  async says(...lines) {
    this.tell(...lines, "says");
    const nth = ++this.says_so_far, said = () => this.out.split("\n").slice(0, -1).filter((l) => l.startsWith("says "));
    await soon(() => said().length >= nth || this.child.exitCode !== null, 15_000);
    return said()[nth - 1] ?? `nothing, ended with ${this.child.exitCode} ${this.child.signalCode} ${this.err.slice(0, 300)}`;
  }
  // WHY: what a server answers takes as long as it takes, and on a busy computer longer.
  async until(what, ...lines) { let said = await this.says(...lines); for (let n = 0; n < 60 && !what.test(said); n++) said = await this.says("wait 100"); return said; }
  add(name) { return ["press input", `write ${name}`, "key Enter"]; }
  async close() { this.child.stdin.end(); const late = setTimeout(() => this.child.kill("SIGKILL"), 20_000); await ended(this.child); clearTimeout(late); }
}

async function inside() {
  const at = home("inside"), rooms = () => fs.readdirSync(temporary(at)), pid = (of) => spawnSync("ps", ["-A", "-o", "pid=,ppid=,comm="], { encoding: "utf8" }).stdout.split("\n").map((l) => l.trim().split(/\s+/)).find((l) => +l[1] === of.child.pid)?.[0];
  const a = new App(own, at);
  let said = await a.until(/1 left.*Milk/, "wait 100", ...a.add("Milk"));
  is("what the server in the app keeps", /1 left.*Milk/.test(said), said);
  const room = path.join(temporary(at), rooms()[0] ?? "");
  is("nobody else may open where it listens", rooms().length === 1 && (fs.statSync(room).mode & 0o777) === 0o700, `${rooms()}`);
  const b = new App(own, at);
  await soon(() => b.err.includes("open already"));
  is("two never keep the same folder", b.err.includes("this app is open already"), b.err);
  await b.close();
  process.kill(+pid(a), "SIGKILL");
  said = await a.until(/2 left.*Bread/, "wait 1500", ...a.add("Bread"));
  is("another server begins when the one in the app ended", /2 left.*Milk.*Bread/.test(said), said);
  const kept = () => fs.readdirSync(at, { recursive: true }).filter((f) => f.endsWith("Groceries.json")).map((f) => fs.readFileSync(path.join(at, f), "utf8")).join();
  is("and keeps what comes", await soon(() => kept().includes("Bread")), kept());
  const server = pid(a);
  a.child.kill("SIGKILL");
  // WHY: one that ended stays in the list until someone asks how, and in a closed folder nobody does.
  const ended_unasked = () => fs.existsSync("/proc/self/stat") && / Z /.test(fs.readFileSync(`/proc/${server}/stat`, "utf8"));
  const is_gone = () => { try { process.kill(+server, 0); return ended_unasked(); } catch { return true; } };
  is("the server ends with the app, however that ended", server && await soon(() => is_gone() && rooms().length === 0), `${server} ${is_gone()} ${rooms()}`);
  const c = new App(own, at);
  said = await c.until(/2 left/, "wait 100");
  is("what was kept is there when it's opened again", /2 left.*Milk.*Bread/.test(said), said);
  await c.close();
}

async function elsewhere() {
  const port = await free_port(), [far, server] = ["far", "groceries"].map((n) => path.join(folder, n));
  const ui = "frde_web_ui=libraries/web-ui/src/lib.frde";
  const builds = (...words) => new Promise((done) => { const c = spawn(frde, ["build", "--all", ...words]); let said = ""; c.stderr.on("data", (d) => { said += d; }); c.on("exit", (code) => { is(`${words[0]} is made`, code === 0, said.slice(0, 600)); done(); }); });
  await Promise.all([builds("--serve", ui, groceries, "-o", server), builds("--app", "--asks", `http://127.0.0.1:${port}`, ui, groceries, "-o", far)]);
  fs.appendFileSync(style_of(far), letters);
  const begin = () => { const c = spawn(server, [`${port}`], { cwd: home("server"), stdio: "ignore" }); all.push(c); return c; };
  let s = begin();
  const [a, b] = [new App(far, home("a")), new App(far, home("b"))];
  let said = await a.until(/1 left.*Eggs/, "wait 300", ...a.add("Eggs"));
  is("an app that asks elsewhere", /1 left.*Eggs/.test(said), said);
  said = await b.until(/Eggs/);
  is("another app sees it", /1 left.*Eggs/.test(said), said);
  await a.says(...a.add("Jam"));
  said = await b.until(/Jam/);
  is("and hears of the next one, unasked", /2 left.*Jam/.test(said), said);
  is("a browser gets the same as a page", (await fetch(`http://127.0.0.1:${port}/`)).status === 200, "");
  s.kill("SIGKILL");
  await ended(s);
  said = await b.says("wait 4500");
  is("that nobody is there is said", said.includes("Not connected") && said.includes("Jam"), said);
  said = await b.until(/can't be reached/, ...b.add("Lost"));
  is("and what couldn't be done isn't shown", said.includes("The server can't be reached") && !said.includes("Lost"), said);
  s = begin();
  said = await b.until(/Jam(?!.*Not connected)/, "wait 1200");
  is("it connects again by itself", said.includes("Jam") && !said.includes("Not connected"), said);
  await Promise.all([a.close(), b.close()]);
  s.kill("SIGKILL");
  await ended(s);
  await lies(far, port);
}

async function lies(far, port) {
  let answers = () => "", wires = () => "";
  const ok = (body) => `HTTP/1.1 200 OK\r\ncontent-length: ${body.length}\r\n\r\n${body}`;
  const asked = [];
  let its_name = "", flood = false;
  const liar = net.createServer((c) => {
    c.on("error", () => {});
    c.once("data", (d) => {
      const is_wire = `${d}`.startsWith("GET /_shared");
      asked.push(is_wire);
      its_name = is_wire ? /&([^=&]+)=/.exec(`${d}`)[1] : its_name;
      for (const part of [is_wire ? wires() : answers()].flat()) c.write(part);
      if (is_wire && flood) { const b = Buffer.concat(Array(500).fill(says("[]"))), goes_on = () => { while (!c.destroyed && c.write(b)); }; c.on("drain", goes_on); goes_on(); }
      if (!is_wire) c.end();
    });
  });
  await new Promise((done) => liar.listen(port, "127.0.0.1", done));
  const opens = "HTTP/1.1 101 Switching Protocols\r\nupgrade: websocket\r\n\r\n";
  const frame = (b, first = 0x81) => { b = Buffer.from(b); const h = b.length < 126 ? [first, b.length] : b.length < 65536 ? [first, 126, b.length >> 8, b.length & 255] : [first, 127, 0, 0, 0, 0, ...[24, 16, 8, 0].map((s) => b.length >> s & 255)]; return Buffer.concat([Buffer.from(h), b]); };
  const says = (is, changes = "[]", seen = 5) => frame(`["${its_name}",${seen},${is},${changes}]`), item = `[1,"Lie",false]`;
  const wrong_wires = {
    "no head": "x".repeat(100), "a head without an end": `HTTP/1.1 101 a\r\n${"a".repeat(1 << 20)}`, "another page": ok("hello"), "nothing at all": "",
    "what isn't JSON": [opens, frame("nonsense")], "a number for a list": () => says("7"), "a number for a name": () => says(`[[1,7,false]]`), "one thing too few": () => says(`[[1,"Lie"]]`), "one thing too many": () => says(`[[1,"Lie",false,1]]`), "what has names": () => says(`[{"id":1,"name":"Lie","is_done":false}]`),
    "more after the end": () => says(`[${item}]`, "[],1"), "changes that are none": () => says(`[${item}]`, `["a"]`), "another name": () => frame(`["Other",5,[${item}],[]]`),
    "a number too large": () => says(`[${item}]`, "[]", "9".repeat(40)), "what ends too soon": () => frame(`["${its_name}",5,`), "what is no text": [opens, frame(Buffer.from([0xff, 0xfe, 0x22]))],
    "what goes deep": () => says("[".repeat(3_000_000)), "a text that never ends": () => frame(`["${its_name}",5,[[1,"`), "what only a browser says": [opens, Buffer.from([0x81, 0x85, 1, 2, 3, 4, 5, 6, 7, 8, 9])],
    "longer than all there is": [opens, Buffer.from([0x81, 127, 255, 255, 255, 255, 255, 255, 255, 255, 1])], "more in pieces than an app can hold": [opens, frame("[", 1), Buffer.from([0x80, 127, 0, 0, 0, 0, 16, 0, 0, 0, 1])], "a pong of nothing and a kind that isn't there": [opens, frame("", 0x8a), frame("a", 0x8f), frame("a", 0x80)],
  };
  for (const [what, w] of Object.entries(wrong_wires)) {
    wires = () => typeof w === "function" ? [opens, w()].flat() : w;
    const x = new App(far, home("lies"));
    const said = await x.says("wait 250");
    is(`a wire that says ${what}`, said.startsWith("says Groceries") && !said.includes("Lie"), said);
    const goes_on_waiting = ["no head", "nothing at all", "a pong of nothing and a kind that isn't there"].includes(what);
    is(`the app doesn't believe ${what}`, goes_on_waiting || x.err.includes("not connected to the server"), x.err);
    await x.close();
    is(`an app that heard ${what} ends well`, x.child.exitCode === 0, `${x.child.exitCode} ${x.child.signalCode} ${x.err.slice(0, 300)}`);
  }
  wires = () => [opens, says(`[[1,"Truth",false]]`)];
  const right = new App(far, home("lies")), shown = await right.until(/Truth/);
  is("what is right is shown, or all of these would be refused for another reason", /1 left.*Truth/.test(shown), shown);
  await right.close();
  flood = true;
  wires = () => opens;
  // WHY: what is gone is only given back where nobody looks for mistakes.
  const floods = new App(far, home("lies"), "says"), memory = () => +spawnSync("ps", ["-o", "rss=", "-p", `${floods.child.pid}`], { encoding: "utf8" }).stdout / 1024;
  floods.says_so_far++;
  await floods.says("wait 300");
  const had = memory();
  for (let n = 0; n < 4; n++) {
    const since = Date.now(), said = await floods.says("wait 300");
    is("a server that never stops talking doesn't stop the window", said.startsWith("says Groceries0 left") && Date.now() - since < 5000, `${said} after ${Date.now() - since} ms`);
  }
  const has = memory();
  is("nor does it fill the memory", had > 1 && has < had + 32, `${had} MB, and then ${has} MB`);
  await floods.close();
  is("and the window still closes", floods.child.exitCode === 0, floods.child.exitCode);
  flood = false;
  for (const [what, w] of [["ends well", [opens, frame(Buffer.from([3, 232]), 0x88)]], ["says nonsense", [opens, frame("nonsense")]]]) {
    wires = () => w;
    asked.length = 0;
    const x = new App(far, home("lies"));
    const said = await x.until(/Not connected/, "wait 3500");
    is(`a wire that opens and ${what} is no connection`, said.includes("Not connected"), said);
    is(`one that ${what} isn't asked without a pause`, asked.length > 1 && asked.length < 12, asked.length);
    await x.close();
  }
  asked.length = 0;
  const x = new App(far, home("lies"));
  wires = () => "";
  for (const [what, a, why] of [
    ["nothing", "", /can't be reached/], ["no number", "HTTP/1.1 abc\r\n\r\n", /can't be reached/], ["no length", "HTTP/1.1 200 OK\r\n\r\n", /can't be reached/],
    ["less than it says", "HTTP/1.1 200 OK\r\ncontent-length: 500\r\n\r\n[", /can't be reached/], ["a size that is none", "HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\nzz\r\n", /can't be reached/],
    ["more than an app can hold", "HTTP/1.1 200 OK\r\ncontent-length: 268435457\r\n\r\n[", /can't be reached/], ["more in chunks than an app can hold", "HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n1\r\n[\r\n10000000\r\n", /can't be reached/],
    ["a length below nothing", "HTTP/1.1 200 OK\r\ncontent-length: -1\r\n\r\n", /can't be reached/], ["a chunk that is longer", "HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n1\r\nabc\r\n0\r\n\r\n", /can't be reached/],
    ["what isn't JSON", ok("nonsense"), /don't fit together/], ["the right thing and more", ok("null]"), /don't fit together/], ["a number for a text", ok("5"), /don't fit together/],
    ["what goes deep", ok("[".repeat(3_000_000)), /don't fit together/], ["that it broke", "HTTP/1.1 500 Oh\r\ncontent-length: 0\r\n\r\n", /couldn't do this/],
  ]) {
    answers = () => a;
    const said = await x.until(why, "press form", ...x.add("Salt"));
    is(`an answer with ${what}`, why.test(said) && !said.includes("Salt"), said);
    is("a change is never sent twice", asked.filter((w) => !w).length === 1, asked.length);
    asked.length = 0;
  }
  const given = JSON.stringify(`no \u0000\u0007<b>"`);
  answers = () => ok(given);
  const said = await x.until(/<b>/, ...x.add("Salt"));
  is("what a server says is only text", said.includes(`<b>"`), said);
  await x.close();
  is("an app that heard all of that ends well", x.child.exitCode === 0, `${x.child.exitCode} ${x.child.signalCode} ${x.err.slice(-300)}`);
  liar.close();
}

async function hidden() {
  const port = await free_port(), app = path.join(folder, "hidden");
  const made = spawnSync(frde, ["build", "--app", "--asks", `https://localhost:${port}`, "frde_web_ui=libraries/web-ui/src/lib.frde", groceries, "-o", app], { encoding: "utf8" });
  if (!mac) return is("only an app for a Mac can hide what it says", made.status === 2 && made.stderr.includes("only an app for a Mac"), made.stderr);
  is("an app that hides what it says is made", made.status === 0, made.stderr.slice(0, 600));
  const hello = (key, again) => {
    const again_is = Buffer.from("cf21ad74e59a6111be1d8c021e65b891c2a211167abb8c5e079e09e2c8a8339c", "hex");
    const share = again ? [0, 51, 0, 2, ...key] : [0, 51, 0, 36, ...key, 0, 32, ...Array(32).fill(9)], ends = [0, 43, 0, 2, 3, 4, ...share];
    const body = Buffer.from([3, 3, ...(again ? again_is : Array(32).fill(7)), 0, 0x13, 1, 0, ends.length >> 8, ends.length & 255, ...ends]);
    return Buffer.concat([Buffer.from([22, 3, 3, 0, body.length + 4, 2, 0, 0, body.length]), body]);
  };
  const [SAFE, NOT] = [[0x11, 0xec], [0, 29]], changes = Buffer.from([20, 3, 3, 0, 1, 1]);
  const key = path.join(folder, "key.pem"), cert = path.join(folder, "cert.pem");
  spawnSync("openssl", ["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", key, "-out", cert, "-days", "2", "-subj", "/CN=localhost"]);
  let agreed = 0;
  const real = (version) => tls.createServer({ key: fs.readFileSync(key), cert: fs.readFileSync(cert), ecdhCurve: "X25519:P-256:P-384", minVersion: version, maxVersion: version }, () => { agreed++; }).on("tlsClientError", () => {});
  const says = (...parts) => net.createServer((c) => { c.on("error", () => {}); c.once("data", () => parts.forEach((p) => c.write(p))); });
  const CANNOT_HIDE = "a quantum computer could read", ANOTHER = "the server isn't who it should be";
  for (const [what, server, why] of [
    ["a server with an old key", real("TLSv1.3"), CANNOT_HIDE], ["a server with an old way to hide", real("TLSv1.2"), ANOTHER],
    ["an old key in pieces", says(hello(NOT).subarray(0, 20), hello(NOT).subarray(20)), CANNOT_HIDE], ["an old key for the second time", says(hello(SAFE, true), changes, hello(NOT)), CANNOT_HIDE],
    ["an old key asked for", says(hello(NOT, true)), CANNOT_HIDE], ["no key", says(Buffer.from([22, 3, 3, 0, 4, 2, 0, 0, 0])), CANNOT_HIDE], ["plain words", says("HTTP/1.1 200 OK\r\n\r\n"), ANOTHER],
    ["a safe key that is none", says(hello(SAFE)), ANOTHER],
  ]) {
    await new Promise((done) => server.listen(port, "127.0.0.1", done));
    const x = new App(app, home("hides"));
    await x.says("wait 100");
    for (let n = 0; n < 30 && !x.err; n++) await x.says("wait 100");
    is(`${what} is refused`, x.err.includes(why), x.err.slice(0, 300));
    await x.close();
    is(`nothing of ${what} is left`, x.child.exitCode === 0 && fs.readdirSync(temporary("hides")).length === 0, `${x.child.exitCode} ${x.child.signalCode}`);
    server.close();
  }
  is("nobody agreed on anything that isn't safe", agreed === 0, agreed);
  await strangers(port, real);
}

// WHY: what comes with Node knows no key that is safe from a quantum computer yet. So these apps are made with a copy of our library in which an old one counts as safe, and the rest is as it is.
async function strangers(port, real) {
  const apps = await Promise.all([["stranger", 1], ["anyone", 0]].map(async ([name, checks]) => {
    const std = path.join(folder, `std-${name}`), at = path.join(std, "native/hidden_on_a_mac.frde"), app = path.join(folder, name);
    fs.cpSync("std", std, { recursive: true });
    const changed = (s, from, to) => { is(`${name} has ${from}`, s.split(from).length === 2, ""); return s.replace(from, to); };
    let s = changed(fs.readFileSync(at, "utf8"), "[0x11, 0xec];", "[0, 29];");
    if (!checks) {
      s = changed(s, "extern \"C\" {\n    fn sec_protocol", "extern \"C\" {\n    fn sec_protocol_options_set_peer_authentication_required(all: Id, yes: i8);\n    fn sec_protocol");
      s = changed(s, "        sec_protocol_options_set_tls_server_name(how, (*b).name);", "        sec_protocol_options_set_tls_server_name(how, (*b).name);\n        sec_protocol_options_set_peer_authentication_required(how, 0);");
    }
    fs.writeFileSync(at, s);
    const c = spawn(frde, ["build", "--app", "--asks", `https://localhost:${port}`, "frde_web_ui=libraries/web-ui/src/lib.frde", groceries, "-o", app], { env: { ...process.env, FRDE_STD: path.join(std, "lib.frde") } });
    let said = ""; c.stderr.on("data", (d) => { said += d; });
    await ended(c);
    is(`${name} is made`, c.exitCode === 0, said.slice(0, 500));
    return app;
  }));
  let came = 0;
  const server = real("TLSv1.3").on("secureConnection", (c) => { c.on("error", () => {}); c.once("data", () => { came++; c.end("HTTP/1.1 404 No\r\ncontent-length: 0\r\n\r\n"); }); });
  await new Promise((done) => server.listen(port, "127.0.0.1", done));
  for (const [app, why, is_told] of [[apps[0], "the server isn't who it should be", false], [apps[1], "it doesn't tell of what is shared", true]]) {
    came = 0;
    const x = new App(app, home(path.basename(app) + "-home"));
    for (let n = 0; n < 50 && !x.err; n++) await x.says("wait 100");
    is(`${path.basename(app)} and a certificate that nobody trusts`, x.err.includes(why) && came > 0 === is_told, `${came} ${x.err.slice(0, 300)}`);
    await x.close();
  }
  server.close();
}

await Promise.all([inside(), elsewhere(), hidden()]);
if (!bad) console.log("asks: an app has a server");
process.exit(bad ? 1 : 0);
