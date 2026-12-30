// Plays the enemy in a space of the page, in Chrome: walls.mjs page.wasm
// Nothing that the compiler makes would do any of this, so these programs are written instruction by instruction.
import { inWorker } from "./chrome.mjs";

/** Goes on in the worker, after all that is in `worker.js`. */
async function walls() {
  const MOST = 64 << 20;
  const leb = (n) => { const b = []; do { b.push((n & 127) | (n > 127 ? 128 : 0)); n >>>= 7; } while (n); return b; };
  const signed = (n) => { const b = []; for (;;) { const x = n & 127; n >>= 7; if ((n === 0 && !(x & 64)) || (n === -1 && x & 64)) return [...b, x]; b.push(x | 128); } };
  const many = (all) => [...leb(all.length), ...all.flat()], word = (s) => many([...new TextEncoder().encode(s)]);
  const part = (id, all) => { const b = many(all); return [id, ...leb(b.length), ...b]; };
  const HEAD = [0, 97, 115, 109, 1, 0, 0, 0], INT = 127;
  // What can be asked for, with its type below, and then what the page calls.
  const ASKS = [["read", 2], ["files", 0], ["take", 3], ["more", 0], ["make", 2]], [READ, FILES, TAKE, , MAKE] = ASKS.keys(), SERVE = ASKS.length + 1;
  const put = (n) => [0x41, ...signed(n)], call = (f) => [0x10, f], DROP = 0x1a, GROW = [0x40, 0], STOP = 0, ANSWER = 1024, DATA = 2048;
  function program({ inbox = put(ANSWER), serve = put(2), said = put(ANSWER), data = [] }) {
    const code = new WebAssembly.Module(new Uint8Array([
      ...HEAD,
      ...part(1, [[], [INT], [INT, INT]].map((takes) => [0x60, ...many(takes), 1, INT]).concat([[0x60, 1, INT, 0]])),
      ...part(2, ASKS.map(([name, type]) => [...word("space"), ...word(name), 0, type])),
      ...part(3, [[1], [0], [0]]),
      ...part(4, [[0x70, 1, 1, ...leb(1000)]]),
      ...part(5, [[1, 1, ...leb(4096)]]),
      ...part(7, [[...word("memory"), 2, 0], [...word("table"), 1, 0], ...["inbox", "serve", "said"].map((name, i) => [...word(name), 0, ASKS.length + i])]),
      ...part(10, [inbox, serve, said].map((code) => many([0, ...code, 0x0b]))),
      ...part(11, [[0, ...put(DATA), 0x0b, ...many(data)]]),
    ]));
    return { code, said: MOST, name: 4096 };
  }
  // Functions to add: one that wants more than its own program, one that brings a memory without a limit, and one that does nothing.
  const greedy = [...HEAD, ...part(1, [[0x60, 0, 0]]), ...part(2, [[...word("page"), ...word("disk_write"), 0, 0]])];
  const roomy = [...HEAD, ...part(5, [[0, 1]])];
  // Lists that the browser keeps, and a function that takes one: as a type of its own, in a group, and after one that is fine.
  const kept = [[[0x5e, 0x78, 1]], [[0x4e, 1, 0x5e, 0x78, 1]], [[0x50, 0, 0x5e, 0x78, 1]], [[0x60, 0, 0], [0x5e, 0x78, 1]], [[0x60, 1, 0x6e, 0]], [[0x60, 0, 1, 0x64, 0x6a]]].map((types) => [...HEAD, ...part(1, types)]);
  if (!kept.every((code) => WebAssembly.validate(new Uint8Array(code)))) throw new Error("Chrome doesn't take these anyway, so they show nothing");
  const small = [...HEAD, ...part(1, [[0x60, 0, 0]]), ...part(3, [[0]]), ...part(7, [[...word("run"), 0, 0]]), ...part(10, [[2, 0, 0x0b]])];
  const large = [...HEAD, ...part(1, [[0x60, 0, 0]]), ...part(3, [[0]]), ...part(7, [[...word("run"), 0, 0]]), ...part(10, [many([0, ...Array(50_000).fill(1), 0x0b])])];
  const forever = (code) => [0x03, 0x40, ...code, 0x0c, 0, 0x0b, ...put(0)];
  const add = (code) => [...put(DATA), ...put(code.length), ...call(MAKE)];

  const WRONG = [
    ["stops itself", { serve: [STOP] }, /unreachable/],
    ["never comes back from a call", { serve: call(SERVE) }, /call stack/],
    ["reads where it has nothing", { serve: [...put(-8), 0x28, 0, 0] }, /out of bounds/],
    ["asks for a name that is elsewhere", { serve: [...put(-8), ...put(100), ...call(READ)] }, /Invalid typed array length|offset/],
    ["asks for a name of a size less than 0", { serve: [...put(0), ...put(-1), ...call(READ)] }, /long name/],
    ["asks for a long name", { serve: [...put(0), ...put(4097), ...call(READ)] }, /long name/],
    ["takes to elsewhere", { serve: [...call(FILES), DROP, ...put(-4), ...call(TAKE), ...put(0)] }, /Invalid typed array length|offset/],
    ["takes what it never asked for", { serve: [...put(0), ...call(TAKE), ...put(0)] }, /undefined/],
    ["says what is elsewhere", { serve: put(100), said: put(-4) }, /Invalid typed array length|offset/],
    ["says less than nothing", { serve: put(-1) }, /too much/],
    ["says more than anyone reads", { serve: [...put(2000), ...GROW, DROP, ...put(MOST + 1)] }, /too much/],
    // It has to be told that there is no more, or this goes on until the test gives up.
    ["takes more memory than it may", { serve: [...forever([...put(1000), ...GROW, ...put(-1), 0x46, 0x04, 0x40, STOP, 0x0b]).slice(0, -2), ...put(0)] }, /unreachable/],
    ["wants to be told elsewhere", { inbox: put(-1) }, /Invalid typed array length|offset/],
    ["adds what are no instructions", { serve: [...put(0), ...put(8), ...call(MAKE)] }, /WebAssembly.Module/],
    ["adds what wants more than it has", { data: greedy, serve: add(greedy) }, /page/],
    ["adds memory without a limit", { data: roomy, serve: add(roomy) }, /more than functions/],
    ...kept.map((code) => ["adds what the browser would keep for it", { data: code, serve: add(code) }, /more than functions/]),
    ["adds more instructions than there is room for", { data: large, serve: forever([...add(large), DROP]) }, /too many functions/],
    ["adds functions without an end", { data: small, serve: forever([...add(small), DROP]) }, /table|Table/],
  ];

  // What the page has of a machine. Whatever a program does, nothing else in its memory changes.
  const INBOX = 32768, over = [];
  const machine = { memory: new WebAssembly.Memory({ initial: 1 }), host_now: () => 7, host_box: () => INBOX, host_found: () => INBOX, host_read: () => -1, host_files: () => 2, host_done: (job, about) => over.push([job, about]) };
  wasm = machine;
  timer = 1;
  const what = new TextEncoder().encode("[]");
  bytes(0, what.length).set(what);
  const ask = (who) => running.ask(who, 0, what.length, 40);
  runs = program({});
  if (ask(1) !== 2) throw new Error("a program that does nothing wrong was stopped");
  for (const [does, parts, why] of WRONG) {
    runs = program(parts);
    try {
      space(runs, files).ask(what, 40);
    } catch (e) {
      if (!why.test(String(e))) throw new Error(`a program ${does}, and was stopped because of something else: ${e}`);
      if (ask(2) !== -1 || spaces.has(2)) throw new Error(`a program ${does}, and is still there`);
      if (ask(1) !== 2) throw new Error(`a program ${does}, and another one was stopped`);
      continue;
    }
    throw new Error(`a program ${does}, and goes on`);
  }
  // What takes too much together with the others goes, and those that were used last stay.
  spaces.set(3, { held: () => HELD });
  if (ask(1) !== 2 || spaces.has(3) || !spaces.has(1)) throw new Error("apps can hold more together than they may");
  if (bytes(what.length, INBOX - what.length).some((b) => b)) throw new Error("a program changed what isn't its own");

  /** Lets this go on at the side. */
  function begin(job, parts) {
    const all = new TextEncoder().encode(JSON.stringify({ all: ["[]"], now: 7, files: { "a.md": "x" }, names: '["a.md"]'}));
    bytes(0, all.length).set(all);
    runs = program(parts);
    running.begin(job, 0, all.length);
  }
  const until = async (done) => { for (const end = performance.now() + 20_000; !done();) { if (performance.now() > end) throw new Error(`nothing came of it: ${JSON.stringify(over)}`); await new Promise((r) => setTimeout(r, 5)); } };
  // One without an end that takes all the memory it can get, one that does what it can't, one that says too much, and one that looks for what no file is called.
  const name = [...new TextEncoder().encode("constructor")];
  begin(1, { serve: forever([...put(1000), ...GROW, DROP]) });
  begin(2, { serve: [STOP] });
  begin(3, { serve: put(-1) });
  begin(4, { data: name, serve: [...put(DATA), ...put(name.length), ...call(READ), ...put(-1), 0x47, 0x04, 0x40, STOP, 0x0b, ...put(2)] });
  await until(() => over.length === 3);
  const came = Object.fromEntries(over);
  if (came[2] !== -1 || came[3] !== -1 || came[4] !== '{"files":[],"listed":false}'.length) throw new Error(`on the side came ${JSON.stringify(over)}`);
  if (jobs.size !== 1 || spaces.size !== 1 || !spaces.has(1)) throw new Error("what never ends is gone, or what is over isn't");
  running.end(1);
  if (jobs.size) throw new Error("what never ends goes on");
  return `${WRONG.length + 3} programs that did what they can't were stopped`;
}

inWorker(walls, process.argv[2]);
