class P {
  constructor(o, k, w) {
    this.o = o;
    this.k = k;
    this.w = w;
  }
}
const nil = new P(null, 1);
const nowhere = new P(null, 0);
const ENOUGH_FOR_ALL = 4503599627370496;
class Stop extends Error {
  constructor(code) {
    super(`stopped with ${code}`);
    this.code = code;
  }
}
const files = globalThis.process?.versions?.node ? process.getBuiltinModule("node:fs") : null;
function start(main) {
  try {
    main();
  } catch (e) {
    if (!(e instanceof Stop) || !files) throw e;
    process.exitCode = e.code;
  }
}
let all_held = [];
let held_so_far = 0;
let holder = 0;
let holders = 0;
function holds(at, n) {
  all_held.push({ o: at.o, k: at.k, n: n, nth_: ++held_so_far, by_: holder });
  return held_so_far;
}
function holds_no_more(nth) {
  let i = all_held.length - 1;
  while (i >= 0 && all_held[i].nth_ !== nth) i--;
  if (i < 0) return;
  const h = all_held[i];
  h.o[h.k] -= h.n;
  if (i === all_held.length - 1) all_held.pop();
  else all_held.splice(i, 1);
}
// WHY: nothing is dropped of what ends in the middle, so whoever stops it lets go of the locks and borrows that it took.
function let_go(who) {
  if (all_held.length === 0) return;
  all_held = all_held.filter((h) => {
    if (h.by_ !== who) return true;
    h.o[h.k] -= h.n;
    return false;
  });
}
function or_lets_go(f, v) {
  const before = holder, me = ++holders;
  holder = me;
  try {
    return f(v);
  } catch (e) {
    let_go(me);
    throw e;
  } finally {
    holder = before;
  }
}
// WHY: something `async` goes on when who began it is long done, so what it takes is its own, and while it waits, others run.
function begins() {
  const mine = { me_: ++holders, began_it_: holder, before_: holder };
  holder = mine.me_;
  return mine;
}
function leaves(mine, x) {
  holder = mine.before_;
  mine.before_ = 0;
  return x;
}
function went_on(mine, x) {
  mine.before_ = holder;
  holder = mine.me_;
  return x;
}
function ends(mine) {
  for (const h of all_held) if (h.by_ === mine.me_) h.by_ = mine.began_it_;
  holder = mine.before_;
}
function stop(code) {
  throw new Stop(code);
}
function fail(code, at) {
  const why = ["", "add with overflow", "subtract with overflow", "multiply with overflow", "divide by zero", "calculate the remainder with a divisor of zero", "divide with overflow", "shift with overflow", "negate with overflow"][code];
  failed(`attempt to ${why}`, at);
}
function failed(why, at) {
  const line = `panicked at ${at ?? "std"}:\n${why}\n`;
  if (files) files.writeSync(2, line);
  else console.error(line);
  stop(101);
}
function index(i, n, at) {
  if (i >= n) failed(`index out of bounds: the len is ${n} but the index is ${i}`, at);
}
function at(p) {
  return p.o[p.k];
}
function put(p, v) {
  p.o[p.k] = v;
}
// WHY: a cell is an object of its own, and here it has to be the same thing as what it's around.
function as_cell(p) {
  return new P([{
    get "v"() {
      return at(p);
    },
    set "v"(v) {
      put(p, v);
    },
  }], 0);
}
function first(p) {
  return p.o === null ? p : new P((p.o[p.k] ??= []), 0);
}
function made(p) {
  return (p.o[p.k] ??= {});
}
// WHY: a change shares all that it leaves alone with what was there before, so it only writes to what it made or copied itself.
let owned = null;
function owning(change, ...given) {
  const before = owned;
  owned = new Set();
  try {
    return change(...given);
  } finally {
    owned = before;
  }
}
function is_its_own(v) {
  return !owned || !v || owned.has(v);
}
function now_owned(v) {
  owned.add(v);
  return v;
}
function own_object(v) {
  return is_its_own(v) ? v : now_owned(Array.isArray(v) ? v.slice() : { ...v });
}
function own_list(v) {
  if (is_its_own(v)) return v;
  // WHY: what takes no room is nowhere.
  return now_owned(v.p.o === null && v.len ? { ...v } : { p: new P(taken_from(all_in(v)), 0), cap: ENOUGH_FOR_ALL, len: v.len });
}
function own_box(p) {
  return is_its_own(p) || p.o === null ? p : now_owned(p.w === undefined ? new P([at(p)], 0) : new P(taken_from(p), 0, p.w));
}
function new_block() {
  return new P([], 0);
}
function new_zeros(_, l) {
  return new P(new Array(l.size).fill(0), 0);
}
function forget_block() {}
function same_block(_, p) {
  return p;
}
function offset(p, n) {
  return typeof p.k === "number" ? new P(p.o, p.k + Number(typeof n === "bigint" ? BigInt.asIntN(64, n) : n)) : n === 0 ? p : new P({}, 0);
}
function offset_from(a, b) {
  return a.k - b.k;
}
function up(n, align) {
  return Math.ceil(n / align) * align;
}
function is_null(p) {
  return p.o === null && p.k === 0;
}
function is_same(a, b) {
  return a.o === b.o && a.k === b.k;
}
function list_at(p, n) {
  if (typeof p.k === "number") return new P(p.o, p.k, n);
  const { o: o, k: k } = p;
  return new P({ get 0() { return o[k]; }, set 0(v) { o[k] = v; } }, 0, n);
}
function all_in(v) {
  return list_at(v.p, v.len);
}
function push_to(v, x) {
  if (v.len === v.cap) {
    if (v.cap === 0) v.p = new P([], 0);
    v.cap = ENOUGH_FOR_ALL;
  }
  v.p.o[v.p.k + v.len++] = x;
}
function order(a, b) {
  return a < b ? 0 : a > b ? 2 : 1;
}
function is_same_text(a, b) {
  return a.w === b.w && compare(a, b, a.w) === 0;
}
function view(o, k, n) {
  const all = new Proxy(new Array(n).fill(0), {
    get: (all, i) => {
      if (typeof i === "string" && i >= 0) return o[k + +i];
      const now = Array.from(all, (_, i) => o[k + i]);
      return typeof now[i] === "function" ? now[i].bind(now) : now[i];
    },
    set: (_, i, v) => {
      o[k + +i] = v;
      return true;
    },
  });
  // WHY: it's only another way to look at a list that whoever changes it has copied already.
  owned?.add(all);
  return all;
}
function in_lists(p, n) {
  if (p.o === null || p.o.length === 0) return p;
  const { o: o, k: k } = p;
  return new P(new Proxy({}, {
    get: (_, i) => view(o, k + i * n, n),
    set: (_, i, v) => {
      v.forEach((v, j) => (o[k + i * n + j] = v));
      return true;
    },
  }), 0);
}
const addresses = new WeakMap();
const names_of_parts = new Map();
let next_address = 0;
function address(p, size) {
  if (p.o === null) return p.k;
  if (!addresses.has(p.o)) addresses.set(p.o, (next_address += 4294967296));
  if (typeof p.k === "string" && !names_of_parts.has(p.k)) names_of_parts.set(p.k, names_of_parts.size);
  return addresses.get(p.o) + (typeof p.k === "string" ? names_of_parts.get(p.k) * 16 : p.k * size);
}
function copy(from, to, n, again) {
  const [a, i, b, j] = [from.o, from.k, to.o, to.k];
  if (n === 0) return;
  if (n === 1) b[j] = again ? again(a[i]) : a[i];
  else if (a === b && i < j) for (let k = n - 1; k >= 0; k--) b[j + k] = again ? again(a[i + k]) : a[i + k];
  else for (let k = 0; k < n; k++) b[j + k] = again ? again(a[i + k]) : a[i + k];
}
function can_not_be_copied() {
  throw new Error("This can't be copied as a whole, because something in it is only there once");
}
// WHY: what isn't an array only looks into another one, and whoever takes something out of that needs it for itself.
function taken_from(p) {
  if (Array.isArray(p.o)) return p.o.slice(p.k, p.k + p.w);
  return Array.from({ length: p.w }, (_, i) => p.o[p.k + i]).map((v) => (Array.isArray(v) ? v.slice() : v));
}
function copied(p) {
  return { p: new P(taken_from(p), 0), cap: ENOUGH_FOR_ALL, len: p.w };
}
function fill(p, v, n) {
  if (n === 1) p.o[p.k] = v;
  else for (let i = 0; i < n; i++) p.o[p.k + i] = v;
}
function fill_with(p, v, n) {
  if (n === 1) p.o[p.k] = v();
  else for (let i = 0; i < n; i++) p.o[p.k + i] = v();
}
function filled(b, size, signed) {
  if (b === 0) return 0;
  const all = BigInt("0x" + b.toString(16).padStart(2, "0").repeat(size));
  return near(signed ? BigInt.asIntN(size * 8, all) : all);
}
function compare(a, b, n) {
  if (a.o === b.o && a.k === b.k) return 0;
  for (let i = 0; i < n; i++) {
    const d = a.o[a.k + i] - b.o[b.k + i];
    if (d !== 0) return d;
  }
  return 0;
}
function sort(s, is_less, less) {
  const all = taken_from(s).map((v) => new P([v], 0));
  all.sort((a, b) => (is_less(less, a, b) ? -1 : is_less(less, b, a) ? 1 : 0));
  all.forEach((v, i) => (s.o[s.k + i] = v.o[0]));
}
function each(p, n, f) {
  for (let i = 0; i < n; i++) f(new P(p.o, p.k + i));
}
function once(f) {
  let v, is_made = false;
  return () => {
    if (!is_made) {
      v = f();
      is_made = true;
    }
    return v;
  };
}
function later(f) {
  let p;
  return () => {
    if (!p) {
      p = new P([undefined], 0);
      p.o[0] = f();
    }
    return p;
  };
}
function char_text(c) {
  return String.fromCodePoint(c);
}
const to_bytes = new TextEncoder(), from_bytes_of_text = new TextDecoder();
function text(s) {
  const n = s.length, b = new Array(n);
  for (let i = 0; i < n; i++) {
    const c = s.charCodeAt(i);
    if (c > 127) {
      const all = Array.from(to_bytes.encode(s));
      return new P(all, 0, all.length);
    }
    b[i] = c;
  }
  return new P(b, 0, n);
}
function said(p) {
  const { o: o, k: k, w: w } = p;
  let s = "";
  for (let i = 0; i < w; i++) {
    const c = o[k + i];
    if (c > 127) return from_bytes_of_text.decode(new Uint8Array(o.slice(k, k + w)));
    s += String.fromCharCode(c);
  }
  return s;
}

const least_exact = -9007199254740991n;
const most_exact = 9007199254740991n;
function near(r) {
  return r <= most_exact && r >= least_exact ? Number(r) : r;
}
function low(a) {
  return typeof a === "number" ? a >>> 0 : Number(BigInt.asUintN(32, a));
}
function whole_to_f32(a) {
  if (typeof a === "number") return Math.fround(a);
  const from_zero = a < 0n ? -a : a;
  const cut = BigInt(from_zero.toString(2).length - 53);
  const some_left = from_zero & ((1n << cut) - 1n) ? 1n : 0n;
  const r = Math.fround(Number(((from_zero >> cut) | some_left) << cut));
  return a < 0n ? -r : r;
}
const eight_bytes = new DataView(new ArrayBuffer(8));
function f64_to_bits(a) {
  eight_bytes.setFloat64(0, a);
  return near(eight_bytes.getBigUint64(0));
}
function f64_from_bits(a) {
  eight_bytes.setBigUint64(0, BigInt(a));
  return eight_bytes.getFloat64(0);
}
function f32_to_bits(a) {
  eight_bytes.setFloat32(0, a);
  return eight_bytes.getUint32(0);
}
function f32_from_bits(a) {
  eight_bytes.setUint32(0, Number(a));
  return eight_bytes.getFloat32(0);
}
function bytes_of(a, n) {
  const out = new Array(n);
  if (typeof a === "number" && a >= 0) {
    for (let i = 0; i < n; i++) {
      out[i] = a % 256;
      a = (a - out[i]) / 256;
    }
    return out;
  }
  a = BigInt.asUintN(n * 8, BigInt(a));
  for (let i = 0; i < n; i++) {
    out[i] = Number(a & 255n);
    a >>= 8n;
  }
  return out;
}
function from_bytes(b) {
  let n = b.length;
  while (n > 0 && b[n - 1] === 0) n--;
  if (n <= 6) {
    let r = 0;
    while (n > 0) r = r * 256 + b[--n];
    return r;
  }
  let r = 0n;
  while (n > 0) r = (r << 8n) | BigInt(b[--n]);
  return near(r);
}
function count_ones(a, bits) {
  let r = 0;
  for (let b = BigInt.asUintN(bits, BigInt(a)); b > 0n; b &= b - 1n) r++;
  return r;
}
function leading_zeros(a, bits) {
  if (bits <= 32) return Math.clz32(bits === 32 ? a : a & ((1 << bits) - 1)) - 32 + bits;
  if (a === 0) return bits;
  if (typeof a === "number" && a > 0) return bits - (a > 4294967295 ? 64 - Math.clz32(a / 4294967296) : 32 - Math.clz32(a));
  return bits - BigInt.asUintN(bits, BigInt(a)).toString(2).length;
}
function trailing_zeros(a, bits) {
  if (a === 0) return bits;
  let r = 0;
  if (typeof a === "number") {
    while (a % 4294967296 === 0) {
      a /= 4294967296;
      r += 32;
    }
    return r + 31 - Math.clz32(a & -a);
  }
  while ((a & 1n) === 0n) {
    a >>= 1n;
    r++;
  }
  return r;
}
function swap_bytes(a, bits) {
  return from_bytes(bytes_of(a, bits / 8).reverse());
}
function rotate_left(a, n, bits) {
  n = Number(n) & (bits - 1);
  if (bits === 32) return n === 0 ? a : (a << n) | (a >>> (32 - n));
  const all = BigInt.asUintN(bits, BigInt(a));
  return near(BigInt.asUintN(bits, (all << BigInt(n)) | (all >> BigInt(bits - n))));
}
function round_to_even(a) {
  const r = Math.round(a);
  return r === 0 ? (a < 0 || Object.is(a, -0) ? -0 : 0) : r - a === 0.5 && r % 2 !== 0 ? r - 1 : r;
}

function find_byte(s, from, x) {
  const i = s.o ? s.o.indexOf(x, s.k + from) : -1;
  return i < 0 || i >= s.k + s.w ? null : i - s.k;
}
function turn_case_of_ascii(b, first_letter) {
  for (let i = b.k; i < b.k + b.w; i++) if (b.o[i] >= first_letter && b.o[i] < first_letter + 26) b.o[i] ^= 32;
}
function ascii_at_start(b) {
  let i = 0;
  while (i < b.w && b.o[b.k + i] < 128) i++;
  return i;
}
function count_of_chars(b) {
  let n = 0;
  for (let i = 0; i < b.w; i++) if ((b.o[b.k + i] & 192) !== 128) n++;
  return n;
}

function write_out(to, b) {
  if (files) return files.writeSync(to, new Uint8Array(b.o.slice(b.k, b.k + b.w)));
  console[to === 2 ? "error" : "log"](said(b).trimEnd());
  return b.w;
}
function read_in(from, b) {
  if (!files) return 0;
  const some = new Uint8Array(b.w);
  let n = 0;
  try {
    n = files.readSync(from, some);
  } catch (e) {
    if (e.code !== "EOF") return -5;
  }
  for (let i = 0; i < n; i++) b.o[b.k + i] = some[i];
  return n;
}
function milliseconds() {
  return performance.now();
}
function milliseconds_since_1970() {
  return Date.now();
}
function random_word() {
  return near(crypto.getRandomValues(new BigUint64Array(1))[0]);
}
