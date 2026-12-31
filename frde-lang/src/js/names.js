// WHY: a server and a browser run the same program. So a name says all that something was made from, and what differs in any of it has another name and is never taken for the same.
let is_acting = false;
function counts() {
  return !is_acting && owner_now !== null && owner.name_ !== undefined;
}
// WHY: what can't be compared, as a function, is never the same as anything.
function digest(s, v) {
  let a = 1, b = 2;
  const add = (x) => {
    a = Math.imul(a ^ x, 2654435761);
    a ^= a >>> 15;
    b = Math.imul(b ^ x, 1597334677);
    b ^= b >>> 13;
  };
  const add_text = (s) => {
    for (let i = 0; i < s.length; i++) add(s.charCodeAt(i));
    add(s.length);
  };
  const add_list = (o, k, n, deep) => {
    add(n);
    for (let i = 0; i < n; i++) walk(o[k + i], deep);
  };
  const walk = (v, deep) => {
    if (v instanceof Failure) v = said(why_it_failed(v));
    if (Number.isSafeInteger(v)) {
      add(v);
      add(v / 4294967296);
    } else if (v === null || (typeof v !== "object" && typeof v !== "function")) add_text(`${typeof v} ${v}`);
    // WHY: who looks into one of these is told apart by what is in it then.
    else if (v instanceof Live) add(3);
    else if (deep > 99) add(Math.random() * 4294967296);
    else if (Array.isArray(v)) add_list(v, 0, v.length, deep + 1);
    else if (v.p instanceof P && "cap" in v) add_list(v.p.o, v.p.k, v.len, deep + 1);
    else if (v instanceof P && v.o === null) add(5);
    else if (v instanceof P && typeof v.w !== "object") {
      if (v.w === undefined) walk(at(v), deep + 1);
      else add_list(v.o, v.k, v.w, deep + 1);
    } else if (Object.getPrototypeOf(v) === Object.prototype) {
      const all = Object.values(v);
      add_list(all, 0, all.length, deep + 1);
    } else add(Math.random() * 4294967296);
  };
  add_text(s);
  walk(v, 0);
  return `${(a >>> 0).toString(36)}${(b >>> 12).toString(36)}`;
}
function trail() {
  const n = owner, r = owner_now;
  if (r.named_in_ !== n.runs_) {
    r.named_in_ = n.runs_;
    r.names_ = 0;
    r.trail_ = n.name_;
  }
  return r;
}
function made_from(v) {
  if (counts()) trail().trail_ = digest(owner_now.trail_, v);
}
function next_name(what) {
  const r = trail();
  return digest(r.trail_, [r.names_++, what]);
}
function named(n) {
  if (typeof n !== "function" && counts()) n.name_ = next_name(0);
  return n;
}
const marks_of_parts = [];
function name_of_a_part(id) {
  // WHY: each tag of a page has one, and this many letters are enough to tell them apart.
  return next_name((marks_of_parts[id] ??= digest(parts_of_the_page[id], 0))).slice(0, 7);
}
function read(n) {
  const r = read$base(n);
  if (!running) made_from(r.v);
  return r;
}
// WHY: a server doesn't act, so what is made or looked at there has no name.
function act(n, v, before) {
  const was = is_acting;
  is_acting = true;
  act$base(n, v, before);
  is_acting = was;
}
function under_a_top(top, f) {
  const before = [running, owner, owner_now, world];
  running = world = null;
  top.name_ = "";
  owner = owner_now = top;
  try {
    return f();
  } finally {
    [running, owner, owner_now, world] = before;
  }
}
