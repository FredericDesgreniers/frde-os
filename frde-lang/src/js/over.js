let to_take_over = null;
let is_more_coming = false;
const answers = new Map();
const waiting_for_answers = new Map();
function counts() {
  return (to_take_over !== null || is_more_coming) && counts$base();
}
function from_the_server(id) {
  if (!counts()) return null;
  const name = name_of_a_part(id);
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
  return from_the_server(id) ?? page_part$base(id);
}
function page_parts(id) {
  return from_the_server(id) ?? page_parts$base(id);
}
function drawn_part(id) {
  return from_the_server(id) ?? drawn_part$base(id);
}
function drawn_parts(id) {
  return from_the_server(id) ?? drawn_parts$base(id);
}
function as_one(all) {
  return all.last_ ?? as_one$base(all);
}
// WHY: the server gave this a name, so here it has to take one too.
function to_find_again(node) {
  if (counts() && current(node).nodeType !== 1 && !current(node).first_) next_name(1);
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
// WHY: what someone wrote or chose before the script was there stays, if it's only in the place of what the server wrote.
function set_to(node, name, v) {
  const was = name === "value" ? node.defaultValue : name === "checked" ? node.defaultChecked : undefined;
  if (!is_there(node) || was === undefined || was !== (name === "value" ? String(v ?? "") : v)) set_to$base(node, name, v);
}
function chosen_by_the_server(select) {
  const all = [...select.options];
  return (all.find((o) => o.defaultSelected) ?? all[0])?.value ?? "";
}
function set_choice(node, name, v) {
  const chosen = node.value;
  node.is_chosen_ = is_there(node) && chosen !== chosen_by_the_server(node);
  set_choice$base(node, name, v);
  if (node.is_chosen_) node.value = node.choice_ = chosen;
}
function take_off(n, f) {
  waiting_for_answers.forEach((l) => l.delete(f));
  if (n.name_ === undefined || !n.shape_ || f.was_told_) return take_off$base(n, f);
  f.was_told_ = true;
  const name = digest(n.name_, f.q_);
  const told = answers.get(name);
  if (told) {
    answers.delete(name);
    take_answer(n, f, told);
  } else if (!is_more_coming) return take_off$base(n, f);
  else waiting_for_answers.set(name, (waiting_for_answers.get(name) ?? new Map()).set(f, n));
}
function take_answer(n, f, [, v, why]) {
  if (why === undefined) [f.v, f.x_] = [received(v, n.shape_), null];
  else f.x_ = new Failure(why, n);
}
function hear_answer(told) {
  if (told === 0) return no_more_answers();
  const [name] = told;
  const those = waiting_for_answers.get(name);
  if (!those?.size) return answers.set(name, told);
  waiting_for_answers.delete(name);
  those.forEach((n, f) => take_answer(n, f, told));
  those.forEach(again);
}
// WHY: a page that is all there is as old as its answers, so whoever asks after that asks for what is true then.
function no_more_answers() {
  is_more_coming = false;
  answers.clear();
  const all = [...waiting_for_answers.values()];
  waiting_for_answers.clear();
  all.forEach((those) => those.forEach((n, f) => take_off$base(n, f)));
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
  to_take_over.forEach((e) => {
    e = e.last_ ?? e;
    // WHY: what it's in may only be out of the page until an answer comes.
    if (e.parentNode) take_out(e);
  });
  to_take_over = null;
  if (!is_more_coming) no_more_answers();
  for (const e of document.querySelectorAll("input,textarea,select")) {
    const tell = (what) => e.dispatchEvent(new Event(what, { bubbles: true }));
    const is_a_choice = e.localName === "select" && (e.is_chosen_ ?? e.value !== chosen_by_the_server(e));
    if (is_a_choice || (e.localName !== "select" && e.value !== e.defaultValue && e.type !== "checkbox" && e.type !== "radio")) tell("input");
    if (is_a_choice || e.checked !== e.defaultChecked) tell("change");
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
