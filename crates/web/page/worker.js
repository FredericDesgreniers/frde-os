// One tab's hardware, in a worker: its disk, clock, screen, way out and the other tabs.
// Only one tab can have the disk. The machine runs there, and the others follow it.
// It has to be a worker, because only there can a file be written and flushed
// before the next line runs, and the machine counts on that.
// The machine sees a disk of this many bytes: a map of what was written, and then the rest.
const BYTES = (64 << 20) + 8192;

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
  file = head = undefined;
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
  lock: () => postMessage({ lock: !!known?.locked }),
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

// <spaces>
/** Spaces that are kept at once. Another one that is needed again starts again. */
const SPACES = 24;
/** Bytes of memory that all of those may have together. `web.sh` says how much one can have, and the browser holds it to that. */
const HELD = 1 << 30;
/** Bytes that functions may take that one adds to itself, how many the browser needs for each, and the most that it makes of one byte of instructions: Chrome makes 26 of the worst. */
const ADDED = 512 << 20, EACH = 12 << 10, GROWS = 32;
/** What those can be made of: types, what they ask for, functions, their names and what they do. The types are only of functions, that take and give an i32, i64, f32, f64 or v128. */
const TYPES = 1, PARTS = [TYPES, 2, 3, 7, 10], FUNCTION = 0x60, NUMBERS = [0x7f, 0x7e, 0x7d, 0x7c, 0x7b];

/**
 * A program that runs one app, with memory of its own. It can only reach what is here.
 * @param {{ code: WebAssembly.Module, said: number, name: number }} runs The most that it may say, and that the name of a file can have, are from `crates/app`.
 * @param {{ now: number, read(path: string): Uint8Array | undefined, files(): Uint8Array }} host
 */
function space(runs, host) {
  let own, found, until = 0, added = 0;
  const wrong = (what) => { throw new RangeError(what); };
  const bytes = (at, length) => new Uint8Array(own.memory.buffer, at, length);
  const find = (what) => ((found = what), what ? what.length : -1);
  const border = {
    read: (at, n) => n >>> 0 > runs.name ? wrong("a long name") : find(host.read(new TextDecoder().decode(bytes(at, n)))),
    files: () => find(host.files()),
    take: (at) => bytes(at, found.length).set(found),
    now: () => host.now,
    more: () => (performance.now() < until ? 1 : 0),
    make(at, n) {
      const code = bytes(at, n);
      if ((added += code.length * GROWS + EACH) > ADDED) wrong("too many functions");
      if (!onlyFunctions(code)) wrong("more than functions");
      const one = new WebAssembly.Instance(new WebAssembly.Module(code), { program: own });
      const place = own.table.grow(1);
      own.table.set(place, one.exports.run);
      return place;
    },
  };
  own = new WebAssembly.Instance(runs.code, { space: border }).exports;
  /** What it says to this. After so many milliseconds it's told to stop. */
  const ask = (what, patience) => {
    until = performance.now() + patience;
    bytes(own.inbox(what.length), what.length).set(what);
    const length = own.serve() >>> 0;
    if (length > runs.said) wrong("too much");
    return bytes(own.said() >>> 0, length).slice();
  };
  return { ask, held: () => own.memory.buffer.byteLength + added };
}

/**
 * Whether this has only functions, of plain numbers. WebAssembly also has memories of its own and values that the browser keeps for it,
 * such as arrays, and nothing would count what those take.
 */
function onlyFunctions(code) {
  let at = 8;
  const number = () => {
    let n = 0, b, shift = 0;
    do n += ((b = code[at++]) & 127) * 2 ** shift; while (b & 128 && (shift += 7) < 35);
    return n;
  };
  const plain = () => {
    const end = number() + at;
    while (at < end) if (!NUMBERS.includes(code[at++])) return false;
    return at === end;
  };
  while (at < code.length) {
    const part = code[at++], end = number() + at;
    if (!PARTS.includes(part)) return false;
    if (part === TYPES) {
      for (let left = number(); left > 0; left--) if (code[at++] !== FUNCTION || !plain() || !plain()) return false;
      if (at !== end) return false;
    }
    at = end;
  }
  return at === code.length;
}

/** The spaces by their number, the one that was used last at the end. */
const spaces = new Map(), jobs = new Map();
let runs, said, took = 0;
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
  runs: (at, n, said, name) => (runs = { code: new WebAssembly.Module(bytes(at, n)), said, name }),
  /** Answers how long what it said is, or less than 0 if it did what it can't. */
  ask(who, at, n, patience) {
    const begun = performance.now(), what = bytes(at, n).slice();
    try {
      const one = spaces.get(who) ?? space(runs, files);
      spaces.delete(who);
      spaces.set(who, one);
      said = one.ask(what, patience);
      const held = () => [...spaces.values()].reduce((all, s) => all + s.held(), 0);
      while (spaces.size > SPACES || held() > HELD) spaces.delete(spaces.keys().next().value);
      return said.length;
    } catch (e) {
      console.warn("An app was stopped", e);
      spaces.delete(who);
      return -1;
    } finally {
      took = performance.now() - begun;
    }
  },
  answer: (at) => bytes(at, said.length).set(said),
  took: () => took,
  close: (who) => void spaces.delete(who),
  /** Runs something without an end that anyone knows of in a worker of its own, which can be stopped. */
  begin(job, at, n) {
    const own = new Worker(self.location.href);
    jobs.set(job, own);
    const over = (what) => {
      own.terminate();
      if (!jobs.delete(job) || !timer) return;
      run(() => {
        if (what) {
          const { read, said } = what, box = wasm.host_box(read.length + said.length);
          bytes(box, read.length).set(read);
          bytes(box + read.length, said.length).set(said);
        }
        wasm.host_done(job, what ? what.read.length : -1);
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
function work({ all, now, files, names }) {
  const encode = (s) => new TextEncoder().encode(s), read = new Set();
  let listed = false;
  const one = space(runs, {
    now,
    read(path) {
      if (!Object.hasOwn(files, path)) return;
      read.add(path);
      return encode(files[path]);
    },
    files() {
      listed = true;
      return encode(names);
    },
  });
  let last;
  for (const what of all) last = one.ask(encode(what), Infinity);
  return { said: last, read: encode(JSON.stringify({ files: [...read], listed })) };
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
    // What the browser keeps is readable for who has its files, so it keeps nothing.
    const r = await fetch(url, { method, headers: Object.fromEntries(headers), body: body || undefined, credentials, redirect, signal, cache: "no-store" });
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

// The disk. Its file is never readable without its key, which stands at the start of it. There the key is sealed too: with the secret that the
// person's passkey makes, or with one that everyone knows if the machine isn't locked. What opens and seals is `crates/vault/src/disk.rs`.
//
// A file is `frde_os.` and a number: twice a head, and then the records. A new lock is a new file, with a new key and the next number, and
// its head is written last. So the highest one with a head is the machine, whenever that was stopped, and what the browser may
// have kept of an older one doesn't say what the new key is.
const BLOCK = 4096, NONCE = 24, RECORD = 4608, MANY = 64, NAME = "frde_os.";
// Of a head: a hash of the rest, the sealed key, a salt that no other disk has, and which passkey it is, after its length.
const HEAD = 4096, HASH = 32, SEALED = NONCE + 32 + 16, SALT = HASH + SEALED, ID = SALT + 32 + 2;
const FULL = 2 * HEAD + BYTES / BLOCK * RECORD, EVERYONES = new Uint8Array(32);
const same = (a, b) => a.length === b.length && a.every((x, i) => x === b[i]);

async function headOf({ id, salt, key }) {
  const b = new Uint8Array(HEAD);
  b.set(key, HASH);
  b.set(salt, SALT);
  b.set([id.length & 255, id.length >> 8], ID - 2);
  b.set(id, ID);
  b.set(await hashOf(b));
  return b;
}
const hashOf = async (head) => new Uint8Array(await crypto.subtle.digest("SHA-256", head.subarray(HASH)));
/** What the head says, or nothing if it isn't whole. */
async function readHead(b) {
  if (!same(await hashOf(b), b.subarray(0, HASH))) return;
  return { key: b.slice(HASH, SALT), salt: b.slice(SALT, ID - 2), id: b.slice(ID, ID + b[ID - 2] + 256 * b[ID - 1]) };
}
/** One after the other, so that one is whole whenever this is stopped. The second one says that the first one was finished. */
function writeHead(handle, b) {
  for (const at of [0, HEAD]) {
    whole(handle.write(b, { at }), HEAD);
    handle.flush();
  }
}
const whole = (n, wanted) => {
  if (n !== wanted) throw new Error("The disk did only a part");
};

/** Its functions, and the memory that they work in. */
let vault;
const load = () => vault ??= WebAssembly.instantiateStreaming(fetch("vault.bin?v=VERSION")).then(({ instance: { exports } }) => {
  const { memory, seal, open, seal_key, open_key } = exports;
  const secret = new Uint8Array(memory.buffer, exports.key(), 32), records = new Uint8Array(memory.buffer, exports.records(), MANY * RECORD);
  return {
    /** The key `inside`, sealed so that only `key` opens it. */
    sealKey(key, inside) {
      secret.set(key);
      crypto.getRandomValues(records.subarray(0, NONCE));
      records.set(inside, NONCE);
      seal_key();
      return records.slice(0, SEALED);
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
      // What an earlier call left after the tag would be written too.
      records.fill(0, 0, n * RECORD);
      for (let i = 0; i < n; i++) {
        crypto.getRandomValues(records.subarray(i * RECORD, i * RECORD + NONCE));
        records.set(from.subarray(i * BLOCK, (i + 1) * BLOCK), i * RECORD + NONCE);
      }
      seal(place, n);
      return records.subarray(0, n * RECORD);
    },
    /** Opens what `read` puts there into `to`. */
    open(key, place, to, read) {
      const n = to.length / BLOCK;
      read(records.subarray(0, n * RECORD));
      secret.set(key);
      open(place, n);
      for (let i = 0; i < n; i++) to.set(records.subarray(i * RECORD + NONCE, i * RECORD + NONCE + BLOCK), i * BLOCK);
    },
  };
}, (e) => {
  vault = undefined;
  throw e;
});

/** The disk in a file, with nothing sealed for who uses it. A damaged block reads as one: the log has another copy. */
function unsealed(handle, safe, key, n) {
  /** The same for each part that fits. */
  function parts(all, at, f) {
    for (let i = 0; i < all.length; i += MANY * BLOCK) f(all.subarray(i, i + MANY * BLOCK), (at + i) / BLOCK);
  }
  const at = (place) => ({ at: 2 * HEAD + place * RECORD });
  return {
    n,
    read(to, { at: from }) {
      parts(to, from, (part, place) => safe.open(key, place, part, (r) => whole(handle.read(r, at(place)), r.length)));
      return to.length;
    },
    write(from, { at: to }) {
      parts(from, to, (part, place) => {
        const r = safe.seal(key, place, part);
        whole(handle.write(r, at(place)), r.length);
      });
      return from.length;
    },
    flush: () => handle.flush(),
    close: () => handle.close(),
  };
}

const use = async (folder, n) => (await folder.getFileHandle(NAME + n, { create: true })).createSyncAccessHandle();

/** The machine's file and its head, which is missing if it's damaged. Makes a new one if there is none, and then nothing else stays. */
async function open(safe) {
  const folder = await navigator.storage.getDirectory(), names = [];
  for await (const name of folder.keys()) if (name.startsWith(NAME)) names.push(name);
  const numbers = names.map((name) => name.slice(NAME.length)).filter((n) => /^[1-9]\d{0,9}$/.test(n)).map(Number).sort((a, b) => b - a);
  let found, handle;
  try {
    for (const n of numbers) {
      handle = await use(folder, n);
      const heads = new Uint8Array(2 * HEAD);
      handle.read(heads, { at: 0 });
      const copies = [heads.subarray(0, HEAD), heads.subarray(HEAD)], head = await readHead(copies[0]) ?? await readHead(copies[1]);
      // Another one may still be there, but it's an older one, and maybe one from before the lock.
      if (!head && copies[1].some((b) => b)) return { handle, n };
      if (head) {
        found = { handle, n, head };
        if (handle.getSize() < FULL) handle.truncate(FULL);
        break;
      }
      // It was stopped before it counted.
      handle.close();
    }
    if (!found) {
      const n = (numbers[0] ?? 0) + 1, [salt, key] = [0, 0].map(() => crypto.getRandomValues(new Uint8Array(32)));
      const note = await headOf({ id: [], salt, key: safe.sealKey(EVERYONES, key) });
      handle = await use(folder, n);
      handle.truncate(0);
      handle.truncate(FULL);
      writeHead(handle, note);
      found = { handle, n, head: await readHead(note), isNew: true };
    }
  } catch (e) {
    works(() => handle?.close());
    throw e;
  }
  for (const name of names) if (name !== NAME + found.n) await folder.removeEntry(name).catch(console.error);
  return found;
}

/** The key that this tab knows, with the salt of the disk that it's for, and whether that one is locked. The tabs tell each other, only in memory. */
let known, heard = () => {};
/** The head of the disk that this tab has. A tab that slept through something may tell us the key of an older one. */
let head;
function learn(k) {
  if (head && !same(head.salt, k.salt)) return;
  known = k;
  heard();
  if (asked) postMessage({ unlocked: true });
  asked = undefined;
}
const tell = (k) => (learn(k), others.postMessage({ known: k }));

/** The head of the machine that waits for its passkey, as this tab heard it. Without an `id` it's damaged, and nothing opens it. */
let asked;
function ask(one, wrong) {
  asked = one;
  postMessage({ locked: { id: one.id, salt: one.salt, wrong } });
}
/** Tries what a passkey made. Any tab can. */
async function tries(secret) {
  const one = asked, safe = await load().catch(console.error), key = one?.key && safe?.openKey(secret, one.key);
  if (one !== asked || !one) return;
  if (!safe) ask(one, "What opens the lock couldn't be loaded. Check your connection and try again.");
  else if (key) tell({ key, salt: one.salt, locked: true });
  else ask(one, "This passkey doesn't open the lock.");
}

/** The disk once it can be read, or nothing if the browser has none for us. If it's locked, that takes until someone opens it, in this tab or another. */
async function disk() {
  const safe = await load().catch((e) => (console.error(e), off({ missing: true })));
  // Then the page ends this worker.
  if (!safe) return new Promise(() => {});
  let found;
  // After a power cut it can take a moment to be free again.
  for (let tries = 0; tries < 12 && !found; tries++) {
    try {
      found = await open(safe);
    } catch (e) {
      if (e.name !== "NoModificationAllowedError") return console.error(e);
      await new Promise((r) => setTimeout(r, 150));
    }
  }
  if (!found) return;
  const { handle, n, isNew } = found, isOpen = found.head && !found.head.id.length, key = isOpen && safe.openKey(EVERYONES, found.head.key);
  head = found.head;
  if (!head || isOpen && !key) {
    head = undefined;
    const none = {};
    ask(none);
    others.postMessage({ locked: none });
    return new Promise(() => {});
  }
  if (isOpen) tell({ key, salt: head.salt, locked: false });
  else if (!known || !same(known.salt, head.salt)) {
    known = undefined;
    others.postMessage({ wants: "key" });
    // Another tab usually has it, and then nobody has to be asked.
    const asks = setTimeout(() => {
      ask(head);
      others.postMessage({ locked: head });
    }, 200);
    while (!known) await new Promise((r) => (heard = r));
    clearTimeout(asks);
  }
  // One of them may still wait for a passkey, from when another tab had the disk.
  others.postMessage({ known });
  return { file: unsealed(handle, safe, known.key, n), isNew };
}

/**
 * Locks the machine while it runs. All of its disk is copied to one with a new key, and compared. Then that one's head is written, which is what
 * makes it count, and only then the old one goes. Whenever this is stopped, the machine is whole in one of the two.
 */
async function lockUp({ id, salt, secret }) {
  const from = file, safe = await load(), folder = await navigator.storage.getDirectory();
  if (!from) throw new Error("There is no disk to lock");
  const n = from.n + 1, fresh = crypto.getRandomValues(new Uint8Array(32)), key = safe.sealKey(secret, fresh), note = await headOf({ id, salt, key });
  const handle = file === from && await use(folder, n);
  // The machine moved to another tab in the meantime. That one may have locked it, and then this is its file, so nothing may happen to it.
  if (file !== from) {
    if (handle) handle.close();
    throw new Error("The machine moved");
  }
  // Nothing waits from here on, so the machine stays here and can't write in between, and it notices none of this.
  try {
    const to = unsealed(handle, safe, fresh, n);
    handle.truncate(0);
    handle.truncate(FULL);
    const [part, back, empty] = [0, 0, 0].map(() => new Uint8Array(MANY * BLOCK));
    // By numbers of four bytes, because there are many.
    const equal = (a, b, n) => {
      const [x, y] = [a, b].map((all) => new Uint32Array(all.buffer, 0, n / 4));
      return x.every((one, i) => one === y[i]);
    };
    const each = (f) => {
      for (let at = 0; at < BYTES; at += part.length) {
        const n = Math.min(part.length, BYTES - at);
        from.read(part.subarray(0, n), { at });
        f(at, n);
      }
    };
    each((at, n) => equal(part, empty, n) || to.write(part.subarray(0, n), { at }));
    to.flush();
    each((at, n) => {
      to.read(back.subarray(0, n), { at });
      if (!equal(part, back, n)) throw new Error("The copy isn't the same");
    });
    if (!same(safe.openKey(secret, key) ?? [], fresh)) throw new Error("The lock doesn't open");
    writeHead(handle, note);
    for (const at of [0, HEAD]) {
      handle.read(back.subarray(0, HEAD), { at });
      if (!same(back.subarray(0, HEAD), note)) throw new Error("The lock can't be written");
    }
    // It counts from here.
    file = to;
  } catch (e) {
    console.error(e);
    // If its head stayed, the next start would believe it, and this machine goes on without it.
    const undone = works(() => {
      handle.truncate(0);
      handle.flush();
      return true;
    });
    works(() => handle.close());
    return { unsure: !undone };
  }
  head = { id: Uint8Array.from(id), salt, key };
  tell({ key: fresh, salt, locked: true });
  // If this fails, it's done at the next start.
  try {
    from.close();
    await folder.removeEntry(NAME + from.n);
  } catch (e) {
    console.error(e);
  }
  return { done: true };
}
/** Only the tab with the disk can lock it. The person can be in any other, and even in two at once, so one goes after the other. */
let locking = Promise.resolve();
const locks = (lock) => locking = locking.then(async () => {
  // It can also get one while it tries, in another tab.
  const said = !known?.locked && await lockUp(lock).catch((e) => console.error(e)) || (known?.locked ? { already: true } : {});
  for (const to of [self, others]) to.postMessage({ lockUp: { n: lock.n, ...said } });
  // Only a new start finds out which one counts.
  if (said.unsure) off({ crashed: true });
});

/** Starts the machine here, from what `disk` found. */
async function take(opening) {
  const found = await opening;
  file = found?.file;
  if (!timer) return close();
  postMessage({ disk: !!file });
  run(() => wasm.take(Date.now(), crypto.getRandomValues(new Uint32Array(1))[0], file ? BYTES : 0, found?.isNew ? 1 : 0));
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
  if (data.known) return learn(data.known);
  // Who has the machine but not its key says what it takes.
  if (data.wants) return known ? others.postMessage({ known }) : held && asked && others.postMessage({ locked: asked });
  if (data.locked) {
    if (known && data.locked.salt && same(known.salt, data.locked.salt)) others.postMessage({ known });
    else if (!head) ask(data.locked);
    return;
  }
  if (data.lock) return held && locks(data.lock);
  if (data.lockUp) return postMessage({ lockUp: data.lockUp });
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
    // The first picture is of the machine, if it's here. If it's elsewhere and locked, that tab says so.
    if (await first) await opening;
    else if (!elsewhere) others.postMessage({ wants: "key" });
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
