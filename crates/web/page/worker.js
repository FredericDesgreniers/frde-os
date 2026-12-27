// The machine's hardware, in a worker: its disk, clock, screen and way out.
// It has to be a worker, because only there can a file be written and flushed
// before the next line runs, and the machine counts on that.
// A map of what was written comes before the disk itself, except in the old file.
const FILE = "frde_os.disk", OLD = "frde_os.img", BYTES = 64 << 20, MAP = 8192;

let arrived;
const program = new Promise((r) => (arrived = r));
let wasm, context, file, timer, image, stepped = 0;
const bytes = (at, length) => new Uint8Array(wasm.memory.buffer, at, length);
const text = (at, length) => new TextDecoder().decode(bytes(at, length));

function off(what) {
  clearInterval(timer);
  timer = undefined;
  file?.close();
  file = undefined;
  postMessage(what);
}

/** Runs `f`. A machine that stops badly starts again from its disk. */
function run(f) {
  try {
    f();
  } catch (e) {
    console.error(e);
    off({ crashed: true });
  }
}

const step = () => run(() => {
  stepped = performance.now();
  wasm.step(Date.now(), stepped);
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
  },
  texts: (at, n) => postMessage({ texts: JSON.parse(text(at, n)) }),
  copied: (at, n) => postMessage({ copied: text(at, n) }),
  open: (at, n) => postMessage({ open: text(at, n) }),
  connect: () => postMessage({ connect: true }),
  start_over: () => postMessage({ startOver: true }),
  power: (reboot) => off({ power: reboot === 1 }),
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
async function carry({ id, method, url, headers, body }) {
  // Our own server. This has to be as in the page, or it couldn't use the connection that the page has open.
  const ours = url.startsWith("/"), credentials = ours ? "same-origin" : "omit";
  try {
    // Proof of who the visitor is goes to one site, and to no other that it leads to.
    const redirect = headers.some(([name]) => name === "Authorization") ? "error" : "follow";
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

onmessage = async ({ data }) => {
  if (data.program) return arrived(data.program);
  if (!data.canvas) return send(data);
  context = data.canvas.getContext("2d", { alpha: false });
  let found, size, online;
  try {
    // The disk opens while the program is still on its way.
    const opening = disk(), { code, ...now } = await program;
    ({ size, online } = now);
    ({ exports: wasm } = await WebAssembly.instantiate(code, { page }));
    found = await opening;
    file = found?.handle;
  } catch (e) {
    console.error(e);
    return off({ crashed: true });
  }
  run(() => {
    wasm.start(Date.now(), crypto.getRandomValues(new Uint32Array(1))[0], file?.getSize() ?? 0, found?.isNew ? 1 : 0, found?.old ? 1 : 0);
    // A page that nobody sees gets no pictures, but its work goes on.
    timer = setInterval(() => performance.now() - stepped > 90 && step(), 100);
    send({ size });
    send({ online });
    pace();
    postMessage({ ready: true });
  });
};
