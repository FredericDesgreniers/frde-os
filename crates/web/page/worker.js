const BYTES_FOR_THE_MAP_OF_WHAT_WAS_WRITTEN = 8192;
const BYTES = (64 << 20) + BYTES_FOR_THE_MAP_OF_WHAT_WAS_WRITTEN;

let arrived;
const program = new Promise((r) => (arrived = r));
let wasm, completeTheMachine = () => {}, context, paint, programs, file, timer, image, name, stepped = 0, shown = false;
let held = false, letGoOfTheLock = () => {}, stopWaitingForTheLock = () => {};
const NOBODY_TO_TALK_TO = { postMessage() {} };
const CHANNEL_ONLY_FOR_PAGES_THAT_UNDERSTAND_US = "frde_os VERSION";
const others = navigator.locks ? new BroadcastChannel(CHANNEL_ONLY_FOR_PAGES_THAT_UNDERSTAND_US) : NOBODY_TO_TALK_TO;
let wayToAnotherComputer;
const bytes = (at, length) => new Uint8Array(wasm.memory.buffer, at, length);
const text = (at, length) => new TextDecoder().decode(bytes(at, length));

function off(what) {
  clearInterval(timer);
  timer = undefined;
  stopWaitingForTheLock();
  close();
  postMessage(what);
}

function close() {
  file?.close();
  file = headOfTheDiskHere = undefined;
  postMessage({ disk: false });
}

const holdTheLockWhile = (name, options, f) => navigator.locks ? navigator.locks.request(name, options, f) : f({});

function runOrStartAgainFromTheDisk(f) {
  try {
    f();
  } catch (e) {
    console.error(e);
    off(e instanceof DidNotArrive ? { didNotArrive: true } : { crashed: true });
  }
}

let pixelsWanted = 1, pixelsNow = 1, mostPixelsWhileItMoves = 3, slowLately = 0, lastMovedAt = 0;

function sharpen(to) {
  slowLately = 0;
  if (to !== pixelsNow) send({ sharp: (pixelsNow = to) });
}

const TOO_SHORT_TO_HAVE_DRAWN_MS = 2, TOO_LONG_TO_LOOK_SMOOTH_MS = 14, STILL_AFTER_MS = 250;
const SLOW_STEPS_UNTIL_IT_IS_SURE = 30, SLOW_STEPS_ONCE_IT_IS_KNOWN = 3;
function smoothBeforeSharpWhileItMoves(took, now) {
  if (took < TOO_SHORT_TO_HAVE_DRAWN_MS) {
    if (now - lastMovedAt > STILL_AFTER_MS) sharpen(pixelsWanted);
    return;
  }
  lastMovedAt = now;
  if (pixelsNow < 2) return;
  slowLately = Math.max(0, slowLately + (took > TOO_LONG_TO_LOOK_SMOOTH_MS ? 1 : -0.5));
  if (slowLately < (mostPixelsWhileItMoves < pixelsNow ? SLOW_STEPS_ONCE_IT_IS_KNOWN : SLOW_STEPS_UNTIL_IT_IS_SURE)) return;
  mostPixelsWhileItMoves = Math.min(mostPixelsWhileItMoves, pixelsNow - 1);
  sharpen(mostPixelsWhileItMoves);
}
const step = () => runOrStartAgainFromTheDisk(() => {
  stepped = performance.now();
  wasm.step(Date.now(), stepped);
  const now = performance.now();
  smoothBeforeSharpWhileItMoves(now - stepped, now);
});

function stepForEachPictureOfTheDisplay() {
  if (!timer) return;
  requestAnimationFrame(stepForEachPictureOfTheDisplay);
  step();
}

const oneIfItWorked = (f) => {
  try {
    return f() ? 1 : 0;
  } catch (e) {
    console.error(e);
    return 0;
  }
};

const page = {
  log: (at, n) => console.log(text(at, n)),
  disk_read: (from, at, n) => oneIfItWorked(() => file.read(bytes(at, n), { at: from }) === n),
  disk_write: (to, at, n) => oneIfItWorked(() => file.write(bytes(at, n), { at: to }) === n),
  disk_flush: () => oneIfItWorked(() => (file.flush(), true)),
  ask_to_lock: (inPlace) => postMessage({ lock: !!keyOfTheDisk?.locked, inPlace: inPlace === 1 }),
  request: (at, n) => void carryAsItMayGoOutNow(JSON.parse(text(at, n))),
  show(at, w, h, x, y, partW, partH) {
    if (context.canvas.width !== w || context.canvas.height !== h) {
      context.canvas.width = w;
      context.canvas.height = h;
    }
    const pixels = wasm.memory.buffer, itMovedAsTheMemoryGrew = image?.data.buffer !== pixels;
    if (itMovedAsTheMemoryGrew || image.data.byteOffset !== at || image.width !== w || image.height !== h) {
      image = new ImageData(new Uint8ClampedArray(pixels, at, w * h * 4), w, h);
    }
    context.putImageData(image, 0, 0, x, y, partW, partH);
    if (!shown) postMessage({ shown: true });
    shown = true;
  },
  paint(orders, count, quads, numbersInQuads, at, length, w, h) {
    const { buffer } = wasm.memory;
    paint(new Int32Array(buffer, orders, count), new Int32Array(buffer, quads, numbersInQuads), bytes(at, length), w, h);
    if (!shown) postMessage({ shown: true });
    shown = true;
  },
  programs: (at, n) => (programs = JSON.parse(text(at, n))),
  texts_to_type_in: (at, n) => postMessage({ texts: JSON.parse(text(at, n)) }),
  maps: (at, n) => postMessage({ maps: JSON.parse(text(at, n)) }),
  words: (at, n) => postMessage({ words: JSON.parse(text(at, n)) }),
  steps_back: (depth) => postMessage({ depth }),
  theme: (at, n) => postMessage({ theme: text(at, n) }),
  copied: (at, n) => postMessage({ copied: text(at, n) }),
  power(onAgain) {
    others.postMessage({ power: onAgain === 1 });
    clearInterval(timer);
    timer = undefined;
    const UNTIL_ALL_TABS_HEARD_IT_MS = 300;
    setTimeout(() => off({ power: onAgain === 1 }), UNTIL_ALL_TABS_HEARD_IT_MS);
  },
  tell_the_other_tabs: (at, n) => wayToAnotherComputer ? wayToAnotherComputer.say(text(at, n)) : others.postMessage({ note: text(at, n) }),
  say_when_it_is_closed(at, n) {
    const gone = text(at, n);
    holdTheLockWhile(`frde_os tab ${gone}`, {}, () => send({ gone }));
  },
  let_go_of_the_disk(at, n) {
    close();
    others.postMessage({ yours: text(at, n) });
    letGoOfTheLock();
    waitForTheMachine({ andLetAnotherTabGoFirst: true });
  },
  remember_the_screen: (screen) => postMessage({ screen }),
  say_over_the_picture_unless_empty: (at, n) => postMessage({ trouble: text(at, n) }),
  reconnect: () => wayToAnotherComputer?.again(),
  handed_over: (at, n) => postMessage({ handedOver: JSON.parse(text(at, n)) }),
  "WHERE PROGRAMS RUN": null,
  open: (at, n) => postMessage({ open: text(at, n) }),
  ask_to_connect_google: () => postMessage({ connect: true }),
  sheet_for_approvals: (at, n) => postMessage({ approvals: text(at, n) }),
  show_that_a_person_is_here: (at, n) => postMessage({ prove: text(at, n) }),
  ask_to_erase_the_disk: () => postMessage({ startOver: true }),
};

const MOST_SPACES_AT_ONCE = 24;
const DID_WHAT_IT_CANT = -1, GOT_NO_MORE_MEMORY = -2;
const MOST_BYTES_OF_ALL_SPACES_TOGETHER = 1 << 30;
class NoMemory extends Error {}
const why = (e) => (e instanceof NoMemory ? GOT_NO_MORE_MEMORY : DID_WHAT_IT_CANT);
function space(runs, host, mostBytesOfMemory) {
  let own, found, until = 0;
  const wrong = (what) => { throw new RangeError(what); };
  const bytes = (at, length) => new Uint8Array(own.memory.buffer, at, length);
  const find = (what) => ((found = what), what ? what.length : -1);
  const allThatItCanReach = {
    read: (at, n) => n >>> 0 > runs.longestName ? wrong("a long name") : find(host.read(new TextDecoder().decode(bytes(at, n)))),
    files: () => find(host.files()),
    take: (at) => bytes(at, found.length).set(found),
    now: () => host.now,
    more: () => (performance.now() < until ? 1 : 0),
    left: () => Math.max(0, mostBytesOfMemory - own.memory.buffer.byteLength),
    nothing() { throw new NoMemory("nothing is left"); },
    make(at, n) {
      const added = new WebAssembly.Instance(new WebAssembly.Module(bytes(at, n)), { program: own });
      const place = own.table.grow(1);
      own.table.set(place, added.exports.run);
      return place;
    },
  };
  const begin = () => {
    try {
      return new WebAssembly.Instance(runs.code, { space: allThatItCanReach });
    } catch (e) {
      throw new NoMemory("the browser has none left", { cause: e });
    }
  };
  own = begin().exports;
  const ask = (what, msItMayTake) => {
    until = performance.now() + msItMayTake;
    bytes(own.inbox(what.length), what.length).set(what);
    const length = own.serve() >>> 0;
    if (length > runs.longestAnswer) wrong("too much");
    return bytes(own.said() >>> 0, length).slice();
  };
  return { ask, held: () => own.memory.buffer.byteLength };
}

const spaces = new Map(), jobs = new Map();
function putAtTheEndAsItWasUsedLast(who, one) {
  spaces.delete(who);
  spaces.set(who, one);
}
class DidNotArrive extends Error {}
function nowInsteadOfLater(name) {
  postMessage({ waits: true });
  try {
    const onItsWayToThePageAlready = new XMLHttpRequest(), andNothingElseHappensHereMeanwhile = false;
    onItsWayToThePageAlready.open("GET", name, andNothingElseHappensHereMeanwhile);
    onItsWayToThePageAlready.responseType = "arraybuffer";
    onItsWayToThePageAlready.send();
    if (onItsWayToThePageAlready.status !== 200) throw new Error(`${name} is ${onItsWayToThePageAlready.status}`);
    const code = new WebAssembly.Module(onItsWayToThePageAlready.response);
    postMessage({ waits: false });
    return code;
  } catch (e) {
    throw new DidNotArrive(`${name} didn't arrive`, { cause: e });
  }
}
let theRest;
function machineOf(code, page) {
  let isWhole = false;
  const first = new WebAssembly.Instance(code, { page, rest: { wait: () => ((theRest ??= nowInsteadOfLater("REST_NAME")), complete()) } }).exports;
  function complete() {
    if (isWhole) return;
    new WebAssembly.Instance(theRest, { page, first });
    isWhole = true;
  }
  if (theRest) complete();
  return { first, complete };
}
const waitForWhatRunsApps = () => void (runs.code ??= nowInsteadOfLater("APPS_NAME"));
let runs = {}, said, took = 0, memory = { inThePage: 0, onTheSide: 0 };
const hostOfTheSpaces = {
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

const running = {
  limits_of_apps(longestAnswer, longestName, inThePage, onTheSide) {
    Object.assign(runs, { longestAnswer, longestName });
    memory = { inThePage, onTheSide };
  },
  ask(who, at, n, msItMayTake) {
    waitForWhatRunsApps();
    const begun = performance.now(), what = bytes(at, n).slice();
    try {
      const one = spaces.get(who) ?? space(runs, hostOfTheSpaces, memory.inThePage);
      putAtTheEndAsItWasUsedLast(who, one);
      said = one.ask(what, msItMayTake);
      const held = () => [...spaces.values()].reduce((all, s) => all + s.held(), 0);
      while (spaces.size > MOST_SPACES_AT_ONCE || held() > MOST_BYTES_OF_ALL_SPACES_TOGETHER) spaces.delete(spaces.keys().next().value);
      return said.length;
    } catch (e) {
      console.warn("An app was stopped", e);
      spaces.delete(who);
      return why(e);
    } finally {
      took = performance.now() - begun;
    }
  },
  put_the_answer: (at) => bytes(at, said.length).set(said),
  ms_that_it_took: () => took,
  close: (who) => void spaces.delete(who),
  begin(job, at, n) {
    waitForWhatRunsApps();
    const workerOfTheJob = new Worker(self.location.href);
    jobs.set(job, workerOfTheJob);
    const over = (what) => {
      workerOfTheJob.terminate();
      if (!jobs.delete(job) || !timer) return;
      runOrStartAgainFromTheDisk(() => {
        if (typeof what !== "number") {
          const { read, said } = what, box = wasm.host_box(read.length + said.length);
          bytes(box, read.length).set(read);
          bytes(box + read.length, said.length).set(said);
        }
        wasm.host_done(job, typeof what === "number" ? what : what.read.length);
      });
    };
    workerOfTheJob.onmessage = ({ data }) => over(data.over);
    workerOfTheJob.onerror = () => over(DID_WHAT_IT_CANT);
    workerOfTheJob.postMessage({ job: JSON.parse(text(at, n)), runs, memory });
  },
  end(job) {
    jobs.get(job)?.terminate();
    jobs.delete(job);
  },
};
Object.assign(page, running);

function doTheJob({ all, now, files, names }) {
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
  }, memory.onTheSide);
  let lastAnswer;
  for (const what of all) lastAnswer = one.ask(encode(what), Infinity);
  return { said: lastAnswer, read: encode(JSON.stringify({ files: [...read], listed })) };
}

function send(event, body = new Uint8Array()) {
  if (!timer) return;
  runOrStartAgainFromTheDisk(() => {
    const json = new TextEncoder().encode(JSON.stringify(event));
    const at = wasm.inbox(json.length + body.length);
    bytes(at, json.length).set(json);
    bytes(at + json.length, body.length).set(body);
    wasm.event(Date.now(), json.length);
  });
}

const PICTURES_UNTIL_AN_UNUSED_PLACE_GOES = 60;

const [DRAW, NEW, FREE, TAKE, LOAD, MASK, BLUR, COVER] = [0, 1, 2, 3, 4, 5, 6, 7];
function graphics(gl, programs) {
  const canAddUpWhatCoversAPixel = gl.getExtension("EXT_color_buffer_float") || gl.getExtension("EXT_color_buffer_half_float");
  if (!canAddUpWhatCoversAPixel) throw new Error("The graphics processor can't draw maps");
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
  const neverThePictureThatIsDrawnOn = texture(gl.RGBA8, 1, 1);
  gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
  gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ZERO, gl.ONE);
  gl.clearColor(0, 0, 0, 1);
  const quads = gl.createBuffer(), none = gl.createVertexArray();
  gl.bindBuffer(gl.ARRAY_BUFFER, quads);
  for (let i = 0; i < 4; i++) {
    gl.enableVertexAttribArray(i);
    gl.vertexAttribDivisor(i, 1);
  }

  const all = new Map();
  let waitForAnotherUse = [], picturesSoFar = 0;
  function make(w, h, format = gl.RGBA8) {
    const i = waitForAnotherUse.findIndex((s) => s.w === w && s.h === h && s.format === format);
    if (i >= 0) return waitForAnotherUse.splice(i, 1)[0];
    const t = texture(format, w, h), on = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, on);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t, 0);
    return { t, on, w, h, format, since: 0 };
  }
  function free(one) {
    one.since = picturesSoFar;
    waitForAnotherUse.push(one);
  }
  function drop(one) {
    gl.deleteFramebuffer(one.on);
    gl.deleteTexture(one.t);
  }
  function dropAllOfOtherSizes() {
    waitForAnotherUse.forEach(drop);
    waitForAnotherUse = [];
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

  const quadsFrom = (first) => {
    for (let k = 0; k < 4; k++) gl.vertexAttribIPointer(k, 4, gl.INT, 64, first * 64 + k * 16);
  };

  return (orders, numbers, bytes, w, h) => {
    picturesSoFar++;
    const old = all.get(0);
    if (old?.w !== w || old.h !== h) {
      if (old) drop(old);
      dropAllOfOtherSizes();
      all.set(0, make(w, h));
      gl.canvas.width = w;
      gl.canvas.height = h;
    }
    gl.bufferData(gl.ARRAY_BUFFER, numbers, gl.STREAM_DRAW);
    for (let i = 0; i < orders.length;) {
      const next = (n) => orders.subarray(i, i += n);
      switch (orders[i++]) {
        case DRAW: {
          const [to, from, first, many] = next(4), target = all.get(to);
          on(target);
          gl.enable(gl.BLEND);
          gl.uniform2f(size, target.w, target.h);
          gl.bindTexture(gl.TEXTURE_2D, from ? all.get(from).t : neverThePictureThatIsDrawnOn);
          quadsFrom(first);
          gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, many);
          break;
        }
        case NEW: {
          const [id, w, h] = next(3), one = make(w, h);
          all.set(id, one);
          on(one);
          gl.clear(gl.COLOR_BUFFER_BIT);
          break;
        }
        case FREE: {
          const [id] = next(1);
          free(all.get(id));
          all.delete(id);
          break;
        }
        case TAKE: {
          const [id, from, x, y, w, h] = next(6), one = make(w, h);
          all.set(id, one);
          gl.bindFramebuffer(gl.FRAMEBUFFER, all.get(from).on);
          gl.bindTexture(gl.TEXTURE_2D, one.t);
          gl.copyTexSubImage2D(gl.TEXTURE_2D, 0, 0, 0, x, y, w, h);
          break;
        }
        case LOAD: {
          const [id, x, y, w, h, at] = next(6);
          gl.bindTexture(gl.TEXTURE_2D, all.get(id).t);
          gl.texSubImage2D(gl.TEXTURE_2D, 0, x, y, w, h, gl.RGBA, gl.UNSIGNED_BYTE, bytes, at);
          break;
        }
        case MASK: {
          const [sheet, x, y, w, h, at] = next(6);
          gl.bindTexture(gl.TEXTURE_2D, sheets[sheet]);
          gl.texSubImage2D(gl.TEXTURE_2D, 0, x, y, w, h, gl.RED, gl.UNSIGNED_BYTE, bytes, at);
          break;
        }
        case BLUR: {
          const [id, from, x, y, w, h, n] = next(7);
          all.set(id, blur(all.get(from), x, y, w, h, n));
          break;
        }
        case COVER: {
          const [id, w, h, first, many] = next(5), one = make(w, h, gl.RGBA16F);
          all.set(id, one);
          on(one);
          gl.clearBufferfv(gl.COLOR, 0, [0, 0, 0, 0]);
          gl.useProgram(cover.p);
          gl.uniform2f(coverSize, w, h);
          gl.enable(gl.BLEND);
          gl.blendFunc(gl.ONE, gl.ONE);
          gl.bindTexture(gl.TEXTURE_2D, neverThePictureThatIsDrawnOn);
          quadsFrom(first);
          gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, many);
          gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ZERO, gl.ONE);
          gl.useProgram(colour.p);
          break;
        }
      }
    }
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, all.get(0).on);
    gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, null);
    const [top, bottom] = [h, 0];
    gl.blitFramebuffer(0, 0, w, h, 0, top, w, bottom, gl.COLOR_BUFFER_BIT, gl.NEAREST);
    waitForAnotherUse = waitForAnotherUse.filter((s) => picturesSoFar - s.since < PICTURES_UNTIL_AN_UNUSED_PLACE_GOES || drop(s));
  };
}

function beginnerOfGraphicsFasterThanOurs(canvas) {
  const gl = canvas.getContext("webgl2", { alpha: false, antialias: false, depth: false, failIfMajorPerformanceCaveat: true });
  if (!gl) return;
  const askForAnotherCanvas = () => off({ plain: true });
  const drawAllAgainWithIt = () => send({ graphics: null });
  const begin = () => {
    try {
      wasm.graphics();
      paint = graphics(gl, programs);
      return true;
    } catch (e) {
      console.error(e);
      askForAnotherCanvas();
      return false;
    }
  };
  const MOST_THAT_IT_TAKES_TO_COME_BACK_MS = 5000;
  let waits;
  canvas.addEventListener("webglcontextlost", (e) => {
    e.preventDefault();
    paint = () => {};
    waits = setTimeout(askForAnotherCanvas, MOST_THAT_IT_TAKES_TO_COME_BACK_MS);
  });
  canvas.addEventListener("webglcontextrestored", () => {
    clearTimeout(waits);
    if (begin()) drawAllAgainWithIt();
  });
  return begin;
}

async function carryAsItMayGoOutNow({ id, method, url, headers, body, onlyHere }) {
  const asInThePageSoThatTheyShareAConnection = "same-origin";
  const ours = !url.includes("://"), credentials = ours ? asInThePageSoThatTheyShareAConnection : "omit";
  try {
    const saysWhoTheVisitorIs = headers.some(([name]) => name === "Authorization");
    const redirect = onlyHere || saysWhoTheVisitorIs ? "error" : "follow";
    const signal = AbortSignal.timeout(100_000);
    const keepsNothingInFilesThatOthersCanRead = "no-store";
    const r = await fetch(url, { method, headers: Object.fromEntries(headers), body: body || undefined, credentials, redirect, signal, cache: keepsNothingInFilesThatOthersCanRead });
    const type = r.headers.get("content-type") ?? "";
    const parts = [], reader = r.body?.getReader();
    for (let p; reader && !(p = await reader.read()).done; parts.push(p.value)) {
      const isTheModelWhichTakesSeconds = ours && r.ok;
      if (isTheModelWhichTakesSeconds) send({ part: { id } }, p.value);
    }
    const answer = new Uint8Array(await new Blob(parts).arrayBuffer());
    send({ answer: { id, status: r.status, headers: [["content-type", type]], truncated: false } }, answer);
  } catch {
    send({ failed: { id, reason: "it can't be reached" } });
  }
}

const LOCK_NAME_WITHOUT_ITS_NUMBER = "frde_os.";
const BLOCK = 4096, NONCE = 24, KEY = 32, TAG = 16, RECORD = 4608, RECORDS_AT_ONCE = 64;
const HEAD = 4096, HEADS = 2 * HEAD, HASH_OF_THE_REST = 32, SEALED_KEY = NONCE + KEY + TAG;
const AT_THE_KEY = HASH_OF_THE_REST, AT_THE_SALT = AT_THE_KEY + SEALED_KEY, AT_THE_IDS_LENGTH = AT_THE_SALT + 32, AT_THE_ID = AT_THE_IDS_LENGTH + 2;
const SIZE_OF_THE_FILE = HEADS + BYTES / BLOCK * RECORD, SECRET_THAT_EVERYONE_KNOWS = new Uint8Array(KEY);
const same = (a, b) => a.length === b.length && a.every((x, i) => x === b[i]);

async function headOf({ id, salt, key }) {
  const b = new Uint8Array(HEAD);
  b.set(key, AT_THE_KEY);
  b.set(salt, AT_THE_SALT);
  b.set([id.length & 255, id.length >> 8], AT_THE_IDS_LENGTH);
  b.set(id, AT_THE_ID);
  b.set(await hashOf(b));
  return b;
}
const hashOf = async (head) => new Uint8Array(await crypto.subtle.digest("SHA-256", head.subarray(HASH_OF_THE_REST)));
async function headIfItIsWhole(b) {
  if (!same(await hashOf(b), b.subarray(0, HASH_OF_THE_REST))) return;
  const length = b[AT_THE_IDS_LENGTH] + 256 * b[AT_THE_IDS_LENGTH + 1];
  return { key: b.slice(AT_THE_KEY, AT_THE_SALT), salt: b.slice(AT_THE_SALT, AT_THE_IDS_LENGTH), id: b.slice(AT_THE_ID, AT_THE_ID + length) };
}
function writeHeadsSoThatOneIsAlwaysWhole(handle, b) {
  for (const at of [0, HEAD]) {
    failUnlessAll(handle.write(b, { at }), HEAD);
    handle.flush();
  }
}
const failUnlessAll = (n, wanted) => {
  if (n !== wanted) throw new Error("The disk did only a part");
};

let vault;
const loadTheVault = () => vault ??= WebAssembly.instantiateStreaming(fetch("VAULT_NAME")).then(({ instance: { exports } }) => {
  const { memory, seal, open, seal_key, open_key } = exports;
  const secret = new Uint8Array(memory.buffer, exports.key(), KEY), records = new Uint8Array(memory.buffer, exports.records(), RECORDS_AT_ONCE * RECORD);
  return {
    sealKey(onlyThisOpensIt, key) {
      secret.set(onlyThisOpensIt);
      crypto.getRandomValues(records.subarray(0, NONCE));
      records.set(key, NONCE);
      seal_key();
      return records.slice(0, SEALED_KEY);
    },
    openKey(withThis, sealed) {
      records.set(sealed);
      secret.set(withThis);
      return open_key() ? records.slice(NONCE, NONCE + KEY) : undefined;
    },
    sealedUntilTheNextCall(key, place, wholeBlocks) {
      const n = wholeBlocks.length / BLOCK;
      secret.set(key);
      const leaveNothingOfEarlierCallsAfterTheTag = () => records.fill(0, 0, n * RECORD);
      leaveNothingOfEarlierCallsAfterTheTag();
      for (let i = 0; i < n; i++) {
        crypto.getRandomValues(records.subarray(i * RECORD, i * RECORD + NONCE));
        records.set(wholeBlocks.subarray(i * BLOCK, (i + 1) * BLOCK), i * RECORD + NONCE);
      }
      seal(place, n);
      return records.subarray(0, n * RECORD);
    },
    open(key, place, to, putRecordsIn) {
      const n = to.length / BLOCK;
      putRecordsIn(records.subarray(0, n * RECORD));
      secret.set(key);
      open(place, n);
      for (let i = 0; i < n; i++) to.set(records.subarray(i * RECORD + NONCE, i * RECORD + NONCE + BLOCK), i * BLOCK);
    },
  };
}, (e) => {
  vault = undefined;
  throw e;
});

function unsealedForWhoUsesIt(handle, vault, key, numberOfTheLock) {
  function inPartsThatFit(all, at, f) {
    for (let i = 0; i < all.length; i += RECORDS_AT_ONCE * BLOCK) f(all.subarray(i, i + RECORDS_AT_ONCE * BLOCK), (at + i) / BLOCK);
  }
  const at = (place) => ({ at: HEADS + place * RECORD });
  return {
    numberOfTheLock,
    read(to, { at: from }) {
      inPartsThatFit(to, from, (part, place) => vault.open(key, place, part, (r) => failUnlessAll(handle.read(r, at(place)), r.length)));
      return to.length;
    },
    write(from, { at: to }) {
      inPartsThatFit(from, to, (part, place) => {
        const r = vault.sealedUntilTheNextCall(key, place, part);
        failUnlessAll(handle.write(r, at(place)), r.length);
      });
      return from.length;
    },
    flush: () => handle.flush(),
    close: () => handle.close(),
  };
}

const openOrMake = async (folder, n) => (await folder.getFileHandle(LOCK_NAME_WITHOUT_ITS_NUMBER + n, { create: true })).createSyncAccessHandle();

const numbersOfLocksFromTheNewest = (names) => names.filter((name) => name.startsWith(LOCK_NAME_WITHOUT_ITS_NUMBER)).map((name) => name.slice(LOCK_NAME_WITHOUT_ITS_NUMBER.length)).filter((n) => /^[1-9]\d{0,9}$/.test(n)).map(Number).sort((a, b) => b - a);
async function readHeads(heads) {
  const [first, second] = [heads.subarray(0, HEAD), heads.subarray(HEAD, HEADS)], head = await headIfItIsWhole(first) ?? await headIfItIsWhole(second);
  const itCountedAsTheFirstWasFinished = second.some((b) => b);
  return { head, isDamagedAndAnyOlderOneMayBeFromBeforeTheLock: !head && itCountedAsTheFirstWasFinished };
}

async function openTheNewestOrMakeOneAndEraseOthers(vault) {
  const folder = await navigator.storage.getDirectory(), names = [];
  for await (const name of folder.keys()) if (name.startsWith(LOCK_NAME_WITHOUT_ITS_NUMBER)) names.push(name);
  const newestFirst = numbersOfLocksFromTheNewest(names);
  let found, handle;
  try {
    for (const n of newestFirst) {
      handle = await openOrMake(folder, n);
      const heads = new Uint8Array(HEADS);
      handle.read(heads, { at: 0 });
      const { head, isDamagedAndAnyOlderOneMayBeFromBeforeTheLock } = await readHeads(heads);
      if (isDamagedAndAnyOlderOneMayBeFromBeforeTheLock) return { handle, n };
      if (head) {
        found = { handle, n, head };
        if (handle.getSize() < SIZE_OF_THE_FILE) handle.truncate(SIZE_OF_THE_FILE);
        break;
      }
      handle.close();
    }
    if (!found) {
      const n = (newestFirst[0] ?? 0) + 1, [saltThatNoOtherDiskHas, key] = [0, 0].map(() => crypto.getRandomValues(new Uint8Array(KEY)));
      const head = await headOf({ id: [], salt: saltThatNoOtherDiskHas, key: vault.sealKey(SECRET_THAT_EVERYONE_KNOWS, key) });
      handle = await openOrMake(folder, n);
      handle.truncate(0);
      handle.truncate(SIZE_OF_THE_FILE);
      writeHeadsSoThatOneIsAlwaysWhole(handle, head);
      found = { handle, n, head: await headIfItIsWhole(head), isNew: true };
    }
  } catch (e) {
    oneIfItWorked(() => handle?.close());
    throw e;
  }
  for (const name of names) if (name !== LOCK_NAME_WITHOUT_ITS_NUMBER + found.n) await folder.removeEntry(name).catch(console.error);
  return found;
}

let keyOfTheDisk, heardTheKey = () => {};
let headOfTheDiskHere;
function learnUnlessItIsForAnOlderDisk(k) {
  if (headOfTheDiskHere && !same(headOfTheDiskHere.salt, k.salt)) return;
  keyOfTheDisk = k;
  heardTheKey();
  if (headThatWaitsForItsPasskey) {
    send({ unlocked: null });
    postMessage({ unlocked: true });
  }
  headThatWaitsForItsPasskey = undefined;
}
const learnAndTellTheOthers = (k) => (learnUnlessItIsForAnOlderDisk(k), others.postMessage({ known: k }));

const DAMAGED_SO_NOTHING_OPENS_IT = {};
let headThatWaitsForItsPasskey;
function askForItsPasskey(one, wrong) {
  headThatWaitsForItsPasskey = one;
  postMessage({ locked: { id: one.id, salt: one.salt, wrong } });
}
async function tryToOpenItFromAnyTab(secret) {
  const one = headThatWaitsForItsPasskey, vault = await loadTheVault().catch(console.error), key = one?.key && vault?.openKey(secret, one.key);
  if (one !== headThatWaitsForItsPasskey || !one) return;
  if (!vault) askForItsPasskey(one, "What opens the lock couldn't be loaded. Check your connection and try again.");
  else if (key) learnAndTellTheOthers({ key, salt: one.salt, locked: true });
  else askForItsPasskey(one, "This passkey doesn't open the lock.");
}

const UNTIL_THE_PAGE_ENDS_THIS_WORKER = new Promise(() => {}), UNTIL_THE_PERSON_STARTS_OVER = new Promise(() => {});
const TRIES_WHILE_A_GONE_TAB_STILL_HOLDS_IT = 12, MS_BETWEEN_THOSE = 150;
const MS_FOR_ANOTHER_TAB_TO_SAY_THE_KEY = 200;
async function diskOnceItIsOpen() {
  const vault = await loadTheVault().catch((e) => (console.error(e), off({ missing: true })));
  if (!vault) return UNTIL_THE_PAGE_ENDS_THIS_WORKER;
  let found;
  for (let tries = 0; tries < TRIES_WHILE_A_GONE_TAB_STILL_HOLDS_IT && !found; tries++) {
    try {
      found = await openTheNewestOrMakeOneAndEraseOthers(vault);
    } catch (e) {
      if (e.name !== "NoModificationAllowedError") return console.error(e);
      await new Promise((r) => setTimeout(r, MS_BETWEEN_THOSE));
    }
  }
  if (!found) return;
  const { handle, n, isNew, head } = found, isOpen = head && !head.id.length, key = isOpen && vault.openKey(SECRET_THAT_EVERYONE_KNOWS, head.key);
  if (!head || isOpen && !key) {
    headOfTheDiskHere = undefined;
    askForItsPasskey(DAMAGED_SO_NOTHING_OPENS_IT);
    others.postMessage({ locked: DAMAGED_SO_NOTHING_OPENS_IT });
    return UNTIL_THE_PERSON_STARTS_OVER;
  }
  headOfTheDiskHere = head;
  if (isOpen) learnAndTellTheOthers({ key, salt: head.salt, locked: false });
  else if (!keyOfTheDisk || !same(keyOfTheDisk.salt, head.salt)) {
    keyOfTheDisk = undefined;
    others.postMessage({ wants: "key" });
    const asks = setTimeout(() => {
      askForItsPasskey(head);
      others.postMessage({ locked: head });
    }, MS_FOR_ANOTHER_TAB_TO_SAY_THE_KEY);
    while (!keyOfTheDisk) await new Promise((r) => (heardTheKey = r));
    clearTimeout(asks);
  }
  const tellThoseWhoStillWaitForAPasskey = () => others.postMessage({ known: keyOfTheDisk });
  tellThoseWhoStillWaitForAPasskey();
  return { file: unsealedForWhoUsesIt(handle, vault, keyOfTheDisk.key, n), isNew };
}

async function lockUp({ id, salt, secret }) {
  const from = file, vault = await loadTheVault(), folder = await navigator.storage.getDirectory();
  if (!from) throw new Error("There is no disk to lock");
  const n = from.numberOfTheLock + 1, newKey = crypto.getRandomValues(new Uint8Array(KEY));
  const sealed = vault.sealKey(secret, newKey), head = await headOf({ id, salt, key: sealed });
  const handle = file === from && await openOrMake(folder, n);
  const movedToAnotherTabWhoseLockThisMayBe = file !== from;
  if (movedToAnotherTabWhoseLockThisMayBe) {
    if (handle) handle.close();
    throw new Error("The machine moved");
  }
  const copy = copyWhileTheMachineCannotWrite(from, { handle, vault, newKey, n, head, opensIt: () => same(vault.openKey(secret, sealed) ?? [], newKey) });
  if (!copy.done) return { unsure: copy.unsure };
  headOfTheDiskHere = { id: Uint8Array.from(id), salt, key: sealed };
  learnAndTellTheOthers({ key: newKey, salt, locked: true });
  await eraseTheOldOneNowOrAtTheNextStart(from, folder);
  return { done: true };
}
async function eraseTheOldOneNowOrAtTheNextStart(old, folder) {
  try {
    old.close();
    await folder.removeEntry(LOCK_NAME_WITHOUT_ITS_NUMBER + old.numberOfTheLock);
  } catch (e) {
    console.error(e);
  }
}
function copyWhileTheMachineCannotWrite(from, { handle, vault, newKey, n, head, opensIt }) {
  try {
    const to = unsealedForWhoUsesIt(handle, vault, newKey, n);
    handle.truncate(0);
    handle.truncate(SIZE_OF_THE_FILE);
    const [part, back, empty] = [0, 0, 0].map(() => new Uint8Array(RECORDS_AT_ONCE * BLOCK));
    const equalByFourBytesAtOnce = (a, b, n) => {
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
    each((at, n) => equalByFourBytesAtOnce(part, empty, n) || to.write(part.subarray(0, n), { at }));
    to.flush();
    each((at, n) => {
      to.read(back.subarray(0, n), { at });
      if (!equalByFourBytesAtOnce(part, back, n)) throw new Error("The copy isn't the same");
    });
    if (!opensIt()) throw new Error("The lock doesn't open");
    const makeItCount = () => writeHeadsSoThatOneIsAlwaysWhole(handle, head);
    makeItCount();
    for (const at of [0, HEAD]) {
      handle.read(back.subarray(0, HEAD), { at });
      if (!same(back.subarray(0, HEAD), head)) throw new Error("The lock can't be written");
    }
    file = to;
    return { done: true };
  } catch (e) {
    console.error(e);
    const headIsGoneSoTheNextStartTakesTheOldOne = oneIfItWorked(() => {
      handle.truncate(0);
      handle.flush();
      return true;
    });
    oneIfItWorked(() => handle.close());
    return { unsure: !headIsGoneSoTheNextStartTakesTheOldOne };
  }
}
let oneLockAfterTheOther = Promise.resolve();
const MOVES_ON_MS = 2400;
const lockFromAnyTab = (lock) => oneLockAfterTheOther = oneLockAfterTheOther.then(async () => {
  const said = !keyOfTheDisk?.locked && await lockUp(lock).catch((e) => console.error(e)) || (keyOfTheDisk?.locked ? { already: true } : {});
  for (const to of [self, others]) to.postMessage({ lockUp: { n: lock.n, ...said } });
  if (said.done) send({ locked: null });
  if (keyOfTheDisk?.locked) setTimeout(() => timer && send({ lock_question: { open: false } }), MOVES_ON_MS);
  const startAgainToFindOutWhichOneCounts = () => off({ crashed: true });
  if (said.unsure) startAgainToFindOutWhichOneCounts();
});

async function startTheMachineHere(opening) {
  const found = await opening;
  file = found?.file;
  if (!timer) return close();
  postMessage({ disk: !!file, greets: !!found?.isNew });
  const isLocked = keyOfTheDisk?.locked;
  runOrStartAgainFromTheDisk(() => wasm.take(Date.now(), crypto.getRandomValues(new Uint32Array(1))[0], file ? BYTES : 0, found?.isNew ? 1 : 0, isLocked ? 1 : 0));
  if (isLocked) send({ lock_question: { open: false } });
  else if (file && found.isNew && (await program).canLock) send({ lock_question: { open: true } });
}

const holdUntilItLetsGo = () => new Promise((done) => {
  held = true;
  letGoOfTheLock = () => {
    held = false;
    done();
  };
});

function waitForTheMachine({ andLetAnotherTabGoFirst }) {
  stopWaitingForTheLock();
  const mine = new AbortController();
  stopWaitingForTheLock = () => mine.abort();
  const nothingAsItOnlyFailsIfItWasAborted = () => {};
  setTimeout(() => {
    if (mine.signal.aborted) return;
    holdTheLockWhile("frde_os", { signal: mine.signal }, () => {
      startTheMachineHere(diskOnceItIsOpen());
      return holdUntilItLetsGo();
    }).catch(nothingAsItOnlyFailsIfItWasAborted);
  }, andLetAnotherTabGoFirst ? 500 : 0);
}

function followAnotherComputerAgainAndAgain(address) {
  let socket;
  const sayThatTheWayIsNewOrBroke = () => send({ rejoin: null });
  function connect() {
    const mine = socket = new WebSocket(address);
    let partsOfALongNote = [];
    mine.onopen = () => mine === socket && sayThatTheWayIsNewOrBroke();
    mine.onmessage = ({ data }) => {
      if (mine !== socket) return;
      const itHasAnotherVersionNow = data === "old";
      if (itHasAnotherVersionNow) return postMessage({ old: true });
      partsOfALongNote.push(data);
      const isTheLastPart = data.endsWith("\n");
      if (!isTheLastPart) return send({ coming: null });
      const note = partsOfALongNote.join("");
      partsOfALongNote = [];
      send("note", new TextEncoder().encode(note));
    };
    mine.onclose = () => {
      if (mine !== socket) return;
      sayThatTheWayIsNewOrBroke();
      setTimeout(() => mine === socket && connect(), 1000);
    };
  }
  wayToAnotherComputer = {
    say: (note) => socket.readyState === 1 && void socket.send(note),
    again() {
      const maybeDeadWithoutSayingSo = socket;
      connect();
      maybeDeadWithoutSayingSo.close();
    },
  };
  connect();
}

others.onmessage = ({ data }) => {
  const known = keyOfTheDisk;
  if (data.known) return learnUnlessItIsForAnOlderDisk(data.known);
  if (data.wants) {
    const hasTheMachineButNotItsKey = held && headThatWaitsForItsPasskey;
    return known ? others.postMessage({ known }) : hasTheMachineButNotItsKey && others.postMessage({ locked: headThatWaitsForItsPasskey });
  }
  if (data.locked) {
    if (known && data.locked.salt && same(known.salt, data.locked.salt)) others.postMessage({ known });
    else if (!headOfTheDiskHere) askForItsPasskey(data.locked);
    return;
  }
  if (data.lock) return held && lockFromAnyTab(data.lock);
  if (data.lockUp) return postMessage({ lockUp: data.lockUp });
  if (data.note) send("note", new TextEncoder().encode(data.note));
  else if (data.yours) {
    const looksForItOnceItHasStarted = !timer;
    if (!looksForItOnceItHasStarted && !held) waitForTheMachine({ andLetAnotherTabGoFirst: data.yours !== name });
  }
  else if (data.power !== undefined) off({ power: data.power });
};

onmessage = async ({ data }) => {
  if (data.job) {
    let over;
    try {
      runs = data.runs;
      memory = data.memory;
      over = doTheJob(data.job);
    } catch (e) {
      over = why(e);
      console.warn("An app was stopped", e);
    }
    return postMessage({ over });
  }
  if (data.look) return importScripts(data.look), look(data);
  if (data.program) return arrived(data.program);
  if (data.runsApps) return void (runs.code ??= data.runsApps);
  if (data.theRest) return (theRest ??= data.theRest), completeTheMachine();
  if (data.handOver) {
    if (!timer) return postMessage({ handedOver: null });
    if (keyOfTheDisk) data.keyTo?.postMessage(keyOfTheDisk);
    return runOrStartAgainFromTheDisk(() => wasm.hand_over());
  }
  if (data.rests) return timer && postMessage({ rests: wasm.has_the_machine_and_a_restart_disturbs_nobody(Date.now()) === 1, holdsText: wasm.holds_something_half_typed() === 1, isLocked: !!keyOfTheDisk?.locked });
  if (data.sharp) return (pixelsNow = 0), sharpen(pixelsWanted = data.sharp);
  if (data.secret) return tryToOpenItFromAnyTab(data.secret);
  if (data.lock) return held ? lockFromAnyTab(data.lock) : others.postMessage({ lock: data.lock });
  if (!data.canvas) return send(data);
  const beginGraphics = data.plain ? undefined : beginnerOfGraphicsFasterThanOurs(data.canvas);
  if (!beginGraphics) context = data.canvas.getContext("2d", { alpha: false });
  name = data.name;
  const elsewhere = data.link;
  const untilThisTabIsGoneWhichTheMachineHears = () => new Promise(() => {});
  const waitAsAnEarlierWorkerOfThisPageMayStillHaveIt = {};
  if (!elsewhere) holdTheLockWhile(`frde_os tab ${name}`, waitAsAnEarlierWorkerOfThisPageMayStillHaveIt, untilThisTabIsGoneWhichTheMachineHears);
  if (data.keyFrom) data.keyFrom.onmessage = ({ data }) => learnUnlessItIsForAnOlderDisk(data);
  const untilTheEarlierWorkerHasLetGo = () => ({ signal: AbortSignal.timeout(3000) });
  let openingWhileTheProgramIsOnItsWay;
  const hasTheMachine = elsewhere ? Promise.resolve(false) : new Promise((r) => holdTheLockWhile("frde_os", data.keyFrom ? untilTheEarlierWorkerHasLetGo() : { ifAvailable: true }, (free) => {
    r(!!free);
    if (!free) return;
    openingWhileTheProgramIsOnItsWay = diskOnceItIsOpen();
    return holdUntilItLetsGo();
  })?.catch?.(() => r(false)));
  let size, online, seen;
  try {
    const { code, ...now } = await program;
    ({ size, online, seen } = now);
    ({ first: wasm, complete: completeTheMachine } = machineOf(code, page));
    const thePageStartsAnotherWorkerWithoutIt = beginGraphics && !beginGraphics();
    if (thePageStartsAnotherWorkerWithoutIt) return;
    const waitSoThatTheFirstPictureIsOfTheMachine = () => openingWhileTheProgramIsOnItsWay;
    if (await hasTheMachine) await waitSoThatTheFirstPictureIsOfTheMachine();
    else if (!elsewhere) others.postMessage({ wants: "key" });
  } catch (e) {
    console.error(e);
    return off({ crashed: true });
  }
  runOrStartAgainFromTheDisk(() => {
    const me = new TextEncoder().encode(name);
    bytes(wasm.inbox(me.length), me.length).set(me);
    wasm.start(me.length, data.screen ?? -1, elsewhere ? 1 : 0);
    const goOnEvenIfNobodySeesThePage = () => performance.now() - stepped > 90 && step();
    timer = setInterval(goOnEvenIfNobodySeesThePage, 100);
    if (beginGraphics) send({ graphics: null });
    send({ size });
    send({ online });
    send({ seen });
    if (data.goesOnFrom) send({ goes_on_from: data.goesOnFrom });
    const sayBeforeTheMachineGoesOnWithWhatWaitsForIt = () => data.connects && send({ can_connect: null });
    sayBeforeTheMachineGoesOnWithWhatWaitsForIt();
    postMessage({ ready: true });
    if (elsewhere) followAnotherComputerAgainAndAgain(elsewhere);
    else if (held) startTheMachineHere(openingWhileTheProgramIsOnItsWay);
    else waitForTheMachine({ andLetAnotherTabGoFirst: false });
    stepForEachPictureOfTheDisplay();
  });
};
