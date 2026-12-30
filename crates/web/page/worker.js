// One tab's hardware, in a worker: its disk, clock, screen, way out and the other tabs.
// Only one tab can have the disk. The machine runs there, and the others follow it.
// It has to be a worker, because only there can a file be written and flushed
// before the next line runs, and the machine counts on that.
// A map of what was written comes before the disk itself, except in the old file.
const FILE = "frde_os.disk", OLD = "frde_os.img", BYTES = 64 << 20, MAP = 8192;

let arrived;
const program = new Promise((r) => (arrived = r));
let wasm, context, paint, file, timer, image, name, stepped = 0, shown = false;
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
  paint(orders, count, quads, many, at, length, w, h) {
    const { buffer } = wasm.memory;
    paint(new Int32Array(buffer, orders, count), new Int32Array(buffer, quads, many), bytes(at, length), w, h);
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
  trouble: (at, n) => postMessage({ trouble: text(at, n) }),
  reconnect: () => link?.again(),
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

/** What all programs of the graphics processor begin with. A colour's parts go up to 255 and what it's mixed with to 256, as in `crates/ui`. */
const HEAD = `#version 300 es
precision highp float;
precision highp int;
precision highp sampler2D;
`;

/** Puts each quad of the list in its place. The first row of a picture is the one at the top. */
const PLACE = `${HEAD}
layout(location=0) in ivec4 seen;
layout(location=1) in ivec4 its_shape;
layout(location=2) in ivec4 its_look;
layout(location=3) in ivec4 its_more;
uniform vec2 size;
flat out ivec4 shape, look, more;
void main() {
  vec2 at = vec2(seen.xy + ivec2(gl_VertexID & 1, gl_VertexID >> 1) * seen.zw);
  gl_Position = vec4(at / size * 2.0 - 1.0, 0, 1);
  shape = its_shape; look = its_look; more = its_more;
}`;

/** Colours one in. What each number means is in `kind` of `crates/ui/src/gpu.frde`, and the sums are those of `canvas.frde` and `glass.frde` next to it. */
const COLOUR = `${HEAD}
flat in ivec4 shape, look, more;
uniform sampler2D other, kept, once;
out vec4 result;

ivec3 parts(int c) { return ivec3(c >> 16, c >> 8, c) & 255; }
ivec3 blend(ivec3 under, ivec3 over, int a) { return (under * (256 - a) + over * a) >> 8; }
ivec4 dot_at(ivec2 at) { return ivec4(texelFetch(other, at, 0) * 255.0 + 0.5); }

int corner(int radius, ivec2 at) {
  vec2 d = vec2(2 * (radius - at) - 1);
  return clamp(radius * 256 + 128 - int(128.0 * sqrt(dot(d, d))), 0, 256);
}
/** How far a place is from the nearest sides. */
ivec2 inward(ivec2 p) { return min(p - shape.xy, shape.xy + shape.zw - 1 - p); }
int covered(int radius, ivec2 p) {
  ivec2 d = inward(p);
  return max(d.x, d.y) >= radius || min(d.x, d.y) >= radius ? 256 : corner(radius, d);
}
int soft(int x, int of, int strength) {
  int left = clamp(of - x, 0, of) * 256 / max(of, 1);
  return ((left * left >> 8) * strength) >> 8;
}

ivec3 limited(ivec3 p) {
  int grey = (p.r * 3 + p.g * 6 + p.b) / 10;
  p = blend(clamp(grey + (p - grey) * 3 / 2, 0, 255), parts(look.y), look.z);
  bool light = more.w > 255;
  int limit = more.w & 255;
  if (light) p = 255 - p;
  int most = max(p.r, max(p.g, p.b));
  if (most > limit) p = p * (limit * 256 / most) >> 8;
  return light ? 255 - p : p;
}
/** The blurred picture, smooth between its pixels. */
ivec3 blurred(ivec2 p, bool glass) {
  int cell = more.z;
  ivec2 last = textureSize(other, 0) - 1;
  int v = clamp((2 * (p.y - more.y) + 1) * 128 / cell - 128, 0, last.y * 256);
  int x = p.x - more.x - cell / 2;
  int from = x < 0 ? -((cell - 1 - x) / cell) : x / cell;
  int across = (2 * (x - from * cell) + 1) * 128 / cell;
  ivec2 a = ivec2(clamp(from, 0, last.x), v >> 8), b = ivec2(clamp(from + 1, 0, last.x), min(a.y + 1, last.y));
  ivec3 c[4] = ivec3[4](dot_at(a).rgb, dot_at(ivec2(a.x, b.y)).rgb, dot_at(ivec2(b.x, a.y)).rgb, dot_at(b).rgb);
  if (glass) for (int i = 0; i < 4; i++) c[i] = limited(c[i]);
  return blend(blend(c[0], c[1], v & 255), blend(c[2], c[3], v & 255), across);
}

int wave(int angle) {
  int half_way = angle & 0x7fff, v = half_way * (0x8000 - half_way) >> 20;
  return (angle & 0x8000) == 0 ? v : -v;
}
vec3 between(vec3 a, vec3 b, float part) { return a + (b - a) * clamp(part, 0.0, 1.0); }
/** Hills under a sky, with the light of the sun about to come up: wallpaper in glass.frde. */
ivec3 wall(ivec2 p) {
  const ivec4 HILLS[5] = ivec4[5](ivec4(136, 9, 41000, 9000), ivec4(152, 12, 33000, 40000), ivec4(172, 12, 37000, 21000), ivec4(196, 13, 27000, 52000), ivec4(224, 12, 23000, 30000));
  int w = shape.z, h = shape.w;
  vec3 dawn = vec3(parts(shape.y));
  float part = float(p.y), middle = float(h * 9 / 32), reach = float(h * 3 / 4);
  vec3 c = part < middle ? between(vec3(parts(look.y)), vec3(parts(look.z)), part / middle) : between(vec3(parts(look.z)), vec3(parts(look.w)), (part - middle) / middle);
  vec2 sun = vec2(p - ivec2(w / 2 - h / 4, h * 9 / 16)) / vec2(reach, reach * 0.625);
  float lit = max(1.0 - dot(sun, sun), 0.0);
  lit = lit * lit * float(shape.x) / 256.0;
  c = between(c, dawn, lit);
  for (int i = 0; i < 5; i++) {
    ivec4 hill = HILLS[i];
    int along = (p.x - w / 2) * hill.z / h, faster = (p.x - w / 2) * (hill.z * 5 / 2) / h;
    int inside = p.y * 256 + 128 - h * hill.x - hill.y * h / 256 * (wave(along + hill.w) + wave(faster + hill.w) / 3);
    if (inside <= 0) continue;
    float from = float(i) / 4.0, down = float(inside >> 8) / float(max(h / 6, 1));
    vec3 shade = between(between(vec3(parts(more.x)), vec3(parts(more.z)), from), between(vec3(parts(more.y)), vec3(parts(more.w)), from), down);
    if (i < 2) shade = between(shade, dawn, lit / float(2 << i));
    c = between(c, shade, float(inside) / float(max(256 * h / 800 * max(5 - 2 * i, 1), 256)));
  }
  // The steps between colours would show without this.
  int grain = ((p.x * 4398 + p.y * 382) & 0xffff) * 53 >> 8 & 255;
  return min(ivec3(c * 256.0) + grain >> 8, 255);
}

void main() {
  ivec2 p = ivec2(gl_FragCoord.xy);
  ivec3 colour = parts(look.y);
  int a = look.z;
  switch (look.x) {
    case 0: { // ROUNDED
      int part = (p.y - shape.y) * 256 / max(shape.w, 1);
      colour = blend(colour, parts(more.x), part);
      a = (a * (256 - part) + more.y * part) >> 8;
      a = covered(look.w, p) * a >> 8;
      break;
    }
    case 1: { // LINED
      int radius = look.w, thick = more.x;
      ivec2 d = inward(p);
      int on;
      if (d.y >= radius || d.x >= radius) on = min(d.x, d.y) < thick ? 256 : 0;
      else {
        int inner = min(d.x, d.y) >= thick ? corner(radius - thick, d - thick) : 0;
        int outer = corner(radius, d);
        on = outer - min(inner, outer);
      }
      int lit = a * (256 - min((p.y - shape.y) / more.z, 16) * (256 - more.y) / 16) >> 8;
      a = on * lit >> 8;
      break;
    }
    case 2: { // MASK
      ivec2 at = p - shape.xy + more.yz;
      int on = int((look.w == 0 ? texelFetch(kept, at, 0).r : texelFetch(once, at, 0).r) * 255.0 + 0.5);
      on += on >> 7;
      if (more.x == 1) on += on * (256 - on) >> 10;
      a = on * a >> 8;
      break;
    }
    case 3: { // LINE
      ivec2 at = more.x == 1 ? p.yx : p;
      float middle = float(shape.y * 256 + 128) + trunc(float(shape.w - shape.y) * 256.0 * float(at.x - shape.x) / float(max(shape.z - shape.x, 1)));
      float side = float(look.w / 2), here = float(at.y * 256);
      a = int(clamp(min(middle + side, here + 256.0) - max(middle - side, here), 0.0, 256.0)) * a >> 8;
      break;
    }
    case 4: { // HALO
      int radius = look.w, reach = more.x;
      ivec2 low = shape.xy + ivec2(radius, radius + more.y), high = low + shape.zw - 2 * radius;
      vec2 d = vec2(max(max(low - p, p - high + 1), 0));
      a = soft(max(int(sqrt(dot(d, d))) - radius, 0), reach, a);
      ivec2 inside = inward(p);
      if (min(inside.x, inside.y) >= 0) a = a * (256 - covered(radius, p)) >> 8;
      break;
    }
    case 5: { // GLOW
      vec2 size = vec2(shape.zw), d = (vec2(p - shape.xy) * 2.0 + 1.0 - size) / size;
      a = soft(int(d.x * d.x * 1024.0) + int(d.y * d.y * 1024.0), 1024, a);
      break;
    }
    case 6: { // COPY
      colour = dot_at(p - more.zw).rgb;
      if (look.w == 1) {
        int part = clamp((p.y - more.x) * 256 / (more.y - more.x), 0, 256);
        a = part * part * (768 - 2 * part) >> 16;
      } else if (look.w == 2) a = clamp((p.x - more.x) * 256 / (more.y - more.x), 0, 256);
      else if (look.w == 3) a = 256 - covered(more.x, p);
      break;
    }
    case 7: { // PICTURE
      ivec4 c = dot_at((p - shape.xy) * textureSize(other, 0) / shape.zw);
      colour = c.rgb;
      a = covered(more.x, p) * (look.w == 1 ? 256 : (255 - c.a) * 256 / 255) >> 8;
      break;
    }
    case 8: { // GROWN
      ivec2 from = ivec2(look.w, more.x), by = p - shape.xy;
      // In two parts, or it wouldn't fit in 32 bits.
      ivec2 at = (from >> 16) + by * (more.y >> 16) + ((from & 0xffff) + by * (more.y & 0xffff) >> 16);
      if (min(at.x, at.y) >= 0 && all(lessThan(at, textureSize(other, 0)))) colour = dot_at(at).rgb;
      break;
    }
    case 9: { // GLASS
      int n = more.z / 4, above = p.y - shape.y, below = shape.y + shape.w - 1 - p.y;
      int up = max(9 * n - above, 0), down = max(9 * n - below, 0);
      colour = blurred(ivec2(p.x, p.y - up * up / (5 * n) + down * down / (5 * n)), true);
      colour = blend(colour, ivec3(255), soft(above, 15 * n, 26) + soft(below, 9 * n, 10));
      a = covered(look.w, p);
      break;
    }
    case 10: // FAR
      colour = blend(blurred(p, false), colour, a);
      a = 256;
      break;
    case 11: // WALL
      colour = wall(p);
      a = 256;
      break;
  }
  if (a <= 0) discard;
  result = vec4(vec3(colour) / 255.0, float(a) / 256.0);
}`;

/** Fills all of a picture. */
const ALL = `${HEAD}
void main() { gl_Position = vec4(ivec2(gl_VertexID & 1, gl_VertexID >> 1) * 4 - 1, 0, 1); }`;

/** Makes part of a picture smaller, or averages each pixel with two on both sides. */
const SMOOTH = `${HEAD}
uniform sampler2D other;
uniform ivec4 area;
uniform int cell;
uniform ivec2 way;
out vec4 result;
ivec3 dot_at(ivec2 at) { return ivec3(texelFetch(other, at, 0).rgb * 255.0 + 0.5); }
void main() {
  ivec2 p = ivec2(gl_FragCoord.xy);
  ivec3 sum = ivec3(0);
  if (cell > 0) {
    for (int y = 0; y < cell; y++) for (int x = 0; x < cell; x++) sum += dot_at(area.xy + min(p * cell + ivec2(x, y), area.zw - 1));
    sum /= cell * cell;
  } else {
    ivec2 last = textureSize(other, 0) - 1;
    for (int i = -2; i <= 2; i++) sum += dot_at(clamp(p + way * i, ivec2(0), last));
    sum /= 5;
  }
  result = vec4(vec3(sum) / 255.0, 1);
}`;

/** How wide and high a sheet of masks is, how many pictures it takes until one that nobody used goes, and the longest side of one. */
const SHEET = 2048, SPARE = 60, LONGEST = 8192;

/**
 * Lets the graphics processor carry out the lists of `crates/ui/src/gpu.frde`. Returns what does that.
 * @param {WebGL2RenderingContext} gl
 */
function graphics(gl) {
  if (gl.getParameter(gl.MAX_TEXTURE_SIZE) < LONGEST) throw new Error("The graphics processor has no room for a large screen");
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
  const colour = program(PLACE, COLOUR), smooth = program(ALL, SMOOTH);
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
    return texture(gl.R8, SHEET, SHEET);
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
  function make(w, h) {
    const i = spare.findIndex((s) => s.w === w && s.h === h);
    if (i >= 0) return spare.splice(i, 1)[0];
    const t = texture(gl.RGBA8, w, h), on = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, on);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t, 0);
    return { t, on, w, h, since: 0 };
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

  return (/** @type {Int32Array} */ orders, numbers, bytes, w, h) => {
    count++;
    const old = all.get(0);
    if (old?.w !== w || old.h !== h) {
      if (old) drop(old);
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
          for (let k = 0; k < 4; k++) gl.vertexAttribIPointer(k, 4, gl.INT, 64, first * 64 + k * 16);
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
 * The way to the graphics processor, or nothing if there is none that is faster than we are. When it loses
 * everything, as after a phone slept, the machine draws all of it again.
 */
function accelerate(canvas) {
  const gl = canvas.getContext("webgl2", { alpha: false, antialias: false, depth: false, failIfMajorPerformanceCaveat: true });
  if (!gl) return;
  // This canvas can't show anything else from now on, so without the processor the page needs another one.
  const plain = () => off({ plain: true });
  const begin = () => {
    try {
      paint = graphics(gl);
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
  return begin();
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
  if (data.program) return arrived(data.program);
  if (data.sharp) return (sharp = 0), sharpen(wanted = data.sharp);
  if (!data.canvas) return send(data);
  const fast = data.plain ? undefined : accelerate(data.canvas);
  // The page starts another worker, without it.
  if (fast === false) return;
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
