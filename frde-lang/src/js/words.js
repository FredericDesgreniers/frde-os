const PLAIN = { plus: false, alt: false, zero: false, hex: 0, align: 0, fill: 32, width: null, precision: null };
class Told {
  constructor() {
    this.said = "";
  }
}
const into_told = {
  has: [
    (to, s) => {
      to.o.said += said(s);
      return 0;
    },
    (to, c) => {
      to.o.said += String.fromCodePoint(c);
      return 0;
    },
  ],
};
function tell(out, s) {
  if (out.o instanceof Told) {
    out.o.said += s;
    return 0;
  }
  return out.w.has[0](out, text(s));
}
function write_args(out, a) {
  const { o: t, k: k, w: w } = a.template;
  let i = k;
  const byte = () => t[i++];
  const number = () => byte() + byte() * 256 + byte() * 65536 + byte() * 16777216;
  const arg = (n) => a.args.o[a.args.k + n];
  const count = () => {
    const kind = byte(), n = number();
    return kind === 0 ? null : kind === 1 ? n : at(arg(n).v);
  };
  while (i < k + w) {
    const kind = byte();
    if (kind === 0) {
      const n = byte() + byte() * 256;
      if (out.w.has[0](out, new P(t, i, n))) return 1;
      i += n;
      continue;
    }
    const x = arg(byte());
    let o = PLAIN;
    if (kind !== 1) {
      const flags = byte();
      o = { plus: (flags & 1) !== 0, alt: (flags & 2) !== 0, zero: (flags & 4) !== 0, hex: (flags >> 4) & 3, align: byte(), fill: number(), width: count(), precision: count() };
    }
    if (x.f(x.v, new P([{ out: out, how: o }], 0))) return 1;
  }
  return 0;
}
function can_not_be_shown() {
  failed("a formatting trait implementation returned an error: Error");
}
function told(a) {
  const out = new Told();
  if (write_args(new P(out, 0, into_told), a)) can_not_be_shown();
  return out.said;
}
function shown_by(f, v) {
  const out = new Told();
  if (f(v, new P([{ out: new P(out, 0, into_told), how: PLAIN }], 0))) can_not_be_shown();
  return out.said;
}
function string_of(s) {
  const p = text(s);
  return { p: p, cap: p.w, len: p.w };
}
function format(a) {
  return string_of(told(a));
}
function pad_text(f, s) {
  const { out: out, how: o } = at(f);
  if (o.width === null && o.precision === null) return out.w.has[0](out, s);
  s = [...said(s)].slice(0, o.precision ?? undefined);
  return tell(out, padded(s.join(""), s.length, o, 1));
}
function padded(s, n, o, usual) {
  const room = Math.max((o.width ?? 0) - n, 0);
  const align = o.align || usual;
  const before = align === 1 ? 0 : align === 2 ? room : room >> 1;
  const fill = String.fromCodePoint(o.fill);
  return fill.repeat(before) + s + fill.repeat(room - before);
}
function pad_number(f, up, prefix, s) {
  return pad_digits(f, up, said(prefix), said(s));
}
function pad_digits(f, up, prefix, s) {
  const { out: out, how: o } = at(f);
  const start = (up ? (o.plus ? "+" : "") : "-") + prefix;
  if (o.width === null) return tell(out, start + s);
  if (o.zero) return tell(out, start + s.padStart(o.width - start.length, "0"));
  s = start + s;
  return tell(out, padded(s, s.length, o, 2));
}
function pad_whole(f, v) {
  return pad_digits(f, v >= 0, "", String(v).replace("-", ""));
}
function pad_bits(f, v, base, is_upper, prefix) {
  const s = v.toString(base);
  return pad_digits(f, true, at(f).how.alt ? said(prefix) : "", is_upper ? s.toUpperCase() : s);
}
function decimal(up, n) {
  return string_of((up ? "" : "-") + n);
}
function float_of_text(s) {
  const t = said(s), of = RegExp("^([+-]?)(?:(inf|infinity)|(nan)|(?:[0-9]+(?:[.][0-9]*)?|[.][0-9]+)(?:e[+-]?[0-9]+)?)$", "i").exec(t);
  return !of ? null : of[3] ? NaN : of[2] ? (of[1] === "-" ? -Infinity : Infinity) : Number(t);
}
function float_parts(v, is_32) {
  v = Math.abs(v);
  let s = v.toExponential();
  for (let n = 0; is_32 && n < 9; n++) {
    s = v.toExponential(n);
    if (Math.fround(s) === v) break;
  }
  const [digits, power] = s.split("e");
  return [digits, Number(power)];
}
function float_text(v, is_32, is_debug) {
  if (v !== v) return "NaN";
  if (Math.abs(v) === Infinity) return "inf";
  const [m, power] = float_parts(v, is_32);
  if (is_debug && v !== 0 && (power > 15 || power < -4)) return `${m}e${power}`;
  const digits = m.replace(".", "");
  let s = digits.slice(0, Math.max(power + 1, 0)).padEnd(power + 1, "0") || "0";
  if (digits.length > power + 1) s += "." + "0".repeat(Math.max(-power - 1, 0)) + digits.slice(Math.max(power + 1, 0));
  else if (is_debug) s += ".0";
  return s;
}
function is_minus(v) {
  return v < 0 || Object.is(v, -0);
}
function pad_float(f, v, is_32, is_debug) {
  const n = at(f).how.precision;
  return pad_digits(f, !is_minus(v), "", n === null || !Number.isFinite(v) ? float_text(v, is_32, is_debug) : exact_text(Math.abs(v), n));
}
// WHY: `toFixed` rounds what lies in the middle up, and Rust rounds it to the even one.
function exact_text(v, n) {
  let by = 0n;
  for (; !Number.isInteger(v); v *= 2) by++;
  return fixed_text(BigInt(v) * 10n ** BigInt(n), by, n);
}
function fixed_text(v, by, n) {
  if (by > 0n) {
    const half = 1n << (by - 1n), left = v & ((1n << by) - 1n);
    v >>= by;
    if (left > half || (left === half && v & 1n)) v++;
  }
  const t = String(v).padStart(n + 1, "0");
  return n === 0 ? t : `${t.slice(0, -n)}.${t.slice(-n)}`;
}
function fixed(m, e, n, s) {
  put(s, string_of(fixed_text((BigInt(m) * 10n ** BigInt(n)) << BigInt(Math.max(e, 0)), BigInt(Math.max(-e, 0)), n)));
}
function encode_utf8(c, to) {
  const t = text(String.fromCodePoint(c));
  copy(t, to, t.w);
  return new P(to.o, to.k, t.w);
}
function panic_at(a, file, line) {
  failed(told(a), `${said(file)}:${line}`);
}
function with_room_for(p, size, align, had) {
  return had === 0 ? new P([], 0) : p;
}
function signed_float_text(v, is_32) {
  return (is_minus(v) ? "-" : "") + float_text(v, is_32);
}
