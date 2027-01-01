function is_mark(node, what) {
  return node?.nodeType === 8 && node.data === what;
}
function end_of_place(node) {
  let deep = 0;
  do {
    if (is_mark(node, "[")) deep++;
    else if (is_mark(node, "]")) deep--;
    if (deep > 0) node = node.nextSibling;
  } while (node && deep > 0);
  return node;
}
const NOTHING = 0;
const WHOLE = 1;
const PART = 2;
const YES_OR_NO = 3;
const CHARACTER = 4;
const TEXT = 5;
const LIST = 6;
const ARRAY = 7;
const PARTS = 8;
const ONE_OF = 9;
const NUMBER_OF_ONE = 10;
const OR_NULL = 11;
const BOX = 12;
const NOBODY = 13;
function to_send(v, [kind, a, b]) {
  if (kind === NOTHING) return 0;
  if (kind === WHOLE) return typeof v === "bigint" ? String(v) : v;
  if (kind === PART) return Number.isFinite(v) && !Object.is(v, -0) ? v : Object.is(v, -0) ? "-0" : String(v);
  if (kind === TEXT) return said(list_at(v.p, v.len));
  if (kind === LIST && a()[0] === NOTHING) return new Array(v.len).fill(0);
  if (kind === LIST) return Array.from({ length: v.len }, (_, i) => to_send(v.p.o[v.p.k + i], a()));
  if (kind === ARRAY) return v.map((v) => to_send(v, a()));
  if (kind === PARTS) return Object.keys(a).map((n) => to_send(v[n], a[n]()));
  if (kind === ONE_OF) return [v.is, ...Object.keys(a[v.is]).map((n) => to_send(v[n], a[v.is][n]()))];
  if (kind === OR_NULL) return v === null ? null : b ? [to_send(v, a())] : to_send(v, a());
  if (kind === BOX) return to_send(v.o === null ? undefined : at(v), a());
  return v;
}
// WHY: what comes from outside can be anything, so nothing is taken that the type doesn't allow.
function received(x, [kind, a, b]) {
  const needs = (is) => {
    if (!is) throw new Failure("This isn't what was asked for");
  };
  const list = () => needs(Array.isArray(x)) ?? x;
  const parts = (names, given) => {
    const all = Object.keys(names);
    needs(given.length === all.length);
    return Object.fromEntries(all.map((n, i) => [n, received(given[i], names[n]())]));
  };
  needs(kind !== NOBODY);
  if (kind === NOTHING) return needs(x === 0);
  if (kind === WHOLE) {
    needs(Number.isSafeInteger(x) || (typeof x === "string" && x.length < 41 && !Number.isSafeInteger(Number(x)) && String(BigInt(x)) === x));
    const v = near(BigInt(x));
    needs(v >= BigInt(a) && v <= BigInt(b));
    return v;
  }
  if (kind === PART) {
    needs(typeof x === "number" || ["NaN", "Infinity", "-Infinity", "-0"].includes(x));
    return a ? Math.fround(x) : Number(x);
  }
  if (kind === YES_OR_NO) return needs(typeof x === "boolean") ?? x;
  if (kind === CHARACTER) return needs(Number.isInteger(x) && x >= 0 && x < 0x110000 && (x < 0xd800 || x > 0xdfff)) ?? x;
  if (kind === TEXT) return needs(typeof x === "string") ?? string_of(x);
  if (kind === LIST) return { p: new P(list().map((x) => received(x, a())), 0), cap: 4503599627370496, len: x.length };
  if (kind === ARRAY) return needs(list().length === b) ?? x.map((x) => received(x, a()));
  if (kind === PARTS) return parts(a, list());
  if (kind === ONE_OF) {
    const [is, ...given] = list();
    needs(Number.isInteger(is) && Object.hasOwn(a, is));
    return { is: is, ...parts(a[is], given) };
  }
  if (kind === NUMBER_OF_ONE) return needs(a.includes(x)) ?? x;
  if (kind === OR_NULL) return x === null ? null : received(b ? (needs(list().length === 1) ?? x[0]) : x, a());
  const inside = received(x, a());
  return a()[0] === NOTHING ? nil : new P([inside], 0);
}
