let to_take_over = null;
let is_more_coming = false;
const answers = new Map();
const waiting_for_answers = new Map();
// WHY: what the server found out was asked with what everything was at the start. What came from a change here can ask for something else under the same name.
function came_from_a_change(n, seen = new Set()) {
  if (!n || seen.has(n)) return false;
  seen.add(n);
  if (n.was_changed_ || came_from_a_change(n.up_, seen) || came_from_a_change(n.follows_, seen)) return true;
  for (let l = n.reads_; l; l = l.next_) if (came_from_a_change(l.of_, seen)) return true;
  return false;
}
function give(n, v) {
  n.was_changed_ = true;
  give$base(n, v);
}
function guess(n, g) {
  n.was_changed_ = true;
  return guess$base(n, g);
}
function read(n) {
  const r = read$base(n);
  if (!running && owner && (is_more_coming || answers.size) && came_from_a_change(n)) owner.was_changed_ = true;
  return r;
}
// WHY: a server never hears anything, so nothing that it made came from what is heard first.
function answered(n) {
  if (n.shape_ !== undefined || n.was_told_) n.was_changed_ = true;
  n.was_told_ = true;
}
// WHY: an answer that is still on its way is found by the name of who asks, and that comes from all that was made before it.
function has_to_count() {
  return (to_take_over || is_more_coming) && owner?.name_ !== undefined;
}
function from_the_server() {
  if (!has_to_count()) return null;
  const name = next_name();
  const node = to_take_over?.get(name);
  if (!node) return null;
  to_take_over.delete(name);
  // WHY: something else may have been in its place for a moment, until all was known.
  (node.last_ ?? node).now_ = null;
  return node;
}
function read_part(id) {
  const t = document.createElement("template");
  t.innerHTML = parts_of_the_page[id];
  return t.content;
}
function page_part(id) {
  return from_the_server() ?? page_part$base(id);
}
function page_parts(id) {
  return from_the_server() ?? page_parts$base(id);
}
function drawn_part(id) {
  return from_the_server() ?? drawn_part$base(id);
}
function drawn_parts(id) {
  return from_the_server() ?? drawn_parts$base(id);
}
function as_one(all) {
  return all.last_ ?? as_one$base(all);
}
// WHY: the server gave this a name, so here it has to take one too.
function to_find_again(node) {
  if (has_to_count() && current(node).nodeType !== 1 && !current(node).first_) next_name();
  return node;
}
function is_there(node) {
  return to_take_over !== null && node.isConnected;
}
function only_inside(node) {
  if (!node.firstChild) node.append(new_nothing());
  return as_a_place(node.lastChild);
}
function as_a_place(node) {
  node.is_place_ = to_take_over !== null;
  return node;
}
// WHY: what the server put in a place can be shown somewhere else in the meantime, so it doesn't lead to what is there now.
function replace(at, node) {
  const is_place = at.is_place_;
  at.is_place_ = false;
  if (!is_place) return replace$base(at, node);
  if (at !== current(node)) swap(at, current(node));
  return node;
}
// WHY: a row that is only a text has no name, so what the server wrote for it can't be found again.
function place_rows(at, now, had) {
  if (at.is_place_) {
    at.is_place_ = false;
    for (let n = at.previousSibling; n && !is_mark(n, "["); ) {
      const before = (n.first_ ?? n).previousSibling;
      if (n.nodeType === 3) n.remove();
      n = before;
    }
  }
  place_rows$base(at, now, had);
}
function node_inside(node, n) {
  if (to_take_over === null) return node.childNodes[n];
  for (let c = node.last_ ? node.nextSibling : node.firstChild; ; c = c.nextSibling) {
    const first = c;
    const is_a_place = is_mark(c, "[");
    if (is_a_place) c = end_of_place(c);
    if (!c) throw new Error("A browser reads this part of the page in another way than it was made. Is there something in a <p> or a <table> that can't be right in one, as a <div>?");
    if (n-- > 0) continue;
    if (!is_a_place) return c;
    if (c.previousSibling === first) c.before(new_nothing());
    return as_a_place(c.previousSibling);
  }
}
function set_to(node, name, v) {
  if (!is_there(node) || node.localName === "select") set_to$base(node, name, v);
}
function set_class(node, name, v) {
  if (!is_there(node)) set_class$base(node, name, v);
}
function set_style(node, name, v) {
  if (!is_there(node)) set_style$base(node, name, v);
}
function take_off(n, f) {
  if (waiting_for_answers.get(n.name_)?.[1] === f) waiting_for_answers.delete(n.name_);
  if (n.name_ !== undefined && n.shape_ && !n.was_told_ && !came_from_a_change(n)) {
    n.was_told_ = true;
    const told = answers.get(n.name_);
    if (told) {
      answers.delete(n.name_);
      return take_answer(n, f, told);
    }
    if (is_more_coming) {
      const [m, g] = waiting_for_answers.get(n.name_) ?? [];
      waiting_for_answers.set(n.name_, [n, f]);
      if (m && !m.is_gone_) take_off$base(m, g);
      return;
    }
  }
  return take_off$base(n, f);
}
function take_answer(n, f, [, v, why]) {
  if (why === undefined) [f.v, f.x_] = [received(v, n.shape_), null];
  else f.x_ = new Failure(why, n);
}
function hear_answer(told) {
  if (told === 0) {
    is_more_coming = false;
    waiting_for_answers.forEach(([n, f]) => take_off$base(n, f));
    return;
  }
  const [name] = told;
  const those = waiting_for_answers.get(name);
  if (!those) return answers.set(name, told);
  waiting_for_answers.delete(name);
  take_answer(...those, told);
  again(those[0]);
}
function mount(make) {
  in_a_change(() => {
    const at = shown(make);
    world.after_.unshift(() => {
      const node = current(at);
      if (!node.isConnected) {
        document.body.replaceChildren();
        place(node, document.body, null);
      }
    });
  });
}
function start(main) {
  const told = (globalThis.$f ??= [0]);
  const all = document.querySelectorAll("[h]");
  to_take_over = new Map(Array.from(all, (e) => [e.getAttribute("h"), e]));
  const marks = document.createTreeWalker(document.body, 128), open = [];
  for (let n; (n = marks.nextNode()); ) {
    if (n.data[0] === "(") open.push(n);
    else if (n.data === ")") {
      const first = open.pop();
      n.first_ = first;
      first.last_ = n;
      to_take_over.set(first.data.slice(1), first);
    }
  }
  is_more_coming = !told.includes(0);
  told.forEach((t) => t && answers.set(t[0], t));
  told.push = (...all) => all.forEach(hear_answer);
  told.over = true;
  under_a_top(new Live(null, null), main);
  // WHY: what the server showed and nobody here made is something that has changed since.
  to_take_over.forEach((e) => e.isConnected && take_out(e.last_ ?? e));
  to_take_over = null;
  for (const e of document.querySelectorAll("input,textarea,select")) {
    if (e.localName === "select" ? false : e.value !== e.defaultValue && e.type !== "checkbox" && e.type !== "radio") e.dispatchEvent(new Event("input", { bubbles: true }));
    if (e.checked !== e.defaultChecked) e.dispatchEvent(new Event("change", { bubbles: true }));
  }
}
async function call_server(name, given, shape, failed) {
  let why = "The server can't be reached";
  try {
    const a = await fetch(`/_call/${name}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(given.slice(1)) });
    if (a.ok) return received(await a.json(), shape);
    why = "The server couldn't do this";
  } catch {}
  return failed(text(why));
}
