const have_no_inside = new Set(["area", "br", "col", "hr", "img", "input", "link", "meta", "source"]);
function escaped(s) {
  return s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll('"', "&quot;");
}
class PageNode {
  constructor(kind, name) {
    this.nodeType = kind;
    this.localName = name;
    this.data = "";
    this.attributes = null;
    this.styles = null;
    this.parentNode = this.firstChild = this.lastChild = this.previousSibling = this.nextSibling = null;
  }
  get childNodes() {
    const all = [];
    for (let n = this.firstChild; n; n = n.nextSibling) all.push(n);
    return all;
  }
  remove() {
    const p = this.parentNode;
    if (!p) return;
    if (this.previousSibling) this.previousSibling.nextSibling = this.nextSibling;
    else p.firstChild = this.nextSibling;
    if (this.nextSibling) this.nextSibling.previousSibling = this.previousSibling;
    else p.lastChild = this.previousSibling;
    this.parentNode = this.previousSibling = this.nextSibling = null;
  }
  put_in(p, next) {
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
  before(node) {
    if (this.parentNode && node !== this) node.put_in(this.parentNode, this);
  }
  append(node) {
    node.put_in(this, null);
  }
  replaceWith(node) {
    this.before(node);
    this.remove();
  }
  replaceChildren(node) {
    while (this.firstChild) this.firstChild.remove();
    this.append(node);
  }
  cloneNode() {
    const n = new PageNode(this.nodeType, this.localName);
    n.data = this.data;
    if (this.attributes) n.attributes = new Map(this.attributes);
    for (let c = this.firstChild; c; c = c.nextSibling) n.append(c.cloneNode());
    return n;
  }
  setAttribute(name, v) {
    (this.attributes ??= new Map()).set(name, String(v));
  }
  removeAttribute(name) {
    this.attributes?.delete(name);
  }
  get classList() {
    return {
      toggle: (name, is_on) => {
        const all = new Set((this.attributes?.get("class") ?? "").split(" ").filter(Boolean));
        if (is_on) all.add(name);
        else all.delete(name);
        this.setAttribute("class", [...all].join(" "));
      },
    };
  }
  get style() {
    return {
      setProperty: (name, v) => {
        (this.styles ??= new Map()).set(name, v);
        this.setAttribute("style", [...this.styles].map(([n, v]) => `${n}:${v}`).join(";"));
      },
    };
  }
  addEventListener() {}
  get outerHTML() {
    if (this.nodeType === 3) return this.data.replaceAll("&", "&amp;").replaceAll("<", "&lt;");
    if (this.nodeType === 8) return `<!--${this.data}-->`;
    let s = `<${this.localName}`;
    this.attributes?.forEach((v, name) => (s += v === "" ? ` ${name}` : ` ${name}="${escaped(v)}"`));
    s += ">";
    if (have_no_inside.has(this.localName)) return s;
    return `${s}${this.innerHTML}</${this.localName}>`;
  }
  get innerHTML() {
    let s = "";
    for (let n = this.firstChild; n; n = n.nextSibling) s += n.outerHTML;
    return s;
  }
}
function read_page(html) {
  const top = new PageNode(1, "template");
  let at = top;
  const plain = (s) => s.replaceAll("&quot;", '"').replaceAll("&lt;", "<").replaceAll("&amp;", "&");
  const tags = new RegExp('<!>|</[^>]*>|<([a-z0-9]+)((?:"[^"]*"|[^">])*)>|[^<]+', "g");
  for (const [all, name, given] of html.matchAll(tags)) {
    if (all === "<!>") at.append(new PageNode(8, null));
    else if (all.startsWith("</")) at = at.parentNode;
    else if (!name) {
      const n = new PageNode(3, null);
      n.data = plain(all);
      at.append(n);
    } else {
      const n = new PageNode(1, name);
      for (const [, k, , v] of given.matchAll(new RegExp('([^ =]+)(="([^"]*)")?', "g"))) n.setAttribute(k, plain(v ?? ""));
      at.append(n);
      if (!have_no_inside.has(name)) at = n;
    }
  }
  return top.firstChild;
}
