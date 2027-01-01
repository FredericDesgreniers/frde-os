const on_this_page = new Map();
// WHY: whoever asks first could be gone soon, and it's there for all others too.
function once_on_a_page(name, make) {
  if (!on_this_page.has(name)) {
    const before = [running, owner, owner_now, world];
    running = owner = owner_now = world = null;
    try {
      on_this_page.set(name, make());
    } finally {
      [running, owner, owner_now, world] = before;
    }
  }
  return on_this_page.get(name);
}
const number_of_this_page = (() => {
  const n = crypto.getRandomValues(new Uint32Array(1))[0] || 1;
  return () => n;
})();
function has_come(n) {
  return newest_of(n).x_ === null;
}
const were_refused = new WeakMap();
function refused(all, why) {
  const e = signs.refused_(all.from_, said(why));
  if (!all.from_) return;
  were_refused.get(all.from_)?.remove();
  were_refused.set(all.from_, e);
}
function new_guesses() {
  const all = new_guesses$base();
  if (all.from_) were_refused.get(all.from_)?.remove();
  return all;
}
const all_shared = new Map();
const BEFORE_IT_SAYS_SO = 3000, BEFORE_IT_TRIES_AGAIN = 1000;
let wires = 0, wire = null, says_so = null, will_open = false;
function wires_so_far() {
  return wires;
}
function hear_what_is_shared(name, shape, tell) {
  all_shared.set(name, { shape_: shape, tell_: tell, seen_: 0 });
  open_soon(0);
}
function open_soon(ms) {
  if (will_open) return;
  will_open = true;
  setTimeout(() => {
    will_open = false;
    if (document.visibilityState === "hidden") document.addEventListener("visibilitychange", () => open_soon(0), { once: true });
    else open_wire();
  }, ms);
}
// WHY: a browser only has a few connections to one place, and a page that waits for an answer on each of them could ask nothing else. Of these it has many.
function open_wire() {
  const asked = [...all_shared].map(([name, one]) => `${name}=${one.seen_}`).join("&");
  const now = new WebSocket(`${location.origin.replace("http", "ws")}/_shared?page=${number_of_this_page()}&${asked}`), before = wire, nth = ++wires;
  wire = now;
  before?.close();
  now.onopen = () => {
    clearTimeout(says_so);
    says_so = null;
    (signs ??= new_signs())?.is_lost_(false);
  };
  now.onmessage = (e) => {
    const [name, seen, is, changes] = JSON.parse(e.data), one = all_shared.get(name);
    one.seen_ = seen;
    one.tell_(received([is, changes, nth], one.shape_));
  };
  now.onclose = (e) => {
    if (wire !== now) return;
    const is_only_for_a_moment = e.code === 1000;
    if (!is_only_for_a_moment) says_so ??= setTimeout(() => (signs ??= new_signs())?.is_lost_(true), BEFORE_IT_SAYS_SO);
    open_soon(is_only_for_a_moment ? 0 : BEFORE_IT_TRIES_AGAIN);
  };
}
