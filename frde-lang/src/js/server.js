// WHY: a browser takes a style only if it's one value, and here it's written among the others.
function is_one_value(v) {
  const to_close = [];
  const is_space = (c) => " \n\r\t\f".includes(c);
  const is_in_a_name = (c) => c !== undefined && (c === "-" || c === "_" || (c >= "0" && c <= "9") || (c >= "a" && c <= "z") || (c >= "A" && c <= "Z"));
  for (let i = 0; i < v.length; i++) {
    const c = v[i];
    if (c === "\"" || c === "'") {
      for (i++; v[i] !== c; i++) {
        if (v[i] === "\\") i++;
        if (i >= v.length || "\n\r\f".includes(v[i])) return false;
      }
    } else if (c === "(" && i > 2 && v.slice(i - 3, i).toLowerCase() === "url" && !is_in_a_name(v[i - 4])) {
      // WHY: browsers don't agree on which of these are in a name.
      if (v[i - 4] > "~") return false;
      for (i++; i < v.length && is_space(v[i]); ) i++;
      if (v[i] === "\"" || v[i] === "'") {
        to_close.push(")");
        i--;
        continue;
      }
      for (; v[i] !== ")"; i++) if (i >= v.length || !(is_in_a_name(v[i]) || "./:;?#=&%+,~@".includes(v[i]))) return false;
    } else if (c === "(" || c === "[") to_close.push(c === "(" ? ")" : "]");
    else if (c === ")" || c === "]") {
      if (to_close.pop() !== c) return false;
    } else if ((c < " " && !is_space(c)) || c === "\x7f" || ";!{}\\".includes(c) || v.startsWith("/*", i)) return false;
  }
  return to_close.length === 0;
}
function escaped(s) {
  return s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll("\"", "&quot;");
}
// WHY: its own functions are in quotes, because they have the names that a browser gives them.
class PageNode {
  constructor(kind, name) {
    this.nodeType = kind;
    this.localName = name;
    this.data = "";
    this.attributes = null;
    this.styles = null;
    this.fixed_style = null;
    this.parentNode = this.firstChild = this.lastChild = this.previousSibling = this.nextSibling = null;
  }
  get "childNodes"() {
    const all = [];
    for (let n = this.firstChild; n; n = n.nextSibling) all.push(n);
    return all;
  }
  "remove"() {
    const p = this.parentNode;
    if (!p) return;
    if (this.previousSibling) this.previousSibling.nextSibling = this.nextSibling;
    else p.firstChild = this.nextSibling;
    if (this.nextSibling) this.nextSibling.previousSibling = this.previousSibling;
    else p.lastChild = this.previousSibling;
    this.parentNode = this.previousSibling = this.nextSibling = null;
  }
  "put_in"(p, next) {
    if (this.nodeType === 11) return this.childNodes.forEach((n) => n.put_in(p, next));
    this.remove();
    const before = next ? next.previousSibling : p.lastChild;
    this.parentNode = p;
    this.previousSibling = before;
    this.nextSibling = next;
    if (before) before.nextSibling = this;
    else p.firstChild = this;
    if (next) next.previousSibling = this;
    else p.lastChild = this;
  }
  "before"(node) {
    if (this.parentNode && node !== this) node.put_in(this.parentNode, this);
  }
  "insertBefore"(node, next) {
    if (node !== next) node.put_in(this, next);
  }
  "append"(node) {
    node.put_in(this, null);
  }
  "replaceChildren"(node) {
    while (this.firstChild) this.firstChild.remove();
    this.append(node);
  }
  "cloneNode"() {
    const n = new PageNode(this.nodeType, this.localName);
    n.data = this.data;
    if (this.attributes) n.attributes = new Map(this.attributes);
    for (let c = this.firstChild; c; c = c.nextSibling) n.append(c.cloneNode());
    return n;
  }
  "setAttribute"(name, v) {
    (this.attributes ??= new Map()).set(name, String(v));
  }
  "removeAttribute"(name) {
    this.attributes?.delete(name);
  }
  get "className"() {
    return this.attributes?.get("class") ?? "";
  }
  get "classList"() {
    return {
      toggle: (name, is_on) => {
        const all = new Set((this.attributes?.get("class") ?? "").split(" ").filter(Boolean));
        if (is_on) all.add(name);
        else all.delete(name);
        this.setAttribute("class", [...all].join(" "));
      },
    };
  }
  get "style"() {
    return {
      setProperty: (name, v) => {
        if (!is_one_value(String(v ?? ""))) return;
        if (!this.styles) {
          this.styles = new Map();
          this.fixed_style = this.attributes?.get("style");
        }
        this.styles.set(name, v);
        const all = [...this.styles].map(([n, v]) => `${n}:${v}`);
        this.setAttribute("style", (this.fixed_style ? [this.fixed_style, ...all] : all).join(";"));
      },
    };
  }
  "addEventListener"() {}
  get "outerHTML"() {
    if (this.nodeType === 3) return this.data.replaceAll("&", "&amp;").replaceAll("<", "&lt;");
    if (this.nodeType === 8) return `<!--${this.data}-->`;
    let s = `<${this.localName}`;
    this.attributes?.forEach((v, name) => (s += v === "" ? ` ${name}` : ` ${name}="${escaped(v)}"`));
    if (this.localName === "option" && is_chosen(this)) s += " selected";
    s += ">";
    if (have_no_inside.has(this.localName)) return s;
    if (this.localName === "textarea") {
      const v = this.attributes?.get("value");
      return `${s}\n${v === undefined ? this.innerHTML : escaped(v)}</textarea>`;
    }
    return `${s}${this.innerHTML}</${this.localName}>`;
  }
  get "innerHTML"() {
    let s = "";
    for (let n = this.firstChild; n; n = n.nextSibling) s += n.outerHTML;
    return s;
  }
}
function text_in(node) {
  return node.nodeType === 3 ? node.data : node.childNodes.map(text_in).join("");
}
function is_chosen(option) {
  let select = option.parentNode;
  while (select && select.localName !== "select") select = select.parentNode;
  return select?.choice_ !== undefined && select.choice_ === (option.attributes?.get("value") ?? text_in(option));
}
function set_choice(node, name, v) {
  node.choice_ = String(v ?? "");
}
function mark_of_a_place(what) {
  const n = new PageNode(8, null);
  n.data = what;
  return n;
}
function read_part(id) {
  const html = parts_of_the_page[id];
  const top = new_many();
  let at = top;
  const plain = (s) => s.replaceAll("&quot;", "\"").replaceAll("&lt;", "<").replaceAll("&amp;", "&");
  const tags = new RegExp("<!>|</[^>]*>|<([a-z0-9:_-]+)((?:\"[^\"]*\"|[^\">])*)>|[^<]+", "g");
  for (const [all, name, given] of html.matchAll(tags)) {
    if (all === "<!>") at.append(mark_of_a_place(""));
    else if (all.startsWith("</")) {
      if (at.childNodes.length > 1) mark_places(at);
      at = at.parentNode;
    }
    else if (!name) {
      const n = new PageNode(3, null);
      n.data = plain(all);
      at.append(n);
    } else {
      const n = new PageNode(1, name);
      for (const [, k, , v] of given.matchAll(new RegExp("([^ =]+)(=\"([^\"]*)\")?", "g"))) n.setAttribute(k, plain(v ?? ""));
      at.append(n);
      if (!have_no_inside.has(name)) at = n;
    }
  }
  return top;
}
// WHY: where something goes between other things has to be found again, and texts next to each other become one.
function mark_places(inside) {
  for (const n of inside.childNodes) {
    if (!is_mark(n, "") || is_mark(n.previousSibling, "[")) continue;
    inside.insertBefore(mark_of_a_place("["), n);
    inside.insertBefore(mark_of_a_place("]"), n.nextSibling);
  }
}
function new_many() {
  return new PageNode(11, null);
}
const most_to_wait = 30000;
const most_to_read = 1 << 20;
function new_nothing() {
  return mark_of_a_place("");
}
function put_text(at, v) {
  at = current(at);
  if (at.nodeType === 3) {
    at.data = String(v);
    return at;
  }
  const n = new PageNode(3, null);
  n.data = String(v);
  return replace(at, n);
}
function with_name(node, id) {
  node.setAttribute("h", name_of_a_part(id));
  return node;
}
function page_part(id) {
  return with_name(page_part$base(id), id);
}
function drawn_part(id) {
  return with_name(drawn_part$base(id), id);
}
function with_places(all, id) {
  mark_places(all);
  all.name_ = name_of_a_part(id);
  return all;
}
function page_parts(id) {
  return with_places(page_parts$base(id), id);
}
function drawn_parts(id) {
  return with_places(drawn_parts$base(id), id);
}
function as_one(all) {
  const last = as_one$base(all);
  last.first_.data = `(${all.name_}`;
  last.data = ")";
  return last;
}
function only_inside(node) {
  return node.lastChild;
}
function node_inside(node, n) {
  for (let c = node.firstChild; ; c = c.nextSibling) {
    const is_a_place = is_mark(c, "[");
    if (n-- === 0) return is_a_place ? c.nextSibling : c;
    if (is_a_place) c = end_of_place(c);
  }
}
function set_to(node, name, v) {
  if (v === false || v === null) node.removeAttribute(name);
  else node.setAttribute(name, v === true ? "" : v);
}
function listen() {}
// WHY: nobody presses anything here, and what waits without a place of its own is there before the page is sent.
function new_signs() {
  return null;
}
function is_drawn_at(node) {
  for (let n = node.parentNode; n; n = n.parentNode) if (n.localName === "svg" || n.localName === "foreignobject") return n.localName === "svg";
  return false;
}
function replace(at, node) {
  at = current(at);
  const now = current(node);
  if (at === now) return node;
  const name = at.first_ ? at.first_.data.slice(1) : at.attributes?.get("h");
  if (name) {
    let top = at;
    while (top.parentNode) top = top.parentNode;
    if (top.page_?.is_sent_) top.page_.instead_.push([name, now, is_drawn_at(at)]);
  }
  swap(at, now);
  at.now_ = node;
  return node;
}
// WHY: what is sent before the rest is there has to be found again in the browser.
function to_find_again(node) {
  const now = current(node);
  if (now.nodeType === 1 || now.first_) return node;
  const all = new_many();
  all.name_ = next_name(1);
  all.append(now);
  return as_one(all);
}
function effect(f, act, kind, sign, at) {
  if (kind === ACTS) belongs_here(new Live(f));
  else effect$base(f, act, kind, sign, at);
}
function never() {}
function hear(question, _, same_question, same, shape) {
  return ask(question, never, same_question, same, null);
}
function take_off(n, f) {
  if (n.answer_ === never) return;
  const promise = take_off$base(n, f);
  f.page_ = n.around_.page_;
  f.page_.asks_++;
  return promise;
}
// WHY: the page is done when nobody waits any more, also when what waited is gone.
function stop_flight(f) {
  stop_flight$base(f);
  if (!f.page_) return;
  const p = f.page_;
  p.asks_--;
  f.page_ = null;
  soon(() => send_page(p));
}
function answered(n, f) {
  const p = n.around_.page_;
  p.asks_--;
  f.page_ = null;
  if (n.shape_) {
    const name = digest(n.name_, f.q_);
    if (f.x_ === null) p.answers_.push([name, to_send(f.v, n.shape_)]);
    else {
      if (typeof f.x_.why_ !== "string") say_failure(f.x_);
      p.answers_.push([name, 0, typeof f.x_.why_ === "string" ? f.x_.why_ : "Something went wrong here"]);
    }
  }
  soon(() => send_page(p));
}
function mount(make) {
  const p = owner.around_.page_;
  in_a_change(() => {
    p.first_ = world;
    const at = shown(make);
    world.after_.unshift(() => {
      place(current(at), p.body_, null);
      p.has_landed_ = true;
    });
  });
  soon(() => send_page(p));
}
function send_page(p) {
  if (p.is_over_) return;
  const is_all = p.asks_ === 0 || p.is_too_late_;
  if (!p.has_landed_) {
    if (!is_all) return;
    let c = p.first_;
    while (c.became_) c = c.became_;
    if (!c.landed_) land(c);
  }
  const json = (x) => JSON.stringify(x).replaceAll("<", "\\u003c");
  const told = p.answers_.splice(0);
  if (is_all) told.push(0);
  let s;
  if (!p.is_sent_) {
    const swap = "$s=(h,d,t=document.currentScript.previousElementSibling)=>{if(!$f.over){let e=document.querySelector(`[h=\"${h}\"]`),n=1,o;if(!e)for(o=document.createTreeWalker(document.body,128);(e=o.nextNode())&&e.data!==`(${h}`;);if(o&&e)for(;n;o.remove()){o=e.nextSibling;if(o.nodeType===8)n+=o.data[0]===\"(\"?1:o.data===\")\"?-1:0}e?.replaceWith(...(d?t.content.firstChild:t.content).childNodes)}t.remove()};";
    const script = `/${name_of_the_page}.js`;
    s = `${start_of_the_page}${p.body_.innerHTML}<script>${is_all ? "" : swap}$f=${json(told)}</script><script type="module" async src="${script}"></script>`;
    p.is_sent_ = true;
    p.begin_();
    p.instead_ = [];
  } else {
    if (!told.length && !p.instead_.length) return;
    const first = `$f.push(${told.map(json).join()});`;
    const all = p.instead_.splice(0).filter(([, n]) => n.parentNode);
    s = all.map(([h, n, is_drawn]) => {
      const html = all_of(n).map((n) => n.outerHTML).join("");
      return `<template>${is_drawn ? `<svg>${html}</svg>` : html}</template><script>$s(${json(h)}${is_drawn ? ",1" : ""})</script>`;
    }).join("") + `<script>${first}</script>`;
  }
  p.send_(s);
  if (is_all) p.end_();
}
function page_for(program, asked) {
  return new Promise((answer) => {
    const as_bytes = new TextEncoder();
    const p = { asked_: asked, body_: new PageNode(1, "body"), asks_: 0, answers_: [], instead_: [], first_: null, has_landed_: false, is_sent_: false, is_too_late_: false, is_over_: false, begin_: null, send_: null, end_: null };
    const top = new Live(null, null);
    top.around_ = { ...nothing_around, page_: p };
    p.body_.page_ = p;
    let to;
    const late = setTimeout(() => {
      p.is_too_late_ = true;
      send_page(p);
    }, most_to_wait);
    const close = () => {
      p.is_over_ = true;
      clearTimeout(late);
      if (top.own_) all_gone(top.own_);
    };
    const stream = new ReadableStream({ start: (c) => void (to = c), cancel: close });
    p.send_ = (s) => to.enqueue(as_bytes.encode(s));
    p.begin_ = () => answer(new Response(stream, { headers: { "content-type": "text/html; charset=utf-8" } }));
    p.end_ = () => {
      to.close();
      close();
    };
    try {
      or_lets_go(() => under_a_top(top, program));
    } catch (e) {
      say_failure(e);
      close();
      answer(new Response("Something went wrong here", { status: 500 }));
    }
  });
}
async function text_of(request) {
  let s = "", n = 0;
  const to_text = new TextDecoder();
  for await (const b of request.body ?? []) {
    n += b.length;
    if (n > most_to_read) return null;
    s += to_text.decode(b, { stream: true });
  }
  return s;
}
async function answer_call(request, name) {
  const no = (status) => new Response(null, { status: status });
  if (!Object.hasOwn(calls_from_outside, name)) return no(404);
  if (request.method !== "POST") return no(405);
  // WHY: another site can make a browser send something here, with all that says who someone is. But not as JSON, and not without saying so.
  const from = request.headers.get("sec-fetch-site");
  if ((from !== null && from !== "same-origin") || !request.headers.get("content-type")?.startsWith("application/json")) return no(403);
  const [f, shapes, shape] = calls_from_outside[name];
  let given;
  try {
    const s = await text_of(request);
    if (s === null) return no(413);
    const all = JSON.parse(s);
    if (!Array.isArray(all) || all.length !== shapes.length) return no(400);
    given = all.map((x, i) => received(x, shapes[i])).filter((_, i) => shapes[i][0] !== NOTHING);
  } catch {
    return no(400);
  }
  try {
    return new Response(JSON.stringify(to_send(await f(...given), shape)), { headers: { "content-type": "application/json" } });
  } catch (e) {
    say_failure(e);
    return no(500);
  }
}
function start(main) {
  return {
    fetch: (request) => {
      const { pathname: path } = new URL(request.url);
      return path.startsWith("/_call/") ? answer_call(request, decodeURIComponent(path.slice(7))) : page_for(main, request);
    },
  };
}
function what_was_asked() {
  return owner.around_.page_.asked_;
}
function site_now() {
  return text(new URL(what_was_asked().url).hostname);
}
function path_now() {
  return text(new URL(what_was_asked().url).pathname);
}
function browser_now() {
  return text(what_was_asked().headers.get("user-agent") ?? "");
}
// WHY: only the browser knows these, and it finds out when it takes the page over.
function listen_to() {}
function address_now() {
  return text("");
}
function is_true_of_the_window() {
  return false;
}
function is_seen_now() {
  return true;
}
