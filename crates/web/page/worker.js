// One tab's hardware, in a worker: its disk, clock, screen, way out and the other tabs.
// Only one tab can have the disk. The machine runs there, and the others follow it.
// It has to be a worker, because only there can a file be written and flushed
// before the next line runs, and the machine counts on that.
// A map of what was written comes before the disk itself, except in the old file.
const FILE = "frde_os.disk", OLD = "frde_os.img", BYTES = 64 << 20, MAP = 8192;

let arrived;
const program = new Promise((r) => (arrived = r));
let wasm, context, file, timer, image, name, stepped = 0, shown = false;
/** Whether this tab has the machine's lock, and what lets go of it or stops waiting for it. */
let held = false, release = () => {}, quit = () => {};
// Tabs with another version of this program may not understand each other, so those can't meet here.
// Without locks nobody knows who has the machine, so then every tab is on its own. There is no disk then either.
const others = navigator.locks ? new BroadcastChannel("frde_os VERSION") : { postMessage() {} };
/** The way to a machine on another computer, if this tab shows that one. It then has no use for locks or the other tabs. */
let link;
const bytes = (at, length) => new Uint8Array(wasm.memory.buffer, at, length);
const text = (at, length) => new TextDecoder().decode(bytes(at, length));

function off(what) {
  clearInterval(timer);
  timer = undefined;
  quit();
  close();
  postMessage(what);
}

function close() {
  file?.close();
  file = undefined;
}

/**
 * Holds one of the browser's locks while `f` runs. The browser takes it back when this tab is gone,
 * whatever the reason.
 */
const lock = (name, options, f) => navigator.locks ? navigator.locks.request(name, options, f) : f({});

/** Runs `f`. A machine that stops badly starts again from its disk. */
function run(f) {
  try {
    f();
  } catch (e) {
    console.error(e);
    off({ crashed: true });
  }
}

/** How sharp the picture should be, is, and can be while it moves. How often drawing it took too long lately, and since when nothing moved. */
let wanted = 1, sharp = 1, moving = 3, slow = 0, still = 0;

function sharpen(to) {
  slow = 0;
  if (to !== sharp) send({ sharp: (sharp = to) });
}

/** A smooth picture matters more than a sharp one while it moves, so a computer that can't keep up gets fewer pixels until it's still again. */
const step = () => run(() => {
  stepped = performance.now();
  wasm.step(Date.now(), stepped);
  const now = performance.now(), took = now - stepped;
  // Most steps draw nothing, and say nothing about how fast it is.
  if (took < 2) {
    if (now - still > 250) sharpen(wanted);
    return;
  }
  still = now;
  if (sharp < 2) return;
  slow = Math.max(0, slow + (took > 14 ? 1 : -0.5));
  // Once it's known, a few are enough.
  if (slow < (moving < sharp ? 3 : 30)) return;
  moving = Math.min(moving, sharp - 1);
  sharpen(moving);
});

/** Goes around once for every picture that the display shows, so that everything moves evenly. */
function pace() {
  if (!timer) return;
  requestAnimationFrame(pace);
  step();
}

const works = (f) => {
  try {
    return f() ? 1 : 0;
  } catch (e) {
    console.error(e);
    return 0;
  }
};

const page = {
  log: (at, n) => console.log(text(at, n)),
  disk_read: (from, at, n) => works(() => file.read(bytes(at, n), { at: from }) === n),
  disk_write: (to, at, n) => works(() => file.write(bytes(at, n), { at: to }) === n),
  disk_flush: () => works(() => (file.flush(), true)),
  request: (at, n) => void carry(JSON.parse(text(at, n))),
  show(at, w, h, x, y, partW, partH) {
    if (context.canvas.width !== w || context.canvas.height !== h) {
      context.canvas.width = w;
      context.canvas.height = h;
    }
    const pixels = wasm.memory.buffer;
    // The memory moves when it grows.
    if (image?.data.buffer !== pixels || image.data.byteOffset !== at || image.width !== w || image.height !== h) {
      image = new ImageData(new Uint8ClampedArray(pixels, at, w * h * 4), w, h);
    }
    context.putImageData(image, 0, 0, x, y, partW, partH);
    if (!shown) postMessage({ shown: true });
    shown = true;
  },
  texts: (at, n) => postMessage({ texts: JSON.parse(text(at, n)) }),
  maps: (at, n) => postMessage({ maps: JSON.parse(text(at, n)) }),
  words: (at, n) => postMessage({ words: JSON.parse(text(at, n)) }),
  depth: (depth) => postMessage({ depth }),
  copied: (at, n) => postMessage({ copied: text(at, n) }),
  power(reboot) {
    others.postMessage({ power: reboot === 1 });
    clearInterval(timer);
    timer = undefined;
    // The others have to hear it before the lock is free, or one of them goes on with the machine.
    setTimeout(() => off({ power: reboot === 1 }), 300);
  },
  tell: (at, n) => link ? link.say(text(at, n)) : others.postMessage({ note: text(at, n) }),
  watch(at, n) {
    const gone = text(at, n);
    lock(`frde_os tab ${gone}`, {}, () => send({ gone }));
  },
  give(at, n) {
    close();
    others.postMessage({ yours: text(at, n) });
    release();
    wait(500);
  },
  screen: (screen) => postMessage({ screen }),
  trouble(at, n) {
    const trouble = text(at, n);
    if (link) link.stuck = !!trouble;
    postMessage({ trouble });
  },
  open: (at, n) => postMessage({ open: text(at, n) }),
  connect: () => postMessage({ connect: true }),
  start_over: () => postMessage({ startOver: true }),
};

function send(event, body = new Uint8Array()) {
  if (!timer) return;
  run(() => {
    const json = new TextEncoder().encode(JSON.stringify(event));
    const at = wasm.inbox(json.length + body.length);
    bytes(at, json.length).set(json);
    bytes(at + json.length, body.length).set(body);
    wasm.event(Date.now(), json.length);
  });
}

/** Which requests may go out, and when, was decided before they come here. */
async function carry({ id, method, url, headers, body, onlyHere }) {
  // Our own server. This has to be as in the page, or it couldn't use the connection that the page has open.
  const ours = url.startsWith("/"), credentials = ours ? "same-origin" : "omit";
  try {
    // Proof of who the visitor is goes to one site, and to no other that it leads to.
    const redirect = onlyHere || headers.some(([name]) => name === "Authorization") ? "error" : "follow";
    const signal = AbortSignal.timeout(100_000);
    const r = await fetch(url, { method, headers: Object.fromEntries(headers), body: body || undefined, credentials, redirect, signal });
    const type = r.headers.get("content-type") ?? "";
    const parts = [], reader = r.body?.getReader();
    for (let p; reader && !(p = await reader.read()).done; parts.push(p.value)) {
      // The model takes seconds to finish, so the machine hears what there is already.
      if (ours && r.ok) send({ part: { id } }, p.value);
    }
    const answer = new Uint8Array(await new Blob(parts).arrayBuffer());
    send({ answer: { id, status: r.status, headers: [["content-type", type]], truncated: false } }, answer);
  } catch {
    send({ failed: { id, reason: "it can't be reached" } });
  }
}

/** The disk's file. A machine from before the map keeps the one it has. */
async function open() {
  const folder = await navigator.storage.getDirectory();
  const has = (name) => folder.getFileHandle(name).then(() => true, (e) => {
    // Any other reason says nothing, and taking it for "no" could hide a machine for good.
    if (e.name === "NotFoundError") return false;
    throw e;
  });
  const old = !(await has(FILE)) && (await has(OLD));
  const handle = await (await folder.getFileHandle(old ? OLD : FILE, { create: true })).createSyncAccessHandle();
  const isNew = handle.getSize() === 0;
  const size = old ? BYTES : BYTES + MAP;
  if (handle.getSize() < size) handle.truncate(size);
  return { handle, isNew, old };
}

/** The disk, or nothing if the browser has none for us. After a power cut it can take a moment to be free again. */
async function disk() {
  for (let tries = 0; tries < 12; tries++) {
    try {
      return await open();
    } catch (e) {
      if (e.name !== "NoModificationAllowedError") return undefined;
      await new Promise((r) => setTimeout(r, 150));
    }
  }
}

/** Starts the machine here, from what `disk` found. */
async function take(opening) {
  const found = await opening;
  file = found?.handle;
  if (!timer) return close();
  run(() => wasm.take(Date.now(), crypto.getRandomValues(new Uint32Array(1))[0], file?.getSize() ?? 0, found?.isNew ? 1 : 0, found?.old ? 1 : 0));
}

/** Holds the machine's lock until `release`. */
const hold = () => new Promise((done) => {
  held = true;
  release = () => {
    held = false;
    done();
  };
});

/** Waits for whoever has the machine to be gone. `later` lets another tab go first. */
function wait(later = 0) {
  quit();
  const mine = new AbortController();
  quit = () => mine.abort();
  setTimeout(() => {
    if (mine.signal.aborted) return;
    lock("frde_os", { signal: mine.signal }, () => {
      take(disk());
      return hold();
    }).catch(() => {}); // It was aborted.
  }, later);
}

/**
 * Connects to a machine on another computer, again and again. Its notes are the same as those of the tabs.
 * @param {string} address
 */
function follow(address) {
  let socket, heard = 0, answered = false;
  // As when the machine moves to another tab: ask to join, and say what got lost.
  const join = () => send("note", new TextEncoder().encode('{"here":{"tab":null}}'));
  function connect() {
    const mine = socket = new WebSocket(address);
    [heard, answered] = [performance.now(), false];
    mine.onopen = () => mine === socket && join();
    mine.onmessage = ({ data }) => {
      if (mine !== socket) return;
      // It came back as another version, and the page has to be from that too.
      if (data === "old") return postMessage({ old: true });
      [heard, answered] = [performance.now(), true];
      send("note", new TextEncoder().encode(data));
    };
    mine.onclose = () => {
      if (mine !== socket) return;
      join();
      setTimeout(() => mine === socket && connect(), 1000);
    };
  }
  link = {
    stuck: false,
    say: (note) => socket.readyState === 1 && socket.send(note),
  };
  // A connection can be dead without saying so, such as after a phone slept. The first answer has everything in it, and can take long.
  setInterval(() => {
    if (!link.stuck || socket.readyState > 1 || performance.now() - heard < (answered ? 5000 : 30_000)) return;
    const old = socket;
    connect();
    old.close();
  }, 1000);
  connect();
}

others.onmessage = ({ data }) => {
  if (data.note) send("note", new TextEncoder().encode(data.note));
  // One that is still starting looks for the machine when it's done.
  else if (data.yours && timer && !held) wait(data.yours === name ? 0 : 500);
  else if (data.power !== undefined) off({ power: data.power });
};

onmessage = async ({ data }) => {
  if (data.program) return arrived(data.program);
  if (data.sharp) return (sharp = 0), sharpen(wanted = data.sharp);
  if (!data.canvas) return send(data);
  context = data.canvas.getContext("2d", { alpha: false });
  name = data.name;
  const elsewhere = data.link;
  // The machine hears from this lock when we are gone. An earlier worker of this page may still have it.
  if (!elsewhere) lock(`frde_os tab ${name}`, {}, () => new Promise(() => {}));
  // Usually there is no other tab, and the disk opens while the program is still on its way.
  let opening;
  const first = elsewhere ? Promise.resolve(false) : new Promise((r) => lock("frde_os", { ifAvailable: true }, (free) => {
    r(!!free);
    if (!free) return;
    opening = disk();
    return hold();
  }));
  let size, online, seen;
  try {
    const { code, ...now } = await program;
    ({ size, online, seen } = now);
    ({ exports: wasm } = await WebAssembly.instantiate(code, { page }));
    // The first picture is of the machine, if it's here.
    if (await first) await opening;
  } catch (e) {
    console.error(e);
    return off({ crashed: true });
  }
  run(() => {
    const me = new TextEncoder().encode(name);
    bytes(wasm.inbox(me.length), me.length).set(me);
    wasm.start(me.length, data.screen ?? -1, elsewhere ? 1 : 0);
    // A page that nobody sees gets no pictures, but its work goes on.
    timer = setInterval(() => performance.now() - stepped > 90 && step(), 100);
    send({ size });
    send({ online });
    send({ seen });
    // Before the machine is here, because it may go on with something that waits for this.
    if (data.connects) send({ can_connect: null });
    postMessage({ ready: true });
    if (elsewhere) follow(elsewhere);
    else if (held) take(opening);
    else wait();
    pace();
  });
};
