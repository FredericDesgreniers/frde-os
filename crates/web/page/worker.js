// The machine's hardware, in a worker: its disk, clock, screen and way out.
// It has to be a worker, because only there can a file be written and flushed
// before the next line runs, and the machine counts on that.
import { way } from "./web.js?v=VERSION";

const FILE = "frde_os.img", BYTES = 64 << 20;
const AS_JSON = { "content-type": "application/json" };

let wasm, context, file, timer, image, other;
const bytes = (at, length) => new Uint8Array(wasm.memory.buffer, at, length);
const text = (at, length) => new TextDecoder().decode(bytes(at, length));

function off(what) {
  clearInterval(timer);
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
  copied: (at, n) => postMessage({ copied: text(at, n) }),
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

/** Our own services are on the server. Everything else goes straight to the site. */
async function carry({ id, method, url, body }) {
  const own = url.startsWith("/os/api/");
  try {
    if (!own) {
      const { site, status, type, body } = await other(method, url);
      postMessage({ used: site.name });
      return send({ answer: { id, status, headers: [["content-type", type]], truncated: false } }, body);
    }
    const r = await fetch(url, { method, headers: AS_JSON, body, signal: AbortSignal.timeout(100_000) });
    send({ answer: { id, status: r.status, headers: [], truncated: false } }, new Uint8Array(await r.arrayBuffer()));
  } catch (e) {
    const reason = e.refused ? e.message : own ? "the demo's server can't be reached" : "the site can't be reached";
    send({ failed: { id, reason, refused: e.refused === true } });
  }
}

/** The disk, or nothing if the browser has none for us. After a power cut it can take a moment to be free again. */
async function disk() {
  for (let tries = 0; tries < 12; tries++) {
    try {
      const folder = await navigator.storage.getDirectory();
      const handle = await (await folder.getFileHandle(FILE, { create: true })).createSyncAccessHandle();
      if (handle.getSize() < BYTES) handle.truncate(BYTES);
      return handle;
    } catch (e) {
      if (e.name !== "NoModificationAllowedError") return undefined;
      await new Promise((r) => setTimeout(r, 150));
    }
  }
}

onmessage = async ({ data }) => {
  if (!data.start) return send(data);
  const { canvas, code, sites, size, online } = data.start;
  other = way(sites);
  context = canvas.getContext("2d", { alpha: false });
  try {
    ({ exports: wasm } = await WebAssembly.instantiate(code, { page }));
    file = await disk();
  } catch (e) {
    console.error(e);
    return off({ crashed: true });
  }
  const from = performance.now();
  run(() => {
    wasm.start(Date.now(), crypto.getRandomValues(new Uint32Array(1))[0], file ? BYTES : 0);
    timer = setInterval(() => run(() => wasm.step(Date.now(), performance.now())), 16);
    send({ size });
    send({ online });
    run(() => wasm.step(Date.now(), performance.now()));
    postMessage({ ready: performance.now() - from });
  });
};
