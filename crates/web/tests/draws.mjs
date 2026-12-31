import { inWorker } from "./chrome.mjs";

async function theGraphicsProcessorDrawsWhatOurPixelsAre() {
  const MOST_THAT_A_COLOUR_IS_OFF = 6, W = 480, H = 400, code = await WebAssembly.compileStreaming(fetch("/page.wasm"));
  const gl = new OffscreenCanvas(1, 1).getContext("webgl2", { alpha: false, antialias: false, depth: false, preserveDrawingBuffer: true });
  if (!gl) throw new Error("Chrome has no WebGL 2");
  let picturesInMemory = 0;
  for (const [name, by] of [["createFramebuffer", 1], ["deleteFramebuffer", -1]]) {
    const real = gl[name].bind(gl);
    gl[name] = (which) => (picturesInMemory += by, real(which));
  }
  let numbers, orders = new Set(), kinds = new Set(), compared = 0;
  const NUMBERS_AFTER_EACH_ORDER = [4, 3, 1, 6, 6, 6, 7, 5];

  function machine(fast) {
    let w, paint;
    const m = { px: undefined, drew: false, asked: [] };
    const text = (at, n) => new TextDecoder().decode(new Uint8Array(w.memory.buffer, at, n));
    const page = {
      ...running,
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
    const itsAppsAskThisOne = () => { wasm = w; };
    m.does = (event, body) => { itsAppsAskThisOne(); w.event(now, put(JSON.stringify(event), body)); };
    m.step = (ms) => { itsAppsAskThisOne(); now += ms; up += ms; m.drew = false; w.step(now, up); };
    m.draws = (all, quads, bytes) => {
      for (let i = 0; i < all.length; i += 1 + NUMBERS_AFTER_EACH_ORDER[all[i]]) {
        orders.add(all[i]);
        if (all[i] === DRAW) for (let k = all[i + 3]; k < all[i + 3] + all[i + 4]; k++) kinds.add(quads[k * 16 + 8]);
      }
      paint(all, quads, bytes, m.w, m.h);
    };
    m.begin = () => { w.graphics(); paint = graphics(gl, numbers); m.does({ graphics: null }); };
    itsAppsAskThisOne();
    w.start(put("tab"), -1, 0);
    if (fast) m.begin();
    m.does({ size: [W, H] });
    itsAppsAskThisOne();
    w.take(now, 7, 0, 1, 0);
    return m;
  }

  const both = [machine(true), machine(false)], [gpu, plain] = both;
  const does = (event, body) => both.forEach((m) => m.does(event, body));
  function lookAtTheFirstTheLastAndSomeBetween(what, steps, ms = 16) {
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
      if (Math.max(...off) > MOST_THAT_A_COLOUR_IS_OFF) throw new Error(`${what}: red, green and blue are ${off} of 255 off at ${x}, ${y}`);
    }
    compared++;
  }
  const type = (words) => { for (const key of words) does({ key }); };
  const says = (words) => { does({ key: "Escape" }); lookAtTheFirstTheLastAndSomeBetween("the pill", 2); type(words); does({ key: "Enter" }); };

  lookAtTheFirstTheLastAndSomeBetween("Home", 8);
  says("/help");
  lookAtTheFirstTheLastAndSomeBetween("a page", 14);
  does({ wheel: [W / 2, 200, 0, 300] });
  lookAtTheFirstTheLastAndSomeBetween("it scrolls", 14);
  does({ key: "Agent" });
  lookAtTheFirstTheLastAndSomeBetween("the conversation", 20);
  says("/dark");
  lookAtTheFirstTheLastAndSomeBetween("the other theme", 20);
  says("make a page");
  lookAtTheFirstTheLastAndSomeBetween("it's asked", 4);
  const view = `function view() { return [
    {type: "map", name: "world", center: [48, 8], zoom: 4, height: 150},
    {type: "row", children: [{type: "button", label: "Press", action: () => {}}, {type: "icon", name: "refresh-cw", size: 20, spin: true}]},
    {type: "canvas", width: 300, height: 80, shapes: [{circle: [40, 40, 30], color: "green"}, {line: [80, 5, 290, 70], color: "red", width: 3}]},
    {type: "chart", label: "Chart", points: [1, 5, 3, 2].map((value) => ({label: "p", value}))}, {type: "input", name: "text"}] }`;
  const said = new TextEncoder().encode(JSON.stringify({ say: "Here", commands: [{ do: "view.save", name: "All", code: view }, { do: "view.open", name: "All" }], done: true }));
  const isForTheModelOnOurServer = (r) => !r.url.includes("://");
  both.forEach((m) => m.does({ answer: { id: m.asked.find(isForTheModelOnOurServer).id, status: 200, headers: [], truncated: false } }, said));
  lookAtTheFirstTheLastAndSomeBetween("a page with everything", 30);
  does({ pan: [W / 2, 130, 31, 17] });
  lookAtTheFirstTheLastAndSomeBetween("the map moves", 4);
  does({ zoom: [W / 2, 130, 40] });
  lookAtTheFirstTheLastAndSomeBetween("it gets closer", 24);
  does({ key: "Agent" });
  lookAtTheFirstTheLastAndSomeBetween("the conversation over it", 8);
  const allIsLostAsAfterAPhoneSlept = () => gpu.begin();
  allIsLostAsAfterAPhoneSlept();
  const drawTheMapAgainInBoth = () => does({ size: [W - 9, H - 7] });
  drawTheMapAgainInBoth();
  lookAtTheFirstTheLastAndSomeBetween("all of it was lost", 16);
  const pulledTo = (w) => { does({ size: [w, H] }); lookAtTheFirstTheLastAndSomeBetween("the window is pulled", 2); };
  pulledTo(W - 20);
  const afterOnePull = picturesInMemory;
  for (let w = W - 21; w > W - 30; w--) pulledTo(w);
  if (picturesInMemory > afterOnePull) throw new Error(`pulling at the window leaves pictures of old sizes in memory: ${picturesInMemory} instead of ${afterOnePull}`);
  does({ sharp: 2 });
  lookAtTheFirstTheLastAndSomeBetween("sharper", 4);

  const id = 9e8, loadAPictureAsVisitorsNeverDo = [NEW, id, 2, 1, LOAD, id, 0, 0, 2, 1, 0, DRAW, 0, id, 0, 1, FREE, id];
  const red = [255, 0, 0, 255], greenHalfSeenThrough = [0, 200, 0, 128];
  gpu.draws(Int32Array.from(loadAPictureAsVisitorsNeverDo), Int32Array.of(0, 0, 2, 1, 0, 0, 2, 1, 6, 0, 256, 0, 0, 0, 0, 0), Uint8Array.of(...red, ...greenHalfSeenThrough));
  const two = new Uint8Array(8);
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  gl.readPixels(0, gl.canvas.height - 1, 2, 1, gl.RGBA, gl.UNSIGNED_BYTE, two);
  if (String(two) !== "255,0,0,255,0,200,0,255" || gl.getError()) throw new Error(`a loaded picture is ${two}`);

  const missing = [...numbers.colour.matchAll(/^const int ([A-Z]+) = (\d+);$/gm)].filter(([, name, n]) => new RegExp(`case ${name}\\b`).test(numbers.colour) && !kinds.has(+n)).map(([, name]) => name);
  NUMBERS_AFTER_EACH_ORDER.forEach((_, i) => orders.has(i) || missing.push(`order ${i}`));
  if (missing.length) throw new Error(`none of the pictures has ${missing.join(", ")}`);
  return `${compared} pictures`;
}

inWorker(theGraphicsProcessorDrawsWhatOurPixelsAre, process.argv[2]);
