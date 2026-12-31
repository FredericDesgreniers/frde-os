const looked_up = new Map();
function page_part(id) {
  if (!looked_up.has(id)) looked_up.set(id, document.getElementById(id).content.firstChild);
  return looked_up.get(id).cloneNode(true);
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
  node = current(node);
  if (at !== node) {
    at.replaceWith(node);
    at.now_ = node;
  }
  return node;
}
function put_text(at, v) {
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
  return at.nodeType === 8 ? at : replace(at, new_nothing());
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
    world.after_.unshift(() => document.body.append(current(at)));
  });
}
function elsewhere(make) {
  let there = null;
  // WHY: what is in there can ask for the tag itself, as to open a dialog, and then it has to be in the page already.
  effect(() => {}, () => document.body.append(current(there)), ACTS);
  there = shown(make);
  on_gone(() => current(there).remove());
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
