// One tab's hardware, in a worker: its disk, clock, screen, way out and the other tabs.
// Only one tab can have the disk. The machine runs there, and the others follow it.
// It has to be a worker, because only there can a file be written and flushed
// before the next line runs, and the machine counts on that.
// A map of what was written comes before the disk itself, except in the old file.
const FILE = "frde_os.disk", OLD = "frde_os.img", BYTES = 64 << 20, MAP = 8192;

let arrived;
const program = new Promise((r) => (arrived = r));
let wasm, context, paint, programs, file, timer, image, name, stepped = 0, shown = false;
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
  postMessage({ disk: false });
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
  paint(orders, count, quads, many, at, length, w, h) {
    const { buffer } = wasm.memory;
    paint(new Int32Array(buffer, orders, count), new Int32Array(buffer, quads, many), bytes(at, length), w, h);
    if (!shown) postMessage({ shown: true });
    shown = true;
  },
  programs: (at, n) => (programs = JSON.parse(text(at, n))),
  texts: (at, n) => postMessage({ texts: JSON.parse(text(at, n)) }),
  maps: (at, n) => postMessage({ maps: JSON.parse(text(at, n)) }),
  words: (at, n) => postMessage({ words: JSON.parse(text(at, n)) }),
  depth: (depth) => postMessage({ depth }),
  theme: (at, n) => postMessage({ theme: text(at, n) }),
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
  trouble: (at, n) => postMessage({ trouble: text(at, n) }),
  reconnect: () => link?.again(),
  open: (at, n) => postMessage({ open: text(at, n) }),
  connect: () => postMessage({ connect: true }),
  prove: (at, n) => postMessage({ prove: text(at, n) }),
  start_over: () => postMessage({ startOver: true }),
};

// <spaces>
/** How many milliseconds the machine waits for what an app does, and for what can't go on later. All that it does at once may take `MAX_WORK`. */
const PATIENCE = 40, MOST = 400;
/** Spaces that are kept at once. Another one that is needed again starts again. */
const SPACES = 24;

/**
 * A program that runs one app, with memory of its own. It can only reach what is here.
 * @param {WebAssembly.Module} code
 * @param {{ now: number, read(path: string): Uint8Array | undefined, files(): Uint8Array }} host
 */
function space(code, host) {
  let own, found, until = 0;
  const bytes = (at, length) => new Uint8Array(own.memory.buffer, at, length);
  const find = (what) => ((found = what), what ? what.length : -1);
  const border = {
    read: (at, n) => find(host.read(new TextDecoder().decode(bytes(at, n)))),
    files: () => find(host.files()),
    take: (at) => bytes(at, found.length).set(found),
    now: () => host.now,
    more: () => (performance.now() < until ? 1 : 0),
    make(at, n) {
      const added = new WebAssembly.Instance(new WebAssembly.Module(bytes(at, n)), { program: own });
      const place = own.table.grow(1);
      own.table.set(place, added.exports.run);
      return place;
    },
  };
  own = new WebAssembly.Instance(code, { space: border }).exports;
  /** What it says to this, within so many milliseconds. */
  return (what, patience) => {
    until = performance.now() + patience;
    bytes(own.inbox(what.length), what.length).set(what);
    const length = own.serve();
    return bytes(own.said(), length).slice();
  };
}

/** The spaces by their number, the one that was used last at the end. */
const spaces = new Map(), jobs = new Map();
let runs, said, asked = 0;
/** The files of the machine, while it waits for a space. */
const files = {
  get now() {
    return wasm.host_now();
  },
  read(path) {
    const name = new TextEncoder().encode(path);
    bytes(wasm.host_box(name.length), name.length).set(name);
    const length = wasm.host_read();
    return length < 0 ? undefined : bytes(wasm.host_found(), length).slice();
  },
  files: () => bytes(wasm.host_found(), wasm.host_files()).slice(),
};

/** For the machine: runs apps in spaces. */
const running = {
  runs: (at, n) => (runs = new WebAssembly.Module(bytes(at, n))),
  /** Answers how long what it said is, or less than 0 if it did what it can't. */
  ask(who, at, n) {
    const begun = performance.now(), what = bytes(at, n).slice();
    // A run can go on later, and nothing else can.
    const patience = what[2] === 114 ? PATIENCE : MOST;
    try {
      const one = spaces.get(who) ?? space(runs, files);
      spaces.delete(who);
      spaces.set(who, one);
      said = one(what, patience);
      if (spaces.size > SPACES) spaces.delete(spaces.keys().next().value);
      return said.length;
    } catch (e) {
      console.warn("An app was stopped", e);
      spaces.delete(who);
      return -1;
    } finally {
      asked = performance.now() - begun;
    }
  },
  answer: (at) => bytes(at, said.length).set(said),
  took: () => asked,
  close: (who) => void spaces.delete(who),
  /** Runs something without an end that anyone knows of in a worker of its own, which can be stopped. */
  begin(job, at, n) {
    const own = new Worker(self.location.href);
    jobs.set(job, own);
    const over = (what) => {
      own.terminate();
      if (!jobs.delete(job) || !timer) return;
      run(() => {
        if (what) bytes(wasm.host_box(what.length), what.length).set(what);
        wasm.host_done(job, what ? 1 : 0);
      });
    };
    own.onmessage = ({ data }) => over(data.over);
    own.onerror = () => over();
    own.postMessage({ job: JSON.parse(text(at, n)), runs });
  },
  end(job) {
    jobs.get(job)?.terminate();
    jobs.delete(job);
  },
};
// </spaces>
Object.assign(page, running);

/** In a worker of its own: does what `begin` was given, and says what came of it and which files it looked at. */
function work({ all, now, files }) {
  const encode = (s) => new TextEncoder().encode(s), read = new Set();
  const names = Object.keys(files);
  let listed = false;
  const one = space(runs, {
    now,
    read(path) {
      read.add(path);
      return Object.hasOwn(files, path) ? encode(files[path]) : undefined;
    },
    files() {
      listed = true;
      return encode(JSON.stringify(names));
    },
  });
  let last;
  for (const what of all) last = one(encode(what), Infinity);
  return encode(JSON.stringify({ said: new TextDecoder().decode(last), read: [...read], listed }));
}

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

/** How many times it draws until the place of a picture that nobody used goes. */
const SPARE = 60;

/**
 * Lets the graphics processor carry out the lists of `crates/ui/src/gpu.frde`. Returns what does that.
 * @param {WebGL2RenderingContext} gl
 * @param programs What `crates/ui/src/quad.frde` has for it: the programs, how wide a sheet of masks is, and the longest side of a picture.
 */
function graphics(gl, programs) {
  // Without one of these it can't add up what covers a pixel.
  if (!gl.getExtension("EXT_color_buffer_float") && !gl.getExtension("EXT_color_buffer_half_float")) throw new Error("The graphics processor can't draw maps");
  if (gl.getParameter(gl.MAX_TEXTURE_SIZE) < programs.longest) throw new Error("The graphics processor has no room for a large screen");
  function program(vertex, fragment) {
    const p = gl.createProgram();
    for (const [type, source] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]]) {
      const s = gl.createShader(+type);
      gl.shaderSource(s, source);
      gl.compileShader(s);
      gl.attachShader(p, s);
    }
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) {
      const said = gl.getAttachedShaders(p).map((s) => gl.getShaderInfoLog(s));
      throw new Error(`The graphics processor doesn't take our program: ${gl.getProgramInfoLog(p)} ${said.join(" ")}`);
    }
    return { p, at: (name) => gl.getUniformLocation(p, name) };
  }
  const colour = program(programs.place, programs.colour), smooth = program(programs.all, programs.smooth), cover = program(programs.place, programs.cover);
  const coverSize = cover.at("size");
  const [size, area, cell, way] = [colour.at("size"), smooth.at("area"), smooth.at("cell"), smooth.at("way")];
  gl.useProgram(colour.p);
  ["other", "kept", "once"].forEach((name, i) => gl.uniform1i(colour.at(name), i));

  function texture(format, w, h) {
    const t = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texStorage2D(gl.TEXTURE_2D, 1, format, w, h);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    return t;
  }
  const sheets = [1, 2].map((unit) => {
    gl.activeTexture(gl.TEXTURE0 + unit);
    return texture(gl.R8, programs.sheet, programs.sheet);
  });
  gl.activeTexture(gl.TEXTURE0);
  // What a quad looks at that looks at nothing: never the picture that it's drawn on.
  const nothing = texture(gl.RGBA8, 1, 1);
  gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
  gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ZERO, gl.ONE);
  gl.clearColor(0, 0, 0, 1);
  const quads = gl.createBuffer(), none = gl.createVertexArray();
  gl.bindBuffer(gl.ARRAY_BUFFER, quads);
  for (let i = 0; i < 4; i++) {
    gl.enableVertexAttribArray(i);
    gl.vertexAttribDivisor(i, 1);
  }

  /** The pictures by their number, and those that wait for another use. */
  const all = new Map();
  let spare = [], count = 0;
  function make(w, h, format = gl.RGBA8) {
    const i = spare.findIndex((s) => s.w === w && s.h === h && s.format === format);
    if (i >= 0) return spare.splice(i, 1)[0];
    const t = texture(format, w, h), on = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, on);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t, 0);
    return { t, on, w, h, format, since: 0 };
  }
  function free(one) {
    one.since = count;
    spare.push(one);
  }
  function drop(one) {
    gl.deleteFramebuffer(one.on);
    gl.deleteTexture(one.t);
  }
  function on(one) {
    gl.bindFramebuffer(gl.FRAMEBUFFER, one.on);
    gl.viewport(0, 0, one.w, one.h);
  }

  function blur(from, x, y, w, h, n) {
    const [cw, ch] = [Math.ceil(w / n), Math.ceil(h / n)];
    let [to, other] = [make(cw, ch), make(cw, ch)];
    gl.useProgram(smooth.p);
    gl.bindVertexArray(none);
    gl.disable(gl.BLEND);
    const pass = (source, cells, across, down) => {
      on(to);
      gl.bindTexture(gl.TEXTURE_2D, source.t);
      gl.uniform1i(cell, cells);
      gl.uniform2i(way, across, down);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      [to, other] = [other, to];
    };
    gl.uniform4i(area, x, y, w, h);
    pass(from, n, 0, 0);
    for (let i = 0; i < 2; i++) {
      pass(other, 0, 1, 0);
      pass(other, 0, 0, 1);
    }
    free(to);
    gl.useProgram(colour.p);
    gl.bindVertexArray(null);
    return other;
  }

  /** The quads from here on, one for each time that a corner is drawn. */
  const quadsFrom = (first) => {
    for (let k = 0; k < 4; k++) gl.vertexAttribIPointer(k, 4, gl.INT, 64, first * 64 + k * 16);
  };

  return (/** @type {Int32Array} */ orders, numbers, bytes, w, h) => {
    count++;
    const old = all.get(0);
    if (old?.w !== w || old.h !== h) {
      if (old) drop(old);
      // While someone pulls at the window, each size comes once, and those before would fill the memory.
      spare.forEach(drop);
      spare = [];
      all.set(0, make(w, h));
      gl.canvas.width = w;
      gl.canvas.height = h;
    }
    gl.bufferData(gl.ARRAY_BUFFER, numbers, gl.STREAM_DRAW);
    for (let i = 0; i < orders.length;) {
      const next = (n) => orders.subarray(i, i += n);
      switch (orders[i++]) {
        case 0: { // DRAW
          const [to, from, first, many] = next(4), target = all.get(to);
          on(target);
          gl.enable(gl.BLEND);
          gl.uniform2f(size, target.w, target.h);
          gl.bindTexture(gl.TEXTURE_2D, from ? all.get(from).t : nothing);
          quadsFrom(first);
          gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, many);
          break;
        }
        case 1: { // NEW
          const [id, w, h] = next(3), one = make(w, h);
          all.set(id, one);
          on(one);
          gl.clear(gl.COLOR_BUFFER_BIT);
          break;
        }
        case 2: { // FREE
          const [id] = next(1);
          free(all.get(id));
          all.delete(id);
          break;
        }
        case 3: { // TAKE
          const [id, from, x, y, w, h] = next(6), one = make(w, h);
          all.set(id, one);
          gl.bindFramebuffer(gl.FRAMEBUFFER, all.get(from).on);
          gl.bindTexture(gl.TEXTURE_2D, one.t);
          gl.copyTexSubImage2D(gl.TEXTURE_2D, 0, 0, 0, x, y, w, h);
          break;
        }
        case 4: { // LOAD
          const [id, x, y, w, h, at] = next(6);
          gl.bindTexture(gl.TEXTURE_2D, all.get(id).t);
          gl.texSubImage2D(gl.TEXTURE_2D, 0, x, y, w, h, gl.RGBA, gl.UNSIGNED_BYTE, bytes, at);
          break;
        }
        case 5: { // MASK
          const [sheet, x, y, w, h, at] = next(6);
          gl.bindTexture(gl.TEXTURE_2D, sheets[sheet]);
          gl.texSubImage2D(gl.TEXTURE_2D, 0, x, y, w, h, gl.RED, gl.UNSIGNED_BYTE, bytes, at);
          break;
        }
        case 6: { // BLUR
          const [id, from, x, y, w, h, n] = next(7);
          all.set(id, blur(all.get(from), x, y, w, h, n));
          break;
        }
        case 7: { // COVER
          const [id, w, h, first, many] = next(5), one = make(w, h, gl.RGBA16F);
          all.set(id, one);
          on(one);
          gl.clearBufferfv(gl.COLOR, 0, [0, 0, 0, 0]);
          gl.useProgram(cover.p);
          gl.uniform2f(coverSize, w, h);
          gl.enable(gl.BLEND);
          gl.blendFunc(gl.ONE, gl.ONE);
          gl.bindTexture(gl.TEXTURE_2D, nothing);
          quadsFrom(first);
          gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, many);
          gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ZERO, gl.ONE);
          gl.useProgram(colour.p);
          break;
        }
      }
    }
    // A browser counts its rows from the bottom.
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, all.get(0).on);
    gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, null);
    gl.blitFramebuffer(0, 0, w, h, 0, h, w, 0, gl.COLOR_BUFFER_BIT, gl.NEAREST);
    spare = spare.filter((s) => count - s.since < SPARE || drop(s));
  };
}

/**
 * The way to the graphics processor, or nothing if there is none that is faster than we are. What it returns begins with it
 * once the program is here, and says whether that worked. When the processor loses everything, as after a phone slept, the
 * machine draws all of it again.
 */
function accelerate(canvas) {
  const gl = canvas.getContext("webgl2", { alpha: false, antialias: false, depth: false, failIfMajorPerformanceCaveat: true });
  if (!gl) return;
  // This canvas can't show anything else from now on, so without the processor the page needs another one.
  const plain = () => off({ plain: true });
  const begin = () => {
    try {
      wasm.graphics();
      paint = graphics(gl, programs);
      return true;
    } catch (e) {
      console.error(e);
      plain();
      return false;
    }
  };
  let waits;
  canvas.addEventListener("webglcontextlost", (e) => {
    e.preventDefault();
    paint = () => {};
    waits = setTimeout(plain, 5000);
  });
  canvas.addEventListener("webglcontextrestored", () => {
    clearTimeout(waits);
    if (begin()) send({ graphics: null });
  });
  return begin;
}

/** Which requests may go out, and when, was decided before they come here. */
async function carry({ id, method, url, headers, body, onlyHere }) {
  // Our own server. This has to be as in the page, or it couldn't use the connection that the page has open.
  const ours = !url.includes("://"), credentials = ours ? "same-origin" : "omit";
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
  postMessage({ disk: !!file });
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
  let socket;
  const join = () => send({ rejoin: null });
  function connect() {
    const mine = socket = new WebSocket(address);
    // A long note comes in parts. The last one ends with a new line.
    let parts = [];
    mine.onopen = () => mine === socket && join();
    mine.onmessage = ({ data }) => {
      if (mine !== socket) return;
      // It came back as another version, and the page has to be from that too.
      if (data === "old") return postMessage({ old: true });
      parts.push(data);
      if (!data.endsWith("\n")) return send({ coming: null });
      const note = parts.join("");
      parts = [];
      send("note", new TextEncoder().encode(note));
    };
    mine.onclose = () => {
      if (mine !== socket) return;
      join();
      setTimeout(() => mine === socket && connect(), 1000);
    };
  }
  link = {
    say: (note) => socket.readyState === 1 && socket.send(note),
    // A connection can be dead without saying so. The program notices, and what was on it is already given up.
    again() {
      const old = socket;
      connect();
      old.close();
    },
  };
  connect();
}

others.onmessage = ({ data }) => {
  if (data.note) send("note", new TextEncoder().encode(data.note));
  // One that is still starting looks for the machine when it's done.
  else if (data.yours && timer && !held) wait(data.yours === name ? 0 : 500);
  else if (data.power !== undefined) off({ power: data.power });
};

onmessage = async ({ data }) => {
  if (data.job) {
    let over;
    try {
      runs = data.runs;
      over = work(data.job);
    } catch (e) {
      console.warn("An app was stopped", e);
    }
    return postMessage({ over });
  }
  if (data.program) return arrived(data.program);
  if (data.sharp) return (sharp = 0), sharpen(wanted = data.sharp);
  if (!data.canvas) return send(data);
  const fast = data.plain ? undefined : accelerate(data.canvas);
  if (!fast) context = data.canvas.getContext("2d", { alpha: false });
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
    // Then the page starts another worker, without it.
    if (fast && !fast()) return;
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
    if (fast) send({ graphics: null });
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
