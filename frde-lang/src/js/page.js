const looked_up = new Map();
function read_part(id) {
  return document.getElementById(id).content;
}
function what_is_in(id) {
  if (!looked_up.has(id)) looked_up.set(id, read_part(id));
  return looked_up.get(id);
}
function page_part(id) {
  return what_is_in(id).firstChild.cloneNode(true);
}
function page_parts(id) {
  return what_is_in(id).cloneNode(true);
}
// WHY: a browser only draws what it read inside of an `<svg>`, so there is one around these.
function drawn_part(id) {
  return what_is_in(id).firstChild.firstChild.cloneNode(true);
}
function drawn_parts(id) {
  return what_is_in(id).firstChild.cloneNode(true);
}
// WHY: a table and an `<svg>` let no tag around what is in them, so several things are only between two marks. The last one stands for all.
function as_one(all) {
  const last = new_nothing();
  last.first_ = new_nothing();
  all.insertBefore(last.first_, all.firstChild);
  all.append(last);
  return last;
}
function all_of(node) {
  const all = [node];
  for (let n = node; node.first_ && n !== node.first_; ) all.push((n = n.previousSibling));
  return all.reverse();
}
function place(node, inside, next) {
  if (!node.first_) inside.insertBefore(node, next);
  else for (const n of all_of(node)) inside.insertBefore(n, next);
}
function new_many() {
  return document.createDocumentFragment();
}
function take_out(node) {
  if (node.first_) place(node, new_many(), null);
  else node.remove();
}
function swap(at, node) {
  if (at.parentNode) place(node, at.parentNode, at.first_ ?? at);
  take_out(at);
}
function node_inside(node, n) {
  node = node.firstChild;
  while (n-- > 0) node = node.nextSibling;
  return node;
}
function only_inside(node) {
  return node.firstChild;
}
function current(node) {
  while (node.now_) node = node.now_;
  return node;
}
function replace(at, node) {
  at = current(at);
  const now = current(node);
  if (at !== now) {
    swap(at, now);
    at.now_ = node;
  }
  return node;
}
function put_text(at, v) {
  at = current(at);
  if (at.nodeType !== 3) return replace(at, document.createTextNode(v));
  at.data = v;
  return at;
}
function show_text(at, read) {
  effect(read, (v, _, n) => (n.at_ = put_text(n.at_, v)), SHOWS, OF_A_TEXT, at);
}
function show_made(at, read, put, is_a_part) {
  effect(read, (v, _, n) => (n.at_ = put(n.at_, v)), SHOWS, is_a_part ? OF_A_PART : OF_A_TEXT, at);
}
function show_attribute(node, read, set) {
  effect(read, set, SHOWS, OF_AN_ATTRIBUTE, node);
}
function show_set(node, name, read) {
  show_attribute(node, read, (v) => set_to(node, name, v));
}
function show_class(node, name, read) {
  show_attribute(node, read, (v) => set_class(node, name, v));
}
function show_style(node, name, read) {
  show_attribute(node, read, (v) => set_style(node, name, v));
}
function put_nothing(at) {
  at = current(at);
  return at.nodeType === 8 && !at.first_ ? at : replace(at, new_nothing());
}
function new_nothing() {
  return document.createComment("");
}
const are_of_the_node = ["value", "checked", "disabled", "selected"];
function set_to(node, name, v) {
  if (are_of_the_node.includes(name) && name in node) node[name] = v ?? "";
  else if (v === false || v === null) node.removeAttribute(name);
  else node.setAttribute(name, v === true ? "" : v);
}
// WHY: a browser leaves out these signs before it looks what kind of address it is. An address that is a program would run as a part of the page.
function set_address(node, name, v) {
  const is_a_program = typeof v === "string" && [...v].filter((c) => c > " ").join("").toLowerCase().startsWith("javascript:");
  set_to(node, name, is_a_program ? null : v);
}
// WHY: a browser takes another option when the chosen one goes, and doesn't go back to it when it's there again.
function set_choice(node, name, v) {
  if (node.choice_ === undefined) {
    const choose = () => {
      if (!node.multiple) node.value = node.choice_;
    };
    new MutationObserver(choose).observe(node, { childList: true, subtree: true, characterData: true, attributes: true });
    // WHY: someone's choice has to be known before anything that the program does with it changes the options.
    for (const e of ["input", "change"]) node.addEventListener(e, () => (node.choice_ = node.value), true);
  }
  node.value = node.choice_ = v ?? "";
}
function show_choice(node, name, read) {
  show_attribute(node, read, (v) => set_choice(node, name, v));
}
function show_address(node, name, read) {
  show_attribute(node, read, (v) => set_address(node, name, v));
}
function set_class(node, name, v) {
  if (v || node.className) node.classList.toggle(name, v);
}
function set_style(node, name, v) {
  node.style.setProperty(name, v);
}
function listen(node, name, f) {
  node.addEventListener(name, (e) => {
    const before = pressed;
    pressed = (e.submitter ?? e.target).closest?.("button,a,summary,[role=button],[role=tab]") ?? null;
    try {
      or_lets_go(f, e);
    } finally {
      pressed = before;
    }
  });
}
function value_of(e) {
  return text(e.target.value);
}
function is_checked(e) {
  return e.target.checked;
}
function key_of(e) {
  return text(e.key);
}
function prevent(e) {
  e.preventDefault();
}
// WHY: a drawing has units of its own, and is mostly not as large as those say.
function place_of(e) {
  const box = e.currentTarget.getBoundingClientRect();
  const of_the_drawing = e.currentTarget.getScreenCTM?.();
  return of_the_drawing ? new DOMPoint(e.clientX, e.clientY).matrixTransform(of_the_drawing.inverse()) : { x: e.clientX - box.x, y: e.clientY - box.y };
}
function x_of(e) {
  return place_of(e).x;
}
function y_of(e) {
  return place_of(e).y;
}
function left_of(e) {
  return e.currentTarget.offsetLeft;
}
function room_of(e) {
  return e.currentTarget.offsetParent.clientWidth;
}
function hold(e) {
  e.currentTarget.setPointerCapture(e.pointerId);
}
function listen_to(what, name, f) {
  const of = what ? globalThis.matchMedia(what) : name === "visibilitychange" ? document : globalThis;
  const g = () => or_lets_go(f);
  of.addEventListener(name, g);
  on_gone(() => of.removeEventListener(name, g));
}
function address_now() {
  return text(location.hash.slice(1));
}
function go_to(address) {
  location.hash = said(address);
}
function is_true_of_the_window(what) {
  return globalThis.matchMedia(said(what)).matches;
}
function is_seen_now() {
  return !document.hidden;
}
function begin_anew() {
  location.reload();
}
function moment(seconds) {
  const t = new Date(seconds * 1000), two = (n) => String(n).padStart(2, "0");
  return text(`${t.getFullYear()}-${two(t.getMonth() + 1)}-${two(t.getDate())} ${two(t.getHours())}:${two(t.getMinutes())}:${two(t.getSeconds())}`);
}
function time_of_day(seconds) {
  return text(new Date(seconds * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }));
}
function site_now() {
  return text(location.hostname);
}
function path_now() {
  return text(location.pathname);
}
function browser_now() {
  return text(navigator.userAgent);
}
function show_own_frame(on) {
  // WHY: another site's page has no such tag for whoever is in it.
  const f = globalThis.frameElement;
  if (f) f.style.display = on ? "" : "none";
}
function can_have_passkeys() {
  return Boolean(globalThis.PublicKeyCredential && navigator.credentials);
}
function in_base64(b) {
  return btoa(String.fromCharCode(...new Uint8Array(b))).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
}
function of_base64(s) {
  return Uint8Array.from(atob(s.replaceAll("-", "+").replaceAll("_", "/")), (c) => c.charCodeAt(0));
}
async function in_four_parts(asked, last) {
  // WHY: an error of the browser has a name without a space in it, so it can't be taken for four parts.
  try {
    const made = await asked, r = made.response;
    return text([made.id, in_base64(r.clientDataJSON), in_base64(r.getAuthenticatorData?.() ?? r.authenticatorData), in_base64(last(r))].join(" "));
  } catch (e) {
    return text(e.name);
  }
}
function make_a_passkey(site, who, challenge) {
  const name = said(who), with_ecdsa = [{ type: "public-key", alg: -7 }];
  const user = { id: crypto.getRandomValues(new Uint8Array(16)), name: name, displayName: name };
  const asked = { rp: { id: location.hostname, name: said(site) }, user: user, challenge: of_base64(said(challenge)), pubKeyCredParams: with_ecdsa, authenticatorSelection: { userVerification: "required", residentKey: "preferred" }, timeout: 120000 };
  return in_four_parts(navigator.credentials.create({ publicKey: asked }), (r) => r.getPublicKey());
}
function sign_with_a_passkey(challenge, known) {
  const allowed = said(known).split(" ").filter(Boolean).map((id) => ({ type: "public-key", id: of_base64(id) }));
  const asked = { rpId: location.hostname, challenge: of_base64(said(challenge)), userVerification: "required", timeout: 120000, allowCredentials: allowed };
  return in_four_parts(navigator.credentials.get({ publicKey: asked }), (r) => r.signature);
}
function scrolled() {
  return globalThis.scrollY;
}
function scroll_to(y) {
  globalThis.scrollTo(0, y);
}
function remembered(name) {
  // WHY: a browser that keeps nothing for a site throws instead of saying so.
  try {
    return text(globalThis.localStorage.getItem(said(name)) ?? "");
  } catch {
    return text("");
  }
}
function remember(name, what) {
  try {
    globalThis.localStorage.setItem(said(name), said(what));
  } catch {}
}
function do_to(node, what) {
  node[what]();
}
function soon(f) {
  queueMicrotask(() => or_lets_go(f));
}
function sleep(ms) {
  return new Promise((f) => setTimeout(f, ms));
}
function mount(make) {
  in_a_change(() => {
    const at = shown(make);
    world.after_.unshift(() => place(current(at), document.body, null));
  });
}
function elsewhere(make) {
  let there = null;
  // WHY: what is in there can ask for the tag itself, as to open a dialog, and then it has to be in the page already.
  effect(() => {}, () => place(current(there), document.body, null), ACTS);
  there = shown(make);
  on_gone(() => take_out(current(there)));
  return new_nothing();
}
function call(f, v) {
  return f(v);
}
function throw_failure(why) {
  throw new Failure(said(why));
}
function why_it_failed(x) {
  return text(typeof x.why_ === "string" ? x.why_ : "Something went wrong here");
}
