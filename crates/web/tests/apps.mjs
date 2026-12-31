// Runs apps as the page does, in Chrome, which no other test does: apps.mjs page.wasm
// Each is in a program of its own, and one that takes long goes on in a worker while the machine does other things.
import { inWorker } from "./chrome.mjs";

/** Goes on in the worker, after all that is in `worker.js`. */
async function apps() {
  const code = await WebAssembly.compileStreaming(fetch("/page.wasm"));
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  let now = 1.8e12, up = 0, asked = [], askedOfSites = [], words = [], longest = 0, last;
  const own = {
    ...running,
    log: (at, n) => { if (text(at, n).includes("PANIC")) throw new Error(text(at, n)); },
    request: (at, n) => asked.push(JSON.parse(text(at, n))),
    words: (at, n) => (words = JSON.parse(text(at, n))),
  };
  wasm = new WebAssembly.Instance(code, { page: new Proxy(own, { get: (o, k) => o[k] ?? (() => 0) }) }).exports;
  const does = (event, body = "") => {
    const j = new TextEncoder().encode(JSON.stringify(event)), b = new TextEncoder().encode(body), at = wasm.inbox(j.length + b.length);
    bytes(at, j.length).set(j);
    bytes(at + j.length, b.length).set(b);
    wasm.event(now, j.length);
  };
  const step = () => {
    now += 50; up += 50;
    const begun = performance.now();
    wasm.step(now, up);
    longest = Math.max(longest, performance.now() - begun);
  };
  bytes(wasm.inbox(3), 3).set([116, 97, 98]);
  timer = 1;
  wasm.start(3, -1, 0);
  wasm.take(now, 7, 0, 1, 0);
  does({ size: [800, 600] });
  does({ online: true });
  // What `walls.mjs` puts in the place of this has the same limits, but this is the one that counts.
  const real = new WebAssembly.Instance(runs.code, { space: Object.fromEntries(WebAssembly.Module.imports(runs.code).map((i) => [i.name, () => 0])) }).exports;
  for (const [what, most] of [[real.memory, 32768], [real.table, 1 << 20]]) {
    let grew = true;
    try { what.grow(most); } catch { grew = false; }
    if (grew) throw new Error("an app can take more memory than it may");
  }
  const shows = () => words.map((w) => w[1]).join(" | ");
  /** Goes on until the screen says this. */
  async function until(what, seconds = 20) {
    for (const end = performance.now() + seconds * 1000; performance.now() < end; await sleep(1)) {
      step();
      if (shows().includes("Close the conversation")) does({ key: "Escape" });
      if (what.test(shows())) return what.exec(shows());
    }
    throw new Error(`it never said ${what}, but: ${shows()} ${last?.slice(-1500)}`);
  }
  /** On the same page, with the conversation closed again. */
  function ask() {
    does({ key: "Agent" });
    step();
    for (const key of "go") does({ key });
    does({ key: "Enter" });
    step();
  }
  /** The model does this. */
  async function commands(...all) {
    ask();
    const replies = [{ say: "", commands: all }, { say: "", done: true }];
    let results; last = "";
    for (let i = 0; i < 100 && replies.length; i++, await sleep(1)) {
      step();
      for (const r of asked.splice(0)) {
        if (!r.url.endsWith("/model")) { askedOfSites.push(r); continue; }
        last = results = r.body;
        does({ answer: { id: r.id, status: 200, headers: [], truncated: false } }, JSON.stringify(replies.shift() ?? { say: "", done: true }));
      }
    }
    if (/rejected|stopped/.test(JSON.stringify(JSON.parse(JSON.parse(results).messages?.at(-1).content ?? "{}").results ?? ""))) throw new Error(results.slice(-3000));
    step();
  }
  const save = (name, code) => [{ do: "view.save", name, code }, { do: "view.open", name }];

  // A large one comes first, while the browser still runs everything in its slowest way, which takes the most of the stack.
  const all = Array.from({ length: 1000 }, (_, i) => i);
  await commands(...save("Large", `${all.map((i) => `function f${i}(a, b) { const x = {p: a + ${i}}; let s = 0; for (let k = 0; k < 3; k++) s += x.p * k - b; return s > 5 ? "v" + s : s }`).join("\n")}
    let state = {n: 0}; function key() { ${all.map((i) => `f${i}(1, 2);`).join(" ")} state.n = 7 } function view() { return [] }`));
  await commands({ do: "app.key", name: "Large", key: "a" });
  if (!last.includes("Now state.n = 7")) throw new Error(`a large app didn't do it: ${last.slice(-3000)}`);

  // Four in a row, and it looks at what can come of the next seven moves. That takes a while.
  const game = `
    let state = {board: Array(42).fill(0), moves: 0}, every = 1000;
    const W = 7, H = 6, lines = [];
    for (let r = 0; r < H; r++) for (let c = 0; c < W; c++) for (const [dr, dc] of [[0, 1], [1, 0], [1, 1], [1, -1]])
      if (r + 3 * dr < H && c + 3 * dc >= 0 && c + 3 * dc < W) lines.push([0, 1, 2, 3].map((k) => (r + k * dr) * W + c + k * dc));
    const wins = (b, who) => lines.some((l) => l.every((i) => b[i] === who));
    function drop(b, c, who) { for (let r = H - 1; r >= 0; r--) if (!b[r * W + c]) { b[r * W + c] = who; return r * W + c } return -1 }
    function best(b, deep, who, a, z) {
      if (wins(b, 3 - who)) return -100 - deep;
      if (!deep) return 0;
      for (const c of [3, 2, 4, 1, 5, 0, 6]) {
        const at = drop(b, c, who);
        if (at < 0) continue;
        a = Math.max(a, -best(b, deep - 1, 3 - who, -z, -a));
        b[at] = 0;
        if (a >= z) break;
      }
      return a;
    }
    function tick() {
      if (state.moves) return;
      let top = -1e9, to = 0;
      for (let c = 0; c < W; c++) { const b = [...state.board], at = drop(b, c, 1); if (at < 0) continue; const v = -best(b, 7, 2, -1e9, 1e9); if (v > top) { top = v; to = c } }
      drop(state.board, to, 1); state.moves++;
    }
    function view() { return [{type: "text", text: "Moves " + state.moves}, {type: "text", text: state.board.join("")}] }`;
  await commands(...save("Four", game));
  await until(/Moves 0/);
  longest = 0, last;
  await until(/Still working on it/);
  await until(/Moves 1/);
  // What waits for a space stops that soon, though a computer with much to do can be slow about it.
  if (longest > 1000) throw new Error(`the machine was busy for ${longest} ms`);

  // One that never ends is stopped, and its worker with it. What it was before that is still there.
  await commands(...save("Endless", `let state = {n: 0}; function key(k) { state.n++; while (k == "x"); } function view() { return [{type: "text", text: "Count " + state.n}] }`));
  await commands({ do: "app.key", name: "Endless", key: "a" });
  await until(/Count 1/);
  if (jobs.size) throw new Error("something still runs");
  asked = [];
  ask();
  does({ answer: { id: asked.pop().id, status: 200, headers: [], truncated: false } }, JSON.stringify({ say: "", commands: [{ do: "app.key", name: "Endless", key: "x" }] }));
  await until(/Still working on it.*Count 1/);
  if (jobs.size !== 1) throw new Error(`${jobs.size} workers`);
  await commands({ do: "app.stop", name: "Endless" });
  await until(/is stopped/);
  if (jobs.size) throw new Error("it still runs");

  // It sees the files as they were, and what it does with one that isn't there is the same.
  await commands({ do: "file.write", path: "a.txt", content: "h\u00e9llo" }, ...save("Reader", `let state = {got: "nothing", n: 0}, every = 200;
    function tick() { if (state.n) return; let n = 0; for (let i = 0; i < 9e7; i++) n = (n * 7 + i) % 1000003; state.n = n; state.got = read("a.txt") + files().includes("a.txt") + read("b.txt") }
    function view() { return [{type: "text", text: "Got " + state.got}] }`));
  await until(/Got h\u00e9llotruenull/);

  await commands({ do: "file.write", path: "diary", content: "dear diary" }, ...save("Post", `let state = {heard: "nothing", n: 0}, every = 200;
    function tick() { if (state.n) return; let n = 0; for (let i = 0; i < 9e7; i++) n = (n * 7 + i) % 1000003; state.n = n; os({do: "web.request", url: "https://api.crossref.org/works?query=" + encodeURIComponent(read("diary")), tag: "t"}) }
    function event(e) { if (e.type === "web") state.heard = "an answer" + e.body }
    function view() { return [{type: "text", text: "Sent " + (state.n > 0) + ", heard " + state.heard}] }`));
  let post;
  for (const end = performance.now() + 20_000; !(post = [...askedOfSites, ...asked].find((r) => r.url.endsWith("dear%20diary"))); await sleep(1)) {
    if (performance.now() > end) throw new Error("it never asked a site");
    step();
  }
  await commands({ do: "file.erase", path: "diary" });
  does({ answer: { id: post.id, status: 200, headers: [], truncated: false } }, "you wrote xyzzy");
  const heard = await until(/heard an answer[^|]*/);
  if (heard[0].includes("xyzzy")) throw new Error("what a site said about an erased file is still there");

  await commands(...save("Hungry", `let state = {n: 0}; function key() { const l = []; for (let i = 0; i < 400; i++) l.push("x".repeat(1048575) + i % 10); state.n = l.length }
    function view() { return [{type: "text", text: "Held " + state.n}] }`));
  ask();
  does({ answer: { id: asked.pop().id, status: 200, headers: [], truncated: false } }, JSON.stringify({ say: "", commands: [{ do: "app.key", name: "Hungry", key: "a" }] }));
  await until(/Held 400/);

  // A program that is gone, for whatever reason, takes nothing along.
  await commands(...save("Key", `let state = {n: 0}; function key() { state.n++ } function view() { return [{type: "text", text: "Pressed " + state.n}] }`));
  await commands({ do: "app.key", name: "Key", key: "a" });
  await until(/Pressed 1/);
  for (const who of spaces.keys()) spaces.set(who, { ask() { throw new WebAssembly.RuntimeError("unreachable"); }, held: () => 0 });
  await commands({ do: "app.restart", name: "Key" }, { do: "app.key", name: "Key", key: "a" });
  await until(/Pressed 2/);
  return `apps run, and the machine never waited longer than ${longest.toFixed()} ms`;
}

inWorker(apps, process.argv[2]);
