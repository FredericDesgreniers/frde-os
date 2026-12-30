// Runs the real programs for the graphics processor in Chrome, which no other test does: draws.mjs page.wasm
// Two machines get the same and have the same clock. One draws through `worker.js` with WebGL, and the other one pixels. They have
// to look the same, and all kinds of quads and orders have to come up. Chrome works out what a graphics processor would, so
// it runs anywhere. That is slow, so the pictures are small and few.
import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";

const here = path.dirname(new URL(import.meta.url).pathname);

/** Goes on in the worker, after all that is in `worker.js`. */
async function draws() {
  const MOST = 6, W = 480, H = 400, code = await WebAssembly.compileStreaming(fetch("/page.wasm"));
  const gl = new OffscreenCanvas(1, 1).getContext("webgl2", { alpha: false, antialias: false, depth: false, preserveDrawingBuffer: true });
  if (!gl) throw new Error("Chrome has no WebGL 2");
  let numbers, orders = new Set(), kinds = new Set(), compared = 0;
  // How many numbers come after each order, and which quads are drawn.
  const LONG = [4, 3, 1, 6, 6, 6, 7, 5];

  function machine(fast) {
    let w, paint;
    const m = { px: undefined, drew: false, asked: [] };
    const text = (at, n) => new TextDecoder().decode(new Uint8Array(w.memory.buffer, at, n));
    const page = {
      log: (at, n) => { if (text(at, n).includes("PANIC")) throw new Error(text(at, n)); },
      programs: (at, n) => (numbers = JSON.parse(text(at, n))),
      request: (at, n) => m.asked.push(JSON.parse(text(at, n))),
      show(at, w_, h) { m.px = new Uint32Array(w.memory.buffer, at, w_ * h); m.w = w_; m.h = h; m.drew = true; },
      paint(o, count, q, many, b, length, w_, h) {
        const { buffer } = w.memory;
        if (gl.canvas.width !== w_ || gl.canvas.height !== h) Object.assign(gl.canvas, { width: w_, height: h });
        m.w = w_; m.h = h; m.drew = true;
        m.draws(new Int32Array(buffer, o, count), new Int32Array(buffer, q, many), new Uint8Array(buffer, b, length));
      },
    };
    w = new WebAssembly.Instance(code, { page: new Proxy(page, { get: (o, k) => o[k] ?? (() => 0) }) }).exports;
    const put = (json, body = new Uint8Array()) => {
      const j = new TextEncoder().encode(json), at = w.inbox(j.length + body.length);
      new Uint8Array(w.memory.buffer, at, j.length).set(j);
      new Uint8Array(w.memory.buffer, at + j.length, body.length).set(body);
      return j.length;
    };
    let now = 1.8e12, up = 0;
    m.does = (event, body) => w.event(now, put(JSON.stringify(event), body));
    m.step = (ms) => { now += ms; up += ms; m.drew = false; w.step(now, up); };
    m.draws = (all, quads, bytes) => {
      for (let i = 0; i < all.length; i += 1 + LONG[all[i]]) {
        orders.add(all[i]);
        if (all[i] === 0) for (let k = all[i + 3]; k < all[i + 3] + all[i + 4]; k++) kinds.add(quads[k * 16 + 8]);
      }
      paint(all, quads, bytes, m.w, m.h);
    };
    m.begin = () => { w.graphics(); paint = graphics(gl, numbers); m.does({ graphics: null }); };
    w.start(put("tab"), -1, 0);
    if (fast) m.begin();
    m.does({ size: [W, H] });
    w.take(now, 7, 0, 1, 0);
    return m;
  }

  const both = [machine(true), machine(false)], [gpu, plain] = both;
  const does = (event, body) => both.forEach((m) => m.does(event, body));
  /** Lets them go on for so many pictures. The first and the last are compared, and some between them. */
  function look(what, steps, ms = 16) {
    for (let i = 0; i < steps; i++) {
      both.forEach((m) => m.step(ms));
      if (gpu.drew !== plain.drew) throw new Error(`${what}: only one of them drew, in step ${i}`);
      if (gpu.drew && (i === 0 || i === steps - 1 || i % 6 === 3)) same(`${what}, step ${i}`);
    }
  }
  function same(what) {
    const { w, h, px } = plain, its = new Uint32Array(w * h);
    if (gpu.w !== w || gpu.h !== h) throw new Error(`${what}: ${gpu.w} by ${gpu.h} instead of ${w} by ${h}`);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(its.buffer));
    const error = gl.getError();
    if (error) throw new Error(`${what}: WebGL says ${error}`);
    const seen = new Uint32Array(plain.px.buffer, px.byteOffset, w * h);
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
      const a = its[(h - 1 - y) * w + x], b = seen[y * w + x];
      const off = [0, 8, 16].map((by) => Math.abs((a >> by & 255) - (b >> by & 255)));
      if (Math.max(...off) > MOST) throw new Error(`${what}: red, green and blue are ${off} of 255 off at ${x}, ${y}`);
    }
    compared++;
  }
  const type = (words) => { for (const key of words) does({ key }); };
  const says = (words) => { does({ key: "Escape" }); look("the pill", 2); type(words); does({ key: "Enter" }); };

  look("Home", 8);
  says("/help");
  look("a page", 14);
  does({ wheel: [W / 2, 200, 0, 300] });
  look("it scrolls", 14);
  does({ key: "Agent" });
  look("the conversation", 20);
  says("/dark");
  look("the other theme", 20);
  says("make a page");
  look("it's asked", 4);
  const view = `function view() { return [
    {type: "map", name: "world", center: [48, 8], zoom: 4, height: 150},
    {type: "row", children: [{type: "button", label: "Press", action: () => {}}, {type: "icon", name: "refresh-cw", size: 20, spin: true}]},
    {type: "canvas", width: 300, height: 80, shapes: [{circle: [40, 40, 30], color: "green"}, {line: [80, 5, 290, 70], color: "red", width: 3}]},
    {type: "chart", label: "Chart", points: [1, 5, 3, 2].map((value) => ({label: "p", value}))}, {type: "input", name: "text"}] }`;
  const said = new TextEncoder().encode(JSON.stringify({ say: "Here", commands: [{ do: "view.save", name: "All", code: view }, { do: "view.open", name: "All" }], done: true }));
  // Our own server has the model.
  both.forEach((m) => m.does({ answer: { id: m.asked.find((r) => !r.url.includes("://")).id, status: 200, headers: [], truncated: false } }, said));
  look("a page with everything", 30);
  does({ pan: [W / 2, 130, 31, 17] });
  look("the map moves", 4);
  does({ zoom: [W / 2, 130, 40] });
  look("it gets closer", 24);
  does({ key: "Agent" });
  look("the conversation over it", 8);
  // As after a phone slept. The map is drawn again too, so the other one does that as well.
  gpu.begin();
  does({ size: [W - 9, H - 7] });
  look("all of it was lost", 16);
  does({ sharp: 2 });
  look("sharper", 4);

  // Only a picture from elsewhere is loaded, and a visitor of the website gets none. Two pixels say that it works: red, and a green that can be half seen through.
  const id = 9e8, list = [1, id, 2, 1, 4, id, 0, 0, 2, 1, 0, 0, 0, id, 0, 1, 2, id];
  gpu.draws(Int32Array.from(list), Int32Array.of(0, 0, 2, 1, 0, 0, 2, 1, 6, 0, 256, 0, 0, 0, 0, 0), Uint8Array.of(255, 0, 0, 255, 0, 200, 0, 128));
  const two = new Uint8Array(8);
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  gl.readPixels(0, gl.canvas.height - 1, 2, 1, gl.RGBA, gl.UNSIGNED_BYTE, two);
  if (String(two) !== "255,0,0,255,0,200,0,255" || gl.getError()) throw new Error(`a loaded picture is ${two}`);

  const missing = [...numbers.colour.matchAll(/^const int ([A-Z]+) = (\d+);$/gm)].filter(([, name, n]) => new RegExp(`case ${name}\\b`).test(numbers.colour) && !kinds.has(+n)).map(([, name]) => name);
  LONG.forEach((_, i) => orders.has(i) || missing.push(`order ${i}`));
  if (missing.length) throw new Error(`none of the pictures has ${missing.join(", ")}`);
  return `${compared} pictures`;
}

const server = http.createServer((q, a) => {
  const file = (type, body) => { a.setHeader("Content-Type", type); a.end(body); };
  if (q.url === "/page.wasm") return file("application/wasm", fs.readFileSync(process.argv[2]));
  if (q.url === "/worker.js") {
    const say = `(${draws})().then((well) => ({ well }), (e) => ({ wrong: String(e.stack ?? e) })).then((said) => fetch("/said", { method: "POST", body: JSON.stringify(said) }));`;
    return file("text/javascript", fs.readFileSync(path.join(here, "../page/worker.js"), "utf8") + "\n" + say);
  }
  if (q.url !== "/said") return file("text/html", `<script>new Worker("/worker.js").onerror = (e) => fetch("/said", { method: "POST", body: JSON.stringify({ wrong: e.message }) });</script>`);
  const parts = [];
  q.on("data", (p) => parts.push(p)).on("end", () => { a.end(); over(JSON.parse(Buffer.concat(parts).toString())); });
}).listen(0, "127.0.0.1", () => begin(server.address().port));

const folder = fs.mkdtempSync(path.join(os.tmpdir(), "fos-draws-"));
let chrome, noise = "", done = false;

function begin(port) {
  const args = ["--headless=new", `--user-data-dir=${folder}`, "--no-first-run", "--no-default-browser-check", "--disable-background-networking", "--use-angle=swiftshader", "--enable-unsafe-swiftshader", `http://127.0.0.1:${port}/`];
  chrome = spawn(process.env.CHROME ?? "google-chrome", args, { stdio: ["ignore", "ignore", "pipe"], detached: true });
  chrome.stderr.on("data", (d) => (noise = (noise + d).slice(-2000)));
  chrome.on("error", (e) => over({ wrong: `Chrome has to be there to try the programs for the graphics processor, as google-chrome or what CHROME says: ${e.message}` }));
  chrome.on("exit", () => over({ wrong: `Chrome ended.\n${noise}` }));
  setTimeout(() => over({ wrong: `Chrome said nothing in 3 minutes.\n${noise}` }), 180_000).unref();
}

function over({ well, wrong }) {
  if (done) return;
  done = true;
  if (well) console.log(well); else console.error(wrong);
  const end = () => {
    fs.rmSync(folder, { recursive: true, force: true, maxRetries: 9, retryDelay: 100 });
    process.exit(well ? 0 : 1);
  };
  if (!chrome?.pid || chrome.exitCode !== null) return end();
  chrome.on("exit", end);
  // With all that it started.
  process.kill(-chrome.pid, "SIGKILL");
}
