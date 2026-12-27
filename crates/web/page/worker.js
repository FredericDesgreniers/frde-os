// The machine's hardware, in a worker: its disk, clock, screen and way out.
// It has to be a worker, because only there can a file be written and flushed
// before the next line runs, and the machine counts on that.
const FILE = "frde_os.img", BYTES = 64 << 20;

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

/** Which requests may go out, and when, was decided before they come here. */
async function carry({ id, method, url, headers, body }) {
  try {
    // Proof of who the visitor is goes to one site, and to no other that it leads to.
    const redirect = headers.some(([name]) => name === "Authorization") ? "error" : "follow";
    const signal = AbortSignal.timeout(100_000);
    const r = await fetch(url, { method, headers: Object.fromEntries(headers), body: body || undefined, credentials: "omit", redirect, signal });
    const type = r.headers.get("content-type") ?? "";
    const answer = new Uint8Array(await r.arrayBuffer());
    send({ answer: { id, status: r.status, headers: [["content-type", type]], truncated: false } }, answer);
  } catch {
    send({ failed: { id, reason: "it can't be reached" } });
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
  const { canvas, code, size, online } = data.start;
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
    // A page that nobody sees gets no pictures, but its work goes on.
    timer = setInterval(() => performance.now() - stepped > 90 && step(), 100);
    send({ size });
    send({ online });
    pace();
    postMessage({ ready: performance.now() - from });
  });
};
