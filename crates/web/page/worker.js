// One tab's hardware, in a worker: its disk, clock, screen, way out and the other tabs.
// Only one tab can have the disk. The machine runs there, and the others follow it.
// It has to be a worker, because only there can a file be written and flushed
// before the next line runs, and the machine counts on that.
// A map of what was written comes before the disk itself, except in the old file.
const FILE = "frde_os.disk", OLD = "frde_os.img", BYTES = 64 << 20, MAP = 8192;
// Of a locked machine, the disk that only its key can read, and what the key is behind.
const SEALED = "frde_os.sealed", LOCK = "frde_os.lock";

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
  lock: () => postMessage({ lock: !!key }),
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
  approvals: (at, n) => postMessage({ approvals: text(at, n) }),
  prove: (at, n) => postMessage({ prove: text(at, n) }),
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
  const [size, area, cell] = [colour.at("size"), smooth.at("area"), smooth.at("cell")];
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
    const small = make(cw, ch), done = make(cw, ch);
    gl.useProgram(smooth.p);
    gl.bindVertexArray(none);
    gl.disable(gl.BLEND);
    gl.uniform4i(area, x, y, w, h);
    for (const [to, source, cells] of [[small, from, n], [done, small, 0]]) {
      on(to);
      gl.bindTexture(gl.TEXTURE_2D, source.t);
      gl.uniform1i(cell, cells);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    }
    free(small);
    gl.useProgram(colour.p);
    gl.bindVertexArray(null);
    return done;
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
    // What the browser keeps is readable for who has its files, so it keeps nothing that is private, or that a locked machine asked for.
    const cache = key || redirect === "error" ? "no-store" : "default";
    const r = await fetch(url, { method, headers: Object.fromEntries(headers), body: body || undefined, credentials, redirect, signal, cache });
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

// The lock. A machine that has one is only readable with its key, which is on the disk too, but only behind a secret that
// the person's passkey makes. The tabs give each other the key, so it's asked for once, until the last one closes.
// What opens and seals is `crates/vault/src/disk.rs`.
const BLOCK = 4096, NONCE = 24, RECORD = 4608, MANY = 64;
let vault, key, learn;
const learned = new Promise((r) => (learn = (k) => {
  // The page then leaves nothing about the machine with the browser either.
  if (!key) postMessage({ secured: true });
  r(key ??= k);
  // Now, because the connection can be gone by the time that the disk comes here.
  load().catch(() => {});
}));

/** Its functions, and the memory that they work in. */
const load = () => vault ??= WebAssembly.instantiateStreaming(fetch("vault.bin?v=VERSION")).then(({ instance: { exports } }) => {
  const { memory, seal, open, seal_key, open_key } = exports;
  const secret = new Uint8Array(memory.buffer, exports.key(), 32), records = new Uint8Array(memory.buffer, exports.records(), MANY * RECORD);
  return {
    /** A record with `inside` in it, a key of 32 bytes, that only `key` opens. */
    sealKey(key, inside) {
      const r = records.subarray(0, RECORD).fill(0);
      secret.set(key);
      crypto.getRandomValues(r.subarray(0, NONCE));
      r.set(inside, NONCE);
      seal_key();
      return r.slice();
    },
    /** The key in there, or nothing. */
    openKey(key, record) {
      records.set(record);
      secret.set(key);
      return open_key() ? records.slice(NONCE, NONCE + 32) : undefined;
    },
    /** Seals what is in `from`, so many bytes that it's whole blocks. It's valid until the next call. */
    seal(key, place, from) {
      const n = from.length / BLOCK;
      secret.set(key);
      for (let i = 0; i < n; i++) {
        crypto.getRandomValues(records.subarray(i * RECORD, i * RECORD + NONCE));
        records.set(from.subarray(i * BLOCK, (i + 1) * BLOCK), i * RECORD + NONCE);
      }
      seal(place, n);
      return records.subarray(0, n * RECORD);
    },
    /** Opens what `read` puts there into `to`, and returns whether all of it was as it was sealed. */
    open(key, place, to, read) {
      const n = to.length / BLOCK;
      read(records.subarray(0, n * RECORD));
      secret.set(key);
      const good = open(place, n) === n;
      for (let i = 0; i < n; i++) to.set(records.subarray(i * RECORD + NONCE, i * RECORD + NONCE + BLOCK), i * BLOCK);
      return good;
    },
  };
}, (e) => {
  vault = undefined;
  throw e;
});

/** A file that is only readable with this key, to use like any other. A damaged block reads as one: the log has another copy. */
function sealed(handle, vault, key) {
  /** The same for each part that fits. */
  function parts(all, at, f) {
    for (let i = 0; i < all.length; i += MANY * BLOCK) f(all.subarray(i, i + MANY * BLOCK), (at + i) / BLOCK);
  }
  const whole = (n, wanted) => {
    if (n !== wanted) throw new Error("The disk did only a part");
  };
  return {
    sealed: true,
    read(to, { at }) {
      parts(to, at, (part, place) => vault.open(key, place, part, (r) => whole(handle.read(r, { at: place * RECORD }), r.length)));
      return to.length;
    },
    write(from, { at }) {
      parts(from, at, (part, place) => {
        const r = vault.seal(key, place, part);
        whole(handle.write(r, { at: place * RECORD }), r.length);
      });
      return from.length;
    },
    flush: () => handle.flush(),
    close: () => handle.close(),
    getSize: () => handle.getSize() / RECORD * BLOCK,
  };
}

const has = (folder, name) => folder.getFileHandle(name).then(() => true, (e) => {
  // Any other reason says nothing, and taking it for "no" could hide a machine for good.
  if (e.name === "NotFoundError") return false;
  throw e;
});
const gone = (folder, name) => folder.removeEntry(name).catch((e) => {
  if (e.name !== "NotFoundError") throw e;
});
const use = async (folder, name) => (await folder.getFileHandle(name, { create: true })).createSyncAccessHandle();

/** What the key is behind, or nothing if there is no lock. It's written last, so without all of it there never was one. */
async function behind(folder) {
  if (!(await has(folder, LOCK))) return;
  const text = await (await (await folder.getFileHandle(LOCK)).getFile()).text();
  try {
    const { id, salt, key, old } = JSON.parse(text);
    if (id.length && salt.length === 32 && key.length === RECORD) return { id, salt, key, old };
  } catch {} // It isn't whole.
}

/** The disk's file. A machine from before the map keeps the one it has. */
async function open() {
  const folder = await navigator.storage.getDirectory(), plain = await has(folder, FILE), before = await has(folder, OLD);
  if (await has(folder, SEALED)) {
    const lock = await behind(folder);
    if (lock || !plain && !before) {
      const handle = await use(folder, SEALED);
      // It was stopped before these were gone. The machine is behind the lock now, and nobody should find it here.
      for (const name of lock ? [FILE, OLD] : []) await gone(folder, name).catch(console.error);
      return { handle, isNew: false, old: !!lock?.old, locked: true };
    }
    // It was stopped before there was a lock, so the machine is where it was.
    for (const name of [LOCK, SEALED]) await gone(folder, name);
  }
  const old = !plain && before, handle = await use(folder, old ? OLD : FILE);
  const isNew = handle.getSize() === 0;
  const size = old ? BYTES : BYTES + MAP;
  if (handle.getSize() < size) handle.truncate(size);
  return { handle, isNew, old };
}

/** If there is a lock, waits until someone opens it, in this tab or another. */
async function unlocked() {
  let lock, broken = false;
  try {
    const folder = await navigator.storage.getDirectory();
    lock = await behind(folder);
    broken = !lock && await has(folder, SEALED) && !(await has(folder, FILE)) && !(await has(folder, OLD));
  } catch {
    return; // Then there is no disk either.
  }
  if (!lock && !broken) return;
  others.postMessage({ wants: "key" });
  // Another tab usually has it, and then nobody has to be asked.
  const asks = setTimeout(() => postMessage({ locked: lock ? { id: lock.id, salt: lock.salt } : {} }), 200);
  tries = async (secret) => {
    const say = (wrong) => postMessage({ locked: { id: lock.id, salt: lock.salt, wrong } });
    const safe = await load().catch(() => {});
    if (!safe) return say("What opens the lock couldn't be loaded. Check your connection and try again.");
    const found = safe.openKey(secret, lock.key);
    if (!found) return say("This passkey doesn't open the lock.");
    learn(found);
    others.postMessage({ key });
  };
  await learned;
  clearTimeout(asks);
  postMessage({ unlocked: true });
}
/** Tries what a passkey made. */
let tries = async (_) => {};

/**
 * Locks the machine while it runs. All of its disk is copied to a sealed one, and compared. Then the lock is written, which is what
 * makes that one count, and only then the readable one goes. Whenever this is stopped, the machine is whole in one of the two.
 */
async function lockUp({ id, salt, secret }) {
  if (key) return { already: true };
  const plain = file, folder = await navigator.storage.getDirectory(), safe = await load();
  if (!plain) throw new Error("There is no disk to lock");
  const opened = [];
  try {
    for (const name of [SEALED, LOCK]) opened.push(await use(folder, name));
    // Nothing waits from here on, so the machine can't write in between, and it notices none of this.
    if (file !== plain || key) throw new Error("The machine moved");
    const [handle, note] = opened, fresh = crypto.getRandomValues(new Uint8Array(32)), to = sealed(handle, safe, fresh), size = plain.getSize();
    [handle, note].forEach((h) => h.truncate(0));
    handle.truncate(size / BLOCK * RECORD);
    const [from, back, empty] = [0, 0, 0].map(() => new Uint8Array(MANY * BLOCK));
    // By numbers of four bytes, because there are many.
    const same = (a, b, n) => {
      const [x, y] = [a, b].map((all) => new Uint32Array(all.buffer, 0, n / 4));
      return x.every((one, i) => one === y[i]);
    };
    const each = (f) => {
      for (let at = 0; at < size; at += from.length) {
        const n = Math.min(from.length, size - at), part = from.subarray(0, n);
        if (plain.read(part, { at }) !== n) throw new Error("The disk can't be read");
        f(part, at, n);
      }
    };
    each((part, at, n) => same(from, empty, n) || to.write(part, { at }));
    to.flush();
    each((part, at, n) => {
      to.read(back.subarray(0, n), { at });
      if (!same(from, back, n)) throw new Error("The copy isn't the same");
    });
    const old = size === BYTES, text = JSON.stringify({ id, salt: [...salt], key: [...safe.sealKey(secret, fresh)], old });
    const words = new TextEncoder().encode(text);
    if (note.write(words, { at: 0 }) !== words.length) throw new Error("The lock can't be written");
    note.flush();
    const there = new Uint8Array(words.length);
    note.read(there, { at: 0 });
    if (!safe.openKey(secret, JSON.parse(new TextDecoder().decode(there)).key)?.every((b, i) => b === fresh[i])) throw new Error("The lock doesn't open");
    // It counts from here.
    file = to;
    learn(fresh);
  } catch (e) {
    // If a lock stayed, the next start would believe it, and this machine goes on without it. The empty files go at the next start.
    // Never by their names: they can be those of someone else by then.
    try {
      const [handle, note] = opened;
      note?.truncate(0);
      note?.flush();
      handle?.truncate(0);
    } catch (e) {
      console.error(e);
      off({ crashed: true });
    }
    opened.forEach((h) => works(() => h.close()));
    throw e;
  }
  others.postMessage({ key });
  // If this fails, it's done at the next start.
  try {
    opened[1].close();
    plain.close();
    for (const name of [FILE, OLD]) await gone(folder, name);
  } catch (e) {
    console.error(e);
  }
  return { done: true };
}
/** Only the tab with the disk can lock it. The person can be in any other, and even in two at once, so one goes after the other. */
let locking = Promise.resolve();
const locks = (lock) => locking = locking.then(async () => {
  const said = await lockUp(lock).catch((e) => (console.error(e), {}));
  for (const to of [self, others]) to.postMessage({ lockUp: { n: lock.n, ...said } });
});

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
  if (found?.locked) {
    // It was locked while this tab didn't listen, so begin again, and ask for the passkey.
    if (!key) return off({ power: true });
    const safe = await load().catch(() => {});
    if (!safe || !timer) return off({ crashed: true });
    file = sealed(file, safe, key);
  }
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
  if (data.key) return learn(data.key);
  if (data.wants) return key && others.postMessage({ key });
  if (data.lock) return held && locks(data.lock);
  if (data.lockUp) return postMessage({ lockUp: data.lockUp });
  if (data.note) send("note", new TextEncoder().encode(data.note));
  // One that is still starting looks for the machine when it's done.
  else if (data.yours && timer && !held) wait(data.yours === name ? 0 : 500);
  else if (data.power !== undefined) off({ power: data.power });
};

onmessage = async ({ data }) => {
  if (data.program) return arrived(data.program);
  if (data.sharp) return (sharp = 0), sharpen(wanted = data.sharp);
  if (data.secret) return tries(data.secret);
  if (data.lock) return held ? locks(data.lock) : others.postMessage({ lock: data.lock });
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
    if (!elsewhere) await unlocked();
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
