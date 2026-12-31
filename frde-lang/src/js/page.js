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
  effect(read, (v) => {
    at = put_text(at, v);
  }, SHOWS);
}
function show_set(node, name, read) {
  effect(read, (v) => set_to(node, name, v), SHOWS);
}
function show_class(node, name, read) {
  effect(read, (v) => set_class(node, name, v), SHOWS);
}
function show_style(node, name, read) {
  effect(read, (v) => set_style(node, name, v), SHOWS);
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
  effect(read, (v) => set_choice(node, name, v), SHOWS);
}
function show_address(node, name, read) {
  effect(read, (v) => set_address(node, name, v), SHOWS);
}
function set_class(node, name, v) {
  node.classList.toggle(name, v);
}
function set_style(node, name, v) {
  node.style.setProperty(name, v);
}
function listen(node, name, f) {
  node.addEventListener(name, (e) => or_lets_go(f, e));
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
