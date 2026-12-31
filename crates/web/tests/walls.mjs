import { inWorker } from "./chrome.mjs";

async function programsThatNoCompilerWouldMakeStayInTheirSpace() {
  const MOST = 64 << 20;
  const leb = (n) => { const b = []; do { b.push((n & 127) | (n > 127 ? 128 : 0)); n >>>= 7; } while (n); return b; };
  const signed = (n) => { const b = []; for (;;) { const x = n & 127; n >>= 7; if ((n === 0 && !(x & 64)) || (n === -1 && x & 64)) return [...b, x]; b.push(x | 128); } };
  const many = (all) => [...leb(all.length), ...all.flat()], word = (s) => many([...new TextEncoder().encode(s)]);
  const part = (id, all) => { const b = many(all); return [id, ...leb(b.length), ...b]; };
  const HEAD = [0, 97, 115, 109, 1, 0, 0, 0], INT = 127;
  const ASKS_WITH_THEIR_TYPES = [["read", 2], ["files", 0], ["take", 3], ["more", 0], ["make", 2], ["nothing", 0]], [READ, FILES, TAKE, , MAKE, NOTHING] = ASKS_WITH_THEIR_TYPES.keys(), INBOX_THAT_THE_PAGE_CALLS = ASKS_WITH_THEIR_TYPES.length, SERVE = INBOX_THAT_THE_PAGE_CALLS + 1;
  const put = (n) => [0x41, ...signed(n)], call = (f) => [0x10, f], DROP = 0x1a, GROW = [0x40, 0], STOP = 0, ANSWER = 1024, DATA = 2048;
  function program({ inbox = put(ANSWER), serve = put(2), said = put(ANSWER), data = [] }) {
    const code = new WebAssembly.Module(new Uint8Array([
      ...HEAD,
      ...part(1, [[], [INT], [INT, INT]].map((takes) => [0x60, ...many(takes), 1, INT]).concat([[0x60, 1, INT, 0]])),
      ...part(2, ASKS_WITH_THEIR_TYPES.map(([name, type]) => [...word("space"), ...word(name), 0, type])),
      ...part(3, [[1], [0], [0]]),
      ...part(4, [[0x70, 1, 1, ...leb(1000)]]),
      ...part(5, [[1, 1, ...leb(4096)]]),
      ...part(7, [[...word("memory"), 2, 0], [...word("table"), 1, 0], ...["inbox", "serve", "said"].map((name, i) => [...word(name), 0, INBOX_THAT_THE_PAGE_CALLS + i])]),
      ...part(10, [inbox, serve, said].map((code) => many([0, ...code, 0x0b]))),
      ...part(11, [[0, ...put(DATA), 0x0b, ...many(data)]]),
    ]));
    return { code, longestAnswer: MOST, longestName: 4096 };
  }
  const wantsMoreThanItsProgramHas = [...HEAD, ...part(1, [[0x60, 0, 0]]), ...part(2, [[...word("page"), ...word("disk_write"), 0, 0]])];
  const doesNothing = [...HEAD, ...part(1, [[0x60, 0, 0]]), ...part(3, [[0]]), ...part(7, [[...word("run"), 0, 0]]), ...part(10, [[2, 0, 0x0b]])];
  const forever = (code) => [0x03, 0x40, ...code, 0x0c, 0, 0x0b, ...put(0)];
  const add = (code) => [...put(DATA), ...put(code.length), ...call(MAKE)];

  const stopOnceItIsToldThatThereIsNoMore = [...put(-1), 0x46, 0x04, 0x40, STOP, 0x0b];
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
    ["takes more memory than it may", { serve: [...forever([...put(1000), ...GROW, ...stopOnceItIsToldThatThereIsNoMore]).slice(0, -2), ...put(0)] }, /unreachable/],
    ["wants to be told elsewhere", { inbox: put(-1) }, /Invalid typed array length|offset/],
    ["adds what are no instructions", { serve: [...put(0), ...put(8), ...call(MAKE)] }, /WebAssembly.Module/],
    ["adds what wants more than it has", { data: wantsMoreThanItsProgramHas, serve: add(wantsMoreThanItsProgramHas) }, /page/],
    ["adds functions without an end", { data: doesNothing, serve: forever([...add(doesNothing), DROP]) }, /table|Table/],
  ];

  const INBOX = 32768, over = [];
  const machine = { memory: new WebAssembly.Memory({ initial: 1 }), host_now: () => 7, host_box: () => INBOX, host_found: () => INBOX, host_read: () => -1, host_files: () => 2, host_done: (job, about) => over.push([job, about]) };
  wasm = machine;
  timer = 1;
  const what = new TextEncoder().encode("[]");
  bytes(0, what.length).set(what);
  const ask = (who) => running.ask(who, 0, what.length, 40);
  runs = program({});
  memory = { inThePage: 2 ** 28, onTheSide: 2 ** 31 };
  if (ask(1) !== 2) throw new Error("a program that does nothing wrong was stopped");
  for (const [does, parts, why] of WRONG) {
    runs = program(parts);
    try {
      space(runs, filesOfTheMachineWhileItWaitsForASpace, memory.inThePage).ask(what, 40);
    } catch (e) {
      if (!why.test(String(e))) throw new Error(`a program ${does}, and was stopped because of something else: ${e}`);
      if (ask(2) !== -1 || spaces.has(2)) throw new Error(`a program ${does}, and is still there`);
      if (ask(1) !== 2) throw new Error(`a program ${does}, and another one was stopped`);
      continue;
    }
    throw new Error(`a program ${does}, and goes on`);
  }
  runs = program({ serve: call(NOTHING) });
  if (ask(2) !== GOT_NO_MORE_MEMORY || spaces.has(2)) throw new Error("a program that got no more memory seems to have done something wrong");
  const { Instance } = WebAssembly;
  WebAssembly.Instance = class { constructor() { throw new RangeError("Out of memory"); } };
  const answer = ask(2);
  WebAssembly.Instance = Instance;
  if (answer !== GOT_NO_MORE_MEMORY || spaces.has(2)) throw new Error("a program that the browser has no memory for seems to have done something wrong");
  spaces.set(3, { held: () => MOST_BYTES_OF_ALL_SPACES_TOGETHER });
  const theOneUsedLastStays = () => spaces.has(1);
  if (ask(1) !== 2 || spaces.has(3) || !theOneUsedLastStays()) throw new Error("apps can hold more together than they may");
  if (bytes(what.length, INBOX - what.length).some((b) => b)) throw new Error("a program changed what isn't its own");

  function beginOnTheSide(job, parts) {
    const all = new TextEncoder().encode(JSON.stringify({ all: ["[]"], now: 7, files: { "a.md": "x" }, names: '["a.md"]'}));
    bytes(0, all.length).set(all);
    runs = program(parts);
    running.begin(job, 0, all.length);
  }
  const until = async (done) => { for (const end = performance.now() + 20_000; !done();) { if (performance.now() > end) throw new Error(`nothing came of it: ${JSON.stringify(over)}`); await new Promise((r) => setTimeout(r, 5)); } };
  const nameThatObjectsHaveButNoFile = [...new TextEncoder().encode("constructor")];
  const TAKES_ALL_MEMORY_WITHOUT_AN_END = 1, DOES_WHAT_IT_CANT = 2, SAYS_TOO_MUCH = 3, LOOKS_FOR_NO_FILE = 4, GETS_NO_MEMORY = 5;
  beginOnTheSide(TAKES_ALL_MEMORY_WITHOUT_AN_END, { serve: forever([...put(1000), ...GROW, DROP]) });
  beginOnTheSide(DOES_WHAT_IT_CANT, { serve: [STOP] });
  beginOnTheSide(SAYS_TOO_MUCH, { serve: put(-1) });
  beginOnTheSide(LOOKS_FOR_NO_FILE, { data: nameThatObjectsHaveButNoFile, serve: [...put(DATA), ...put(nameThatObjectsHaveButNoFile.length), ...call(READ), ...put(-1), 0x47, 0x04, 0x40, STOP, 0x0b, ...put(2)] });
  beginOnTheSide(GETS_NO_MEMORY, { serve: call(NOTHING) });
  await until(() => over.length === 4);
  const came = Object.fromEntries(over);
  if (came[DOES_WHAT_IT_CANT] !== DID_WHAT_IT_CANT || came[SAYS_TOO_MUCH] !== DID_WHAT_IT_CANT || came[GETS_NO_MEMORY] !== GOT_NO_MORE_MEMORY || came[LOOKS_FOR_NO_FILE] !== '{"files":[],"listed":false}'.length) throw new Error(`on the side came ${JSON.stringify(over)}`);
  if (jobs.size !== 1 || spaces.size !== 1 || !spaces.has(1)) throw new Error("what never ends is gone, or what is over isn't");
  running.end(TAKES_ALL_MEMORY_WITHOUT_AN_END);
  if (jobs.size) throw new Error("what never ends goes on");
  return `${WRONG.length + 3} programs that did what they can't were stopped`;
}

inWorker(programsThatNoCompilerWouldMakeStayInTheirSpace, process.argv[2]);
