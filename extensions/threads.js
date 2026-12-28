// Threads: coding agents at work in T3 Code. Read, answer, start and steer them
// An unofficial client for T3 Code, not made by or connected to T3 Tools. The
// computer that this one runs on holds the connection and the sign-in.
const ME = "Threads";
const MINUTE = 60000;
// More of a conversation than this is kept until there's twice as much, in letters.
const KEPT = 22000;

let state = {
  cursor: "", threads: {}, machines: [], projects: [], problem: "", quiet: false,
  // The thread that is open: {id, cursor, items, head, earlier, error}.
  on: null,
  // What was typed and not sent yet, by thread.
  drafts: {},
  // What is on its way to T3 Code, by the id that keeps it from happening twice.
  sent: {},
  // How new threads were started last, by project.
  usual: {}, project: "", count: 0
};
let every = 5000;
// What shows: "list", "thread", "new", "model", "changes", "past" or "found".
let page = "list";
// One more thing that was asked for, which goes when something else is.
let extra = null;
// Groups of work that are folded out, what is chosen in a question, and the menu of a thread.
let unfolded = {}, picked = {}, menu = "", settled = false;
// The thread that we hear about, and when this was on the screen last.
let hears = "", seen = 0;
// What the agent asked for, that needs to know the models first.
let waiting = null;
let fresh = {access: "", plan: false, where: "folder", branch: "", model: null};

function get(path, tag, watch) {
  os({do: "web.request", url: `t3://${path}`, tag, ...(watch ? {watch: true} : {})});
}
function put(path, body, what) {
  const id = `${now().toString(36)}-${state.count++}-${Math.floor(Math.random() * 1e9).toString(36)}`;
  state.sent[id] = {path, body: {id, ...body}, what, at: now(), thread: body.thread || (state.on ? state.on.id : "")};
  carry(id);
  return id;
}
// Sending the same again is safe: T3 Code does it once.
function carry(id) {
  const s = state.sent[id];
  s.at = now(); s.error = "";
  const {thread, ...body} = s.body;
  os({do: "web.request", method: "PUT", url: `t3://${s.path}`, body: JSON.stringify(body), tag: `put ${id}`});
}
function tell(thread, verb, body, what) {
  return put(`threads/${encodeURIComponent(thread)}/${verb}`, {...body, thread}, what || verb);
}

function list() { get(state.cursor ? `threads?after=${encodeURIComponent(state.cursor)}` : "threads", "list", !!state.cursor || state.problem !== "") }
list();
function here() { return now() - seen < 45000 }

function open(id) {
  if (!state.on || state.on.id !== id) state.on = {id, cursor: "", items: [], head: null, earlier: false, error: ""};
  page = "thread"; extra = null; unfolded = {}; menu = ""; picked = {}; seen = now();
  follow();
  visit();
}
function follow() {
  hears = state.on.id;
  const o = state.on;
  get(`threads/${encodeURIComponent(o.id)}${o.cursor ? `?after=${encodeURIComponent(o.cursor)}` : ""}`, "thread", !!o.cursor);
}
function visit() {
  const t = state.threads[state.on.id];
  if (!t || !t.unread) return;
  delete t.unread;
  tell(t.id, "visit", {at: new Date(Math.max(now(), t.at + 1000)).toISOString()});
}

function tick() {
  if (now() - seen > 20000) seen = now();
  if (page === "thread" && state.on && hears !== state.on.id && !state.on.gone) follow();
  if (extra && extra.again && now() > extra.again) { extra.again = 0; get(extra.path, extra.tag) }
}

function event(e) {
  if (e.type === "open") {
    seen = e.name === ME ? now() : 0;
    if (e.name === ME && page === "thread" && state.on) { if (hears !== state.on.id) follow(); visit() }
  }
  if (e.type !== "web") return;
  const [what, of, more] = e.tag.split(" ");
  let answer = null;
  if (e.status === 200) try { answer = JSON.parse(e.body) } catch (_) { answer = null }
  const why = e.status === 0 ? e.error : String(e.body || "").slice(0, 400) || `T3 Code answered ${e.status}.`;
  if (what === "list") return heardList(e.status, answer, why);
  if (what === "thread") return heardThread(answer, e.status, why);
  if (what === "put") return heardPut(of, e.status, answer, why);
  if (what === "agent") return forAgent(of, more, answer, why);
  if (what === "branches") { if (of === state.project && answer) { fresh.branches = answer.branches; fresh.branch = fresh.branch || (answer.branches.find(b => b.current) || {name: ""}).name } return }
  if (what === "start") return begin(answer, why);
  if (!extra || extra.tag !== e.tag) return;
  if (answer) { extra.got = merged(extra, answer); extra.error = "" }
  else if (e.status === 503 || e.status === 504) { extra.error = why; extra.again = now() + 5000 }
  else extra.error = why;
}
function merged(x, answer) {
  // The next part of a long text.
  if (x.got && x.got.text && answer.text) return {text: answer.text, next: answer.next, part: (x.got.part || 1) + 1};
  if (x.file) return {changes: x.got.changes.map(c => ({...c, files: c.files.map(f => found(answer, x.file, c.title) && f.path === x.file ? found(answer, x.file, c.title) : {...f, diff: f.path === x.file ? f.diff : undefined})}))};
  return answer;
}
function found(answer, path, title) {
  const c = answer.changes.find(c => c.title === title);
  return c && c.files.find(f => f.path === path);
}

// ---- The list

function heardList(status, a, why) {
  if (!a) {
    state.problem = status === 424 ? "pair" : why;
    state.cursor = "";
    list();
    return;
  }
  // After going back in history, this isn't what we have.
  if (!a.all && a.from !== state.cursor) { state.cursor = ""; return list() }
  const old = state.threads, first = a.all;
  if (a.all) state.threads = {};
  const news = [];
  for (const t of a.threads) {
    const was = old[t.id];
    if (!first && t.state === "asks" && (!was || was.state !== "asks")) news.push([t, "needs an answer from you"]);
    else if (!first && t.unread && was && !was.unread) news.push([t, t.state === "failed" ? "ran into a problem" : t.state === "plan" ? "has a plan for you" : "is done"]);
    state.threads[t.id] = t;
  }
  for (const id of a.gone) delete state.threads[id];
  if (a.about) { state.machines = a.about.machines; state.projects = a.about.projects }
  state.cursor = a.cursor;
  state.problem = "";
  // What is on the screen speaks for itself.
  const say = news.filter(([t]) => !here() || page === "thread" && state.on && state.on.id !== t.id);
  if (say.length && !state.quiet) {
    const [t, what] = say[0];
    os({do: "notice", text: `"${t.title.slice(0, 90)}" ${what}${say.length > 1 ? `, and ${say.length - 1} more` : ""}.`});
  }
  if (state.on && page === "thread" && here()) visit();
  list();
}

// ---- A conversation

function heardThread(a, status, why) {
  const o = state.on;
  if (!o || (a && a.id !== o.id)) return;
  hears = "";
  if (!a) {
    o.error = status === 404 ? "This thread isn't there any more." : why;
    if (status === 404) o.gone = true;
    // The next tick tries again.
    return;
  }
  if (!a.all && a.from !== o.cursor) { o.cursor = ""; return follow() }
  o.error = "";
  if (a.all) { o.items = a.items; o.earlier = !!a.earlier }
  else {
    const drop = new Set(a.gone);
    if (drop.size) o.items = o.items.filter(i => !drop.has(i.id));
    for (const i of a.items) apply(o.items, i);
  }
  if (a.head) o.head = a.head;
  o.cursor = a.cursor;
  // What arrived by itself doesn't have to be shown as being on its way.
  for (const id of Object.keys(state.sent)) if (state.sent[id].done) delete state.sent[id];
  trim(o);
  if (page === "thread" && here()) follow();
}
function apply(items, i) {
  const at = items.findIndex(x => x.id === i.id);
  const {add, after, ...rest} = i;
  if (at < 0) {
    if (rest.k === undefined) return;
    const before = after ? items.findIndex(x => x.id === after) : -1;
    // It stands after something that was too old to keep, so it's old too.
    if (after && before < 0 && items.length) return;
    return items.splice(before + 1, 0, rest);
  }
  const old = items[at];
  if (rest.k !== undefined) items[at] = {...rest, text: rest.text !== undefined ? rest.text : old.text};
  else if (rest.text !== undefined) old.text = rest.text;
  if (add !== undefined) items[at].text = (items[at].text || "") + add;
}
function weight(i) { return 160 + (i.text ? i.text.length : 0) + (i.k === "ask" || i.k === "todo" ? 1200 : 0) }
function trim(o) {
  let all = 0;
  for (const i of o.items) all += weight(i);
  if (all < 2 * KEPT) return;
  let from = 0;
  while (all > KEPT && from < o.items.length - 1) all -= weight(o.items[from++]);
  o.items = o.items.slice(from);
  o.earlier = true;
}

// ---- What we ask T3 Code to do

function heardPut(id, status, a, why) {
  const s = state.sent[id];
  if (!s) return;
  if (!a) {
    if (s.what === "visit") { delete state.sent[id]; return }
    s.error = status === 422 || status === 400 || status === 404 || status === 409 ? why : `It didn't get there: ${why}`;
    return s.asked ? {error: s.error} : undefined;
  }
  // A message stays until the conversation shows it, which can be before this answer.
  const o = state.on && state.on.id === s.thread && !state.on.items.some(i => i.sent === id) ? state.on : null;
  if (s.what === "send" && o) s.done = true; else delete state.sent[id];
  if (s.what === "start") {
    delete state.drafts.new;
    if (!s.asked) open(a.thread);
  }
  if (["settle", "archive"].includes(s.what) && !s.asked && state.on && state.on.id === s.thread) back();
  return s.asked ? {done: true, thread: a.thread} : undefined;
}
function send(how) {
  const o = state.on, text = (state.drafts[o.id] || "").trim();
  if (!text) return;
  tell(o.id, "send", {text, how}, "send");
  delete state.drafts[o.id];
}
function back() { page = "list"; extra = null; state.on = null; hears = ""; menu = "" }

// Everything that is pressed also keeps what was typed so far.
function act(f) {
  return form => {
    seen = now();
    if (form && form.text !== undefined) {
      const key = page === "new" ? "new" : state.on ? state.on.id : "";
      if (form.text.trim()) state.drafts[key] = form.text; else delete state.drafts[key];
      const keys = Object.keys(state.drafts);
      if (keys.length > 6) delete state.drafts[keys[0]];
    }
    f(form || {});
  };
}
function more(tag, path, what) { extra = {tag: `${tag} ${state.count++}`, path, ...what}; get(path, extra.tag) }

// ---- Looks

const text = (text, o) => ({type: "text", text: String(text), ...o});
const muted = (s, o) => text(s, {size: 13, color: "muted", ...o});
const col = (children, o) => ({type: "box", gap: 12, ...o, children});
const row = (children, o) => ({type: "box", flow: "row", gap: 10, align: "center", ...o, children});
const icon = (name, color, size) => ({type: "icon", name, size: size || 16, color: color || "muted"});
const button = (label, f, primary) => ({type: "button", label, primary: !!primary, action: act(f)});
const chip = (label, on, f, sign) => row([sign && icon(sign, on ? "accent" : "muted", 14), text(label, {size: 13, lines: 1})], {gap: 6, pad: [7, 12], radius: 999, width: "fit", fill: on ? "accent/25" : "control", action: act(f)});
const chips = all => ({type: "box", flow: "wrap", gap: 8, children: all});
const card = (children, o) => col(children, {pad: 16, radius: 16, fill: "card", border: "edge", ...o});
const head = (title, about, side) => row([col([text(title, {size: 28}), about && muted(about)], {gap: 2, width: "fill"}), side]);

const plural = (n, thing) => `${n} ${thing}${n === 1 ? "" : "s"}`;
function ago(t) {
  const m = Math.max(0, Math.floor((now() - t) / MINUTE));
  if (m < 1) return "now";
  if (m < 60) return `${m} min`;
  if (m < 48 * 60) return `${Math.floor(m / 60)} h`;
  return `${Math.floor(m / 1440)} days`;
}
// A long text in pieces that fit in one text each.
function pieces(s, look) {
  const out = [];
  let rest = s;
  while (rest.length > 900) {
    let cut = rest.lastIndexOf("\n", 900);
    if (cut < 300) cut = 900;
    out.push(rest.slice(0, cut));
    rest = rest.slice(rest[cut] === "\n" ? cut + 1 : cut);
  }
  out.push(rest);
  return out.filter(p => p).map(p => text(p, look));
}
const mark = {
  asks: ["circle-help", "warn"], works: ["refresh-cw", "blue"], failed: ["circle-alert", "bad"],
  plan: ["list", "blue"], idle: ["circle-check", "muted"]
};
function under(t) {
  if (t.state === "asks") return (t.asks || "").includes("input") ? "Has a question for you" : "Needs your approval";
  if (t.state === "works") return "Working";
  if (t.state === "failed") return t.error || "Ran into a problem";
  if (t.state === "plan") return "Has a plan for you";
  return t.said || "";
}
function project(id) { return state.projects.find(p => p.id === id) }
function threadRow(t, named) {
  const [sign, color] = mark[t.state] || mark.idle, p = named && project(t.project);
  const about = [p && p.title, under(t)].filter(x => x).join(": ");
  return row([
    icon(sign, t.unread && t.state === "idle" ? "good" : color, 18),
    col([
      text(t.title || "Untitled", {bold: !!t.unread || t.state === "asks", lines: 1}),
      about && muted(about, {lines: 1, color: t.state === "asks" ? "warn" : t.state === "failed" ? "bad" : "muted"})
    ], {gap: 1, width: "fill"}),
    t.pinned && icon("pin", "muted", 14),
    muted(ago(t.at))
  ], {pad: [10, 12], radius: 10, action: act(() => open(t.id))});
}
function rows(all, named) { return col(all.map(t => threadRow(t, named)), {gap: 0, pad: [4, 4], radius: 16, fill: "card", border: "edge"}) }
function section(title, all, side, named) {
  return all.length > 0 && col([row([text(title, {size: 18, bold: true, width: "fill"}), side]), rows(all, named)], {gap: 8, pad: [12, 0, 0, 0]});
}

function failed() {
  // What went wrong with something that has no place of its own to say it.
  return Object.keys(state.sent).filter(id => state.sent[id].error && !["send", "start"].includes(state.sent[id].what)).slice(-3).map(id => row([
    icon("triangle-alert", "warn"), text(state.sent[id].error, {width: "fill"}),
    button("Try again", () => carry(id)), button("Leave it", () => { delete state.sent[id] })
  ], {pad: 12, radius: 12, border: "warn"}));
}

function pairing() {
  const step = (n, title, about) => row([text(String(n), {bold: true, size: 13, pad: [4, 10], radius: 999, fill: "control"}), col([text(title), about && text(about, {mono: true, color: "muted"})], {gap: 2, width: "fill"})], {align: "start"});
  return [
    head("Threads", "Your coding agents in T3 Code, on this computer."),
    card([
      text("Connect it once, as you would a phone", {size: 18, bold: true}),
      step(1, "On the computer that runs T3 Code, make a pairing link in its settings, or type:", "t3 pair"),
      step(2, "On the computer that this system runs on, type:", "./os connect t3 <the link>"),
      muted("This page notices by itself. The link works once, and the sign-in stays outside of this system.")
    ], {gap: 14}),
    muted("An unofficial client for T3 Code, not made by or connected to T3 Tools.")
  ];
}

function listPage() {
  if (state.problem === "pair") return pairing();
  const all = Object.values(state.threads).sort((a, b) => b.at - a.at);
  const asleep = t => t.snoozed && t.snoozed > now() && t.state !== "asks";
  const active = all.filter(t => !t.settled && !asleep(t));
  const needs = active.filter(t => t.state === "asks" || t.state === "plan" || (t.unread && t.state !== "works"));
  const works = active.filter(t => t.state === "works" && !needs.includes(t));
  const pins = active.filter(t => t.pinned && !needs.includes(t) && !works.includes(t));
  const others = active.filter(t => !needs.includes(t) && !works.includes(t) && !pins.includes(t));
  const groups = [];
  for (const t of others) {
    const g = groups.find(g => g.id === t.project);
    if (g) g.all.push(t); else groups.push({id: t.project, all: [t]});
  }
  const away = state.machines.filter(m => !m.there);
  const name = id => { const p = project(id); return p ? p.title + (state.machines.length > 1 ? ` on ${p.machine}` : "") : "Other threads" };
  const done = all.filter(t => t.settled || asleep(t));
  return [
    head("Threads", state.cursor ? [needs.length && `${needs.length} for you`, works.length && `${works.length} working`].filter(x => x).join(", ") || "Nothing needs you" : "Connecting to T3 Code", button("New thread", () => compose(""), true)),
    ...away.map(m => row([icon("wifi", "warn"), text(`${m.name} isn't reachable: ${m.why}. This is how it was.`, {color: "warn", width: "fill"})])),
    state.problem && row([icon("wifi", "warn"), text(`T3 Code can't be asked now: ${state.problem}`, {color: "warn", width: "fill"})]),
    ...failed(),
    row([{type: "input", name: "words", placeholder: "Search all conversations", width: "fill"}, button("Search", f => { if (f.words.trim()) search(f.words.trim()) })]),
    section("For you", needs, null, true), section("Working", works, null, true), section("Pinned", pins, null, true),
    ...groups.slice(0, 20).map(g => section(name(g.id), g.all, project(g.id) && button("New", () => compose(g.id)))),
    state.cursor !== "" && active.length === 0 && muted("No open threads. Start one, and an agent gets to work."),
    done.length > 0 && row([button(settled ? "Hide settled" : `Settled and snoozed (${done.length})`, () => { settled = !settled }), button(state.quiet ? "Tell me when a thread needs me" : "Don't tell me about threads", () => { state.quiet = !state.quiet })], {pad: [12, 0, 0, 0]}),
    settled && done.length > 0 && rows(done, true)
  ];
}

function search(words) { page = "found"; more("search", `search?q=${encodeURIComponent(words)}`, {words}) }
function foundPage() {
  const x = extra || {}, low = (x.words || "").toLowerCase();
  const titled = Object.values(state.threads).filter(t => t.title.toLowerCase().includes(low));
  const others = ((x.got && x.got.found) || []).filter(f => !titled.some(t => t.id === f.id));
  return [
    head("Found", `"${x.words}"`, button("Back", () => { page = "list"; extra = null })),
    titled.length > 0 && rows(titled, true),
    ...others.map(f => row([icon("message-circle"), col([text(f.title || "Untitled", {lines: 1}), muted(f.text, {lines: 2})], {gap: 2, width: "fill"}), f.at && muted(ago(f.at))], {pad: 14, radius: 14, fill: "card", border: "edge", action: act(() => open(f.id))})),
    x.error ? text(x.error, {color: "bad"}) : !x.got ? muted("Searching.") : titled.length + others.length === 0 && muted("Nothing found.")
  ];
}

// ---- One thread

const VERBS = {
  ran: ["Ran", "command", "terminal", "Running"], edited: ["Edited", "file", "pencil", "Editing"], created: ["Created", "file", "plus", "Creating"], deleted: ["Deleted", "file", "trash-2", "Deleting"],
  moved: ["Moved", "file", "folder", "Moving"], searched: ["Searched", "time", "search", "Searching for"], "looked up": ["Looked up", "page", "globe", "Looking up"], used: ["Used", "tool", "wrench", "Using"], delegated: ["Delegated", "task", "users", "Delegating"]
};
function summary(all) {
  const count = {};
  for (const i of all) if (i.k === "did") count[i.what] = (count[i.what] || 0) + 1;
  const parts = Object.keys(count).map((w, n) => { const [verb, thing] = VERBS[w] || VERBS.used; return `${n ? verb.toLowerCase() : verb} ${plural(count[w], thing)}` });
  return parts.join(", ") || "Thought about it";
}
// What an agent did between two messages is one line, until someone wants to see it.
function grouped(items) {
  const out = [];
  for (const i of items) {
    const work = i.k === "did" || i.k === "thought";
    const last = out[out.length - 1];
    if (work && last && last.work) last.work.push(i);
    else out.push(work ? {id: i.id, work: [i]} : {id: i.id, item: i});
  }
  return out;
}
function output(i) {
  if (!extra || extra.item !== i.id) return false;
  const g = extra.got;
  if (!g) return muted(extra.error || "Getting it.");
  const kind = ["edited", "created", "deleted"].includes(i.what) ? "diff" : "";
  return col([
    g.text ? code(g.text, kind) : muted("It said nothing."),
    g.next !== undefined && button("Go on reading", () => { const {item, path, got} = extra; const to = path.split("?")[0]; more("item", `${to}?from=${got.next}`, {item, got}) })
  ], {gap: 8});
}
// Marks in what is shown can't end the block that it's in.
function code(s, kind) {
  return {type: "markdown", text: `\`\`\`${kind}\n${s.replaceAll("```", "'''").slice(0, 26000)}\n\`\`\``};
}
function look(i) {
  const id = state.on.id;
  if (extra && extra.item === i.id) { extra = null; return }
  more("item", `threads/${encodeURIComponent(id)}/items/${i.id}`, {item: i.id});
}
function did(i) {
  if (i.k === "thought") return muted((i.text || "").trim(), {pad: [4, 8]});
  const [past, , sign, going] = VERBS[i.what] || VERBS.used, runs = i.state === "runs" || i.state === "waits";
  const color = i.state === "failed" ? "bad" : i.state === "runs" ? "blue" : "muted";
  const about = i.detail && i.detail !== i.name && i.what !== "ran" ? i.detail : "";
  return col([
    row([
      icon(i.state === "failed" ? "circle-alert" : sign, color, 14),
      text(`${runs ? going : past} ${i.name}`, {size: 13, lines: 1, width: "fill"}),
      about && muted(about, {lines: 1, width: "fill"}),
      i.plus !== undefined && muted(`+${i.plus} -${i.minus}`),
      i.state === "waits" && muted("waiting", {color: "warn"}), i.state === "stopped" && muted("stopped"),
      i.thread && icon("chevron-right", "muted", 14)
    ], {pad: [6, 8], radius: 8, gap: 8, action: act(() => i.thread ? open(i.thread) : look(i))}),
    output(i)
  ], {gap: 4});
}
function work(g, last, busy) {
  const open = unfolded[g.id], runs = g.work.filter(i => i.state === "runs" || i.state === "waits");
  const live = last && busy ? g.work.slice(-1) : runs;
  return col([
    row([icon(open ? "chevron-down" : "chevron-right", "muted", 14), muted(summary(g.work), {width: "fill"}), g.work.some(i => i.state === "failed") && icon("circle-alert", "muted", 14)],
      {pad: [6, 8], radius: 8, gap: 8, action: act(() => { if (open) delete unfolded[g.id]; else unfolded[g.id] = true })}),
    ...(open ? g.work.slice(-80) : live).map(did)
  ], {gap: 0});
}
function bubble(children) { return row([col(children, {gap: 6, pad: [10, 14], radius: 16, fill: "control", x: "end", max: 640})], {justify: "end"}) }

function answer(i, body) { tell(state.on.id, "answer", {item: i.id, ...body}); picked = {} }
function sending(i) { return Object.values(state.sent).some(s => s.what === "answer" && s.body.item === i.id && !s.error) }
function ask(i) {
  if (!i.open) {
    const said = (i.answers || []).join(", ");
    return row([icon("circle-help", "muted", 14), muted(i.ask === "approval" ? "It asked for approval, and got an answer." : `It asked: ${i.questions.map(q => q.question).join(" ")}${said ? ` The answer: ${said}` : ""}`, {width: "fill"})], {gap: 8, pad: [0, 8]});
  }
  if (sending(i)) return card([muted("Sending your answer.")]);
  if (i.ask === "approval") return card([
    row([icon("shield", "warn", 18), text("It needs your approval", {bold: true, width: "fill"})]),
    i.why && text(i.why), i.text && code(i.text, ""),
    ...i.options.filter(o => o.warning).map(o => muted(`${o.label}: ${o.warning}`)),
    chips((i.options.length ? i.options : [{decision: "accept", label: "Allow"}, {decision: "decline", label: "Refuse"}]).map(o => button(o.label, () => answer(i, {decision: o.decision}), o.decision === "accept")))
  ], {border: "warn"});
  const chosen = (q, n) => picked[`${i.id} ${n}`] || [];
  const choose = (q, n, v) => {
    const all = chosen(q, n), key = `${i.id} ${n}`;
    picked[key] = all.includes(v) ? all.filter(x => x !== v) : q.many ? [...all, v] : [v];
  };
  const done = form => {
    const answers = {};
    i.questions.forEach((q, n) => {
      const own = (form[`own${n}`] || "").trim(), all = chosen(q, n);
      if (q.many) answers[q.id] = own ? [...all, own] : all;
      else if (own || all.length) answers[q.id] = own || all[0];
    });
    if (i.questions.every(q => answers[q.id] !== undefined && answers[q.id].length > 0)) answer(i, {answers});
    else picked.missing = true;
  };
  return card([
    ...i.questions.map((q, n) => col([
      row([icon("circle-help", "warn", 18), text(q.question || q.title, {bold: true, width: "fill"})], {align: "start"}),
      ...q.options.map(o => {
        const on = chosen(q, n).includes(o.value);
        return row([icon(on ? "circle-check" : "chevron-right", on ? "good" : "muted"), col([text(o.label), o.about && muted(o.about)], {gap: 1, width: "fill"})],
          {pad: [8, 12], radius: 10, border: on ? "good" : "edge", action: act(() => choose(q, n, o.value))});
      }),
      (q.own || !q.options.length) && {type: "input", name: `own${n}`, placeholder: q.options.length ? "Or in your own words" : "Your answer"}
    ], {gap: 8})),
    picked.missing && text("Answer all of it first.", {color: "warn"}),
    row([button("Answer", done, true)])
  ], {border: "warn"});
}

function shown(i) {
  if (i.k === "user") return bubble([
    i.by === "agent" && muted("From another agent"),
    ...pieces(i.text || "", {}), i.more && muted("And more, in T3 Code."),
    i.files && muted(`With ${i.files.join(", ")}`),
    i.waits && row([muted("Waits for its turn", {width: "fill"}), button("Now", () => tell(state.on.id, "hurry", {item: i.id})), button("Don't send", () => tell(state.on.id, "unqueue", {item: i.id}))])
  ]);
  if (i.k === "says") return col([
    {type: "markdown", text: i.text || ""},
    i.more && !i.live && (output(i) || row([button("Show all of it", () => look(i))]))
  ], {gap: 10});
  if (i.k === "plan") return card([
    row([icon("list", "blue", 18), text("The plan", {bold: true, width: "fill"})]), {type: "markdown", text: i.text || ""},
    i.more && (output(i) || row([button("Show all of it", () => look(i))]))
  ]);
  if (i.k === "todo") return card(i.steps.map(s => row([
    icon(s.state === "done" ? "circle-check" : s.state === "runs" ? "refresh-cw" : "square", s.state === "done" ? "good" : s.state === "runs" ? "blue" : "muted", 14),
    text(s.text, {size: 13, width: "fill", ...(s.state === "done" ? {color: "muted"} : {})})
  ], {gap: 8, align: "start"})), {gap: 6});
  if (i.k === "ask") return ask(i);
  if (i.k === "changed") return row([
    icon("file-text", "muted", 16), text(`Changed ${plural(i.count, "file")}`, {size: 13}), text(`+${i.plus}`, {size: 13, color: "good"}), text(`-${i.minus}`, {size: 13, color: "bad"}),
    muted(i.files.map(f => f.split("/").pop()).join(", "), {lines: 1, width: "fill"}), icon("chevron-right", "muted", 14)
  ], {pad: [8, 12], radius: 10, border: "edge", action: act(() => changes(i.id))});
  if (i.k === "error") return row([icon("circle-alert", "bad"), text(i.text || "Something went wrong.", {color: "bad", width: "fill"})], {align: "start"});
  return muted(i.text || "", {align: "center", ...(i.open ? {color: "warn"} : {})});
}

function took(ms) { const m = Math.floor(ms / MINUTE); return m < 1 ? "" : m < 60 ? ` for ${m} min` : ` for ${Math.floor(m / 60)} h ${m % 60} min` }
const ACCESS = [["approval-required", "Ask first"], ["auto-accept-edits", "Edit freely"], ["auto", "Automatic"], ["full-access", "Full access"]];
const access = a => (ACCESS.find(x => x[0] === a) || ["", a || "Access"])[1];

function outgoing(id) {
  return Object.keys(state.sent).filter(k => state.sent[k].what === "send" && state.sent[k].thread === id).map(k => {
    const s = state.sent[k], lost = s.error || !s.done && now() - s.at > 2 * MINUTE;
    return bubble([
      ...pieces(s.body.text, {color: lost ? undefined : "muted"}),
      lost ? col([text(s.error || "There was no answer to this.", {size: 13, color: "bad"}), row([button("Try again", () => carry(k)), button("Take it back", () => { state.drafts[id] = s.body.text; delete state.sent[k] })])], {gap: 6}) : muted("Sending")
    ]);
  });
}

function threadPage() {
  const o = state.on, h = o.head, t = state.threads[o.id] || {}, busy = !!(h && h.run);
  const groups = grouped(o.items), title = (h && h.title) || t.title || "Thread";
  const p = project((h && h.project) || t.project);
  const inside = [p && p.title, h && h.branch].filter(x => x).join(", ");
  return {type: "box", follow: o.id, max: 860, gap: 16, children: [
    row([button("All threads", back), col([text(title, {bold: true, lines: 1}), inside && muted(inside, {lines: 1})], {gap: 0, width: "fill"})]),
    o.earlier && o.items.length > 0 && row([button("What came before", () => { page = "past"; more("past", `threads/${encodeURIComponent(o.id)}/before/${o.items[0].id}`, {}) })], {justify: "center"}),
    !h && !o.error && muted("Getting the conversation."),
    ...groups.map((g, n) => g.work ? work(g, n === groups.length - 1, busy) : shown(g.item)),
    ...outgoing(o.id),
    o.error && row([icon("wifi", "warn"), text(o.error, {color: "warn", width: "fill"})]),
    ...failed(),
    h && !o.gone && composer(o, h, t, title, inside, busy)
  ]};
}
function composer(o, h, t, title, inside, busy) {
  const id = o.id, asks = o.items.some(i => i.k === "ask" && i.open);
  const flip = name => () => { menu = menu === name ? "" : name };
  return col([
    // Its title is far up by now.
    row([
      busy && icon("refresh-cw", "blue", 14), text(title, {size: 13, bold: true, lines: 1, width: "fill"}),
      busy && muted(asks ? "Waits for you" : `Working${took(now() - h.run.since)}`), busy && button("Stop", () => tell(id, "stop", {}))
    ], {gap: 8}),
    {type: "input", name: "text", lines: 4, send: true, width: "fill", value: state.drafts[id] || "", placeholder: busy ? "Say something while it works" : "What should it do next?"},
    row([
      button("Send", () => send("auto"), true), busy && button("Queue", () => send("queue")),
      row([chip("Threads", false, back, "chevron-left"), chip("Changes", false, () => changes(""), "file-text"), chip("More", menu === "more", flip("more"), "ellipsis")], {gap: 8, width: "fill", justify: "end"})
    ]),
    menu === "more" && card([
      muted([title, inside, h.folder].filter(x => x).join("\n")),
      chips([
        chip(name(h.model), false, () => { page = "model"; models(p => p) }, "cpu"), chip(access(h.access), menu === "access", flip("access"), "shield"),
        chip(h.plan ? "Plans first" : "Doesn't plan first", h.plan, () => { tell(id, "plan", {on: !h.plan}); h.plan = !h.plan }, "list"),
        chip(h.pinned ? "Unpin" : "Pin", false, () => tell(id, h.pinned ? "unpin" : "pin", {}), "pin"),
        chip(h.settled ? "Reopen" : "Settle", false, () => tell(id, h.settled ? "unsettle" : "settle", {}), "circle-check"),
        chip("Snooze a day", false, () => { tell(id, "snooze", {until: new Date(now() + 1440 * MINUTE).toISOString()}); back() }, "moon"),
        chip("Mark unread", false, () => { tell(id, "mark-unread", {}); back() }, "mail"),
        chip("Archive", false, () => tell(id, "archive", {}), "archive")
      ]),
      row([{type: "input", name: "title", placeholder: title, width: "fill"}, button("Rename", f => { if (f.title.trim()) { tell(id, "rename", {title: f.title.trim()}); menu = "" } })])
    ]),
    menu === "access" && card([muted("What it may do without asking you"), chips(ACCESS.map(([a, label]) => chip(label, a === h.access, () => { tell(id, "access", {access: a}); h.access = a; menu = "more" })))]),
  ], {gap: 10, pad: [8, 0, 0, 0]});
}
function name(m) { return !m || !m.model ? "Model" : [m.model, ...(m.options || []).filter(o => typeof o.value === "string").map(o => o.value)].join(", ") }

function pastPage() {
  const x = extra || {}, items = (x.got && x.got.items) || [];
  const id = state.on.id;
  return {type: "box", max: 860, gap: 16, children: [
    head("Before that", state.on.head && state.on.head.title, button("Back to now", () => { page = "thread"; extra = null })),
    x.got && x.got.earlier && items.length > 0 && row([button("Further back", () => more("past", `threads/${encodeURIComponent(id)}/before/${items[0].id}`, {}))], {justify: "center"}),
    !x.got && muted(x.error || "Getting it."),
    // Only looking: what is folded out takes the one place that this page has.
    ...grouped(items).map(g => g.work ? muted(summary(g.work), {pad: [0, 8]}) : shown(g.item.k === "changed" ? {k: "note", text: `Changed ${plural(g.item.count, "file")}, +${g.item.plus} -${g.item.minus}`} : {...g.item, more: false}))
  ]};
}

function changes(item) { page = "changes"; more("changes", `threads/${encodeURIComponent(state.on.id)}/changes${item ? `?item=${item}` : ""}`, {item}) }
function changesPage() {
  const x = extra || {}, all = (x.got && x.got.changes) || [], id = state.on.id;
  const only = path => {
    const q = [x.item && `item=${x.item}`, `file=${encodeURIComponent(path)}`].filter(p => p).join("&");
    more("changes", `threads/${encodeURIComponent(id)}/changes?${q}`, {item: x.item, got: x.got, file: path});
  };
  return [
    head("Changes", state.on.head && state.on.head.title, button("Back", () => { page = "thread"; extra = null })),
    !x.got && muted(x.error || "Comparing the files."),
    x.got && x.error && text(x.error, {color: "bad"}),
    x.got && all.every(c => c.files.length === 0) && muted("Nothing has changed."),
    ...all.filter(c => c.files.length).map(c => col([
      row([text(c.title, {size: 18, bold: true, width: "fill"}), muted(`${plural(c.files.length + (c.more || 0), "file")}${c.cut ? ", and more than T3 Code shows" : ""}`)]),
      ...c.files.map(f => {
        const open = f.diff !== undefined && unfolded[`${c.title} ${f.path}`] !== false;
        return card([
          row([icon(open ? "chevron-down" : "chevron-right", "muted", 14), text(f.path, {size: 13, mono: true, width: "fill"}), f.how && muted(f.how), text(`+${f.plus}`, {size: 13, color: "good"}), text(`-${f.minus}`, {size: 13, color: "bad"})],
            {gap: 8, action: act(() => { if (f.diff === undefined) { unfolded[`${c.title} ${f.path}`] = true; only(f.path) } else unfolded[`${c.title} ${f.path}`] = !open })}),
          open && f.diff && code(f.diff, "diff"), open && !f.diff && muted("Nothing in it to show."), open && f.cut && muted("The rest of this file is too long for here.")
        ], {pad: 12, gap: 8});
      })
    ], {gap: 10}))
  ];
}

// ---- New threads, and which model

// The computer that a project is on.
function machine(id) { const p = project(id); return p ? p.machine : (state.machines[0] || {name: ""}).name }
function models() { more("agents", `agents?on=${encodeURIComponent(machine(page === "model" ? state.on.head.project : state.project))}`, {}) }
function compose(id) {
  state.project = id || (project(state.project) ? state.project : (state.projects[0] || {id: ""}).id);
  page = "new"; state.on = null; hears = "";
  const u = state.usual[state.project] || state.usual.any || {};
  fresh = {access: u.access || "", plan: false, where: u.where || "folder", branch: "", model: u.model || null, branches: null};
  models();
  if (fresh.where === "worktree") branches();
}
function branches() { get(`branches?project=${encodeURIComponent(state.project)}`, `branches ${state.project}`) }
function usualModel(got) {
  const all = got.agents.filter(a => a.models.length);
  if (got.model && all.some(a => a.instance === got.model.instance)) return got.model;
  const a = all[0];
  if (!a) return null;
  const m = a.models.find(m => m.usual) || a.models[0];
  return {instance: a.instance, model: m.model, options: []};
}
function picker(got, now, choose) {
  const agent = got.agents.find(a => a.instance === now.instance) || got.agents[0];
  if (!agent) return [muted("No agent is ready on that computer. Sign in to one in T3 Code.")];
  const model = agent.models.find(m => m.model === now.model);
  const value = o => { const v = (now.options || []).find(x => x.id === o.id); return v ? v.value : o.usual };
  return [
    col([muted("Agent"), chips(got.agents.map(a => chip(a.name, a === agent, () => { const m = a.models.find(m => m.usual) || a.models[0]; if (m) choose({instance: a.instance, model: m.model, options: []}) })))], {gap: 6}),
    col([muted("Model"), chips(agent.models.map(m => chip(m.name, m === model, () => choose({instance: agent.instance, model: m.model, options: []}))))], {gap: 6}),
    ...((model && model.options) || []).filter(o => o.choices.length > 1).map(o => col([muted(o.label), chips(o.choices.map(c => chip(c.label, c.id === value(o), () => choose({...now, options: [...(now.options || []).filter(x => x.id !== o.id), {id: o.id, value: c.id}]}))))], {gap: 6}))
  ];
}
function modelPage() {
  const h = state.on.head;
  return [
    head("Model", h.title, button("Done", () => { page = "thread"; extra = null })),
    extra && extra.got ? card(picker(extra.got, h.model || {}, m => { tell(state.on.id, "model", {model: m}); h.model = m })) : muted((extra && extra.error) || "Asking which there are."),
    ...failed(), muted("The next message goes to this one.")
  ];
}
function start() {
  const words = (state.drafts.new || "").trim(), got = extra && extra.got;
  const model = fresh.model || (got && usualModel(got));
  if (!words || !model || !state.project) return;
  const body = {project: state.project, text: words, model, access: fresh.access || (got && got.access) || "approval-required", plan: fresh.plan, where: fresh.where};
  if (fresh.where === "worktree" && fresh.branch) body.branch = fresh.branch;
  state.usual[state.project] = state.usual.any = {model, access: body.access, where: body.where};
  put("threads", body, "start");
}
function newPage() {
  const got = extra && extra.got, model = fresh.model || (got && got.agents && usualModel(got));
  const going = Object.keys(state.sent).filter(id => state.sent[id].what === "start" && !state.sent[id].asked).pop();
  const s = going && state.sent[going], many = state.projects.length > 1;
  const may = fresh.access || (got && got.access) || "approval-required";
  return {type: "box", max: 860, gap: 16, children: [
    head("New thread", many ? "" : (state.projects[0] || {title: ""}).title, button("Cancel", back)),
    state.projects.length === 0 && muted("T3 Code has no projects yet. Add one there first."),
    many && col([muted("Project"), chips(state.projects.slice(0, 40).map(p => chip(state.machines.length > 1 ? `${p.title} on ${p.machine}` : p.title, p.id === state.project, () => compose(p.id))))], {gap: 6}),
    s && s.error && row([icon("circle-alert", "bad"), text(s.error, {color: "bad", width: "fill"}), button("Try again", () => carry(going)), button("Change it", () => { delete state.sent[going] })]),
    s && !s.error ? muted("Starting it.") : col([
      {type: "input", name: "text", lines: 8, send: true, width: "fill", value: state.drafts.new || "", placeholder: "What should be done?"},
      row([button("Start", start, true), !got && muted((extra && extra.error) || "Asking which models there are.")])
    ]),
    got && got.agents && card([
      ...picker(got, model || {}, m => { fresh.model = m }),
      col([muted("What it may do without asking you"), chips(ACCESS.map(([a, label]) => chip(label, a === may, () => { fresh.access = a })))], {gap: 6}),
      col([muted("Where it works"), chips([
        chip("In the project's folder", fresh.where === "folder", () => { fresh.where = "folder" }, "folder"),
        chip("In a copy of its own", fresh.where === "worktree", () => { fresh.where = "worktree"; branches() }, "copy"),
        chip("Make a plan first", fresh.plan, () => { fresh.plan = !fresh.plan }, "list")
      ])], {gap: 6}),
      fresh.where === "worktree" && fresh.branches && fresh.branches.length > 0 && col([muted("Starting from branch"), chips(fresh.branches.slice(0, 24).map(b => chip(b.name, b.name === fresh.branch, () => { fresh.branch = b.name })))], {gap: 6})
    ], {gap: 14})
  ]};
}

function view() {
  if (page === "list" || (!state.on && ["thread", "past", "changes", "model"].includes(page))) return listPage();
  if (page === "new") return newPage();
  if (page === "found") return foundPage();
  if (page === "past") return pastPage();
  if (page === "changes") return changesPage();
  if (page === "model" && state.on.head) return modelPage();
  return threadPage();
}

// ---- What the agent and other apps can ask

const brief = t => ({id: t.id, title: t.title, project: (project(t.project) || {title: ""}).title, state: t.state, ...(t.asks ? {asks: t.asks} : {}), last: new Date(t.at).toISOString(), ...(t.said ? {said: t.said} : {}), ...(t.unread ? {unread: true} : {}), ...(t.settled ? {settled: true} : {})});
function asked(id) { state.sent[id].asked = true }
function which(w) {
  const t = state.threads[w.id];
  if (!t) throw new Error("there's no such thread: take an id from `threads`");
  return t.id;
}
function forAgent(what, id, a, why) {
  if (!a) return {error: why};
  if (what === "find") return a;
  let room = 14000;
  const items = [];
  for (const i of a.items.slice().reverse()) {
    const {id, k, ...rest} = i, body = {...rest, ...(rest.text ? {text: rest.text.slice(0, 5000)} : {})};
    const line = {kind: k, ...(k === "ask" ? {item: id} : {}), ...body};
    room -= JSON.stringify(line).length;
    if (room < 0) break;
    items.unshift(line);
  }
  return {title: a.head && a.head.title, working: !!(a.head && a.head.run), conversation: items};
}
function begin(a, why) {
  const w = waiting;
  waiting = null;
  if (!w) return;
  if (!a) return {error: why};
  const model = (state.usual[w.project] || {}).model || usualModel(a);
  if (!model) return {error: "no agent is ready on that computer"};
  asked(put("threads", {project: w.project, text: w.text, model, access: (state.usual[w.project] || {}).access || a.access || "approval-required", plan: false, where: w.where}, "start"));
}
const actions = {
  threads: {
    about: "the person's coding threads in T3 Code. state is asks (needs the person), works, failed, plan or idle. with: {words, state}, each optional",
    run(w) {
      const words = String((w && w.words) || "").toLowerCase();
      const all = Object.values(state.threads).filter(t => (!w || !w.state || t.state === w.state) && `${t.title} ${(project(t.project) || {title: ""}).title}`.toLowerCase().includes(words)).sort((a, b) => b.at - a.at);
      return {threads: all.slice(0, 40).map(brief), projects: state.projects.slice(0, 40).map(p => ({id: p.id, title: p.title})), problem: state.problem === "pair" ? "not paired with T3 Code: open Threads to see how" : state.problem || undefined};
    }
  },
  read: {about: "the end of a thread's conversation. with: {id}", run(w) { get(`threads/${encodeURIComponent(String(w.id))}`, "agent read") }},
  find: {about: "search what was said in all threads. with: {words}", run(w) { get(`search?q=${encodeURIComponent(String(w.words))}`, "agent find") }},
  send: {about: "tell the agent of a thread something, or give it work. with: {id, text}", run(w) { asked(tell(which(w), "send", {text: String(w.text), how: "auto"}, "send")) }},
  start: {
    about: "start a new thread. with: {project: its id or title, text: what to do, where: \"folder\" or \"worktree\" (optional)}",
    run(w) {
      const p = state.projects.find(p => p.id === w.project || p.title.toLowerCase() === String(w.project).toLowerCase());
      if (!p) return {error: "there's no such project: `threads` lists them"};
      waiting = {project: p.id, text: String(w.text), where: w.where === "worktree" ? "worktree" : "folder"};
      get(`agents?on=${encodeURIComponent(p.machine)}`, "start");
    }
  },
  answer: {about: "answer what a thread asks. Read it first. with: {id, item, decision: \"accept\" or \"decline\"} for an approval, or {id, item, answers: {question id: answer}}", run(w) { asked(tell(which(w), "answer", {item: String(w.item), ...(w.decision ? {decision: String(w.decision)} : {answers: w.answers})})) }},
  change: {about: "with: {id, do: \"stop\", \"settle\", \"unsettle\", \"archive\", \"pin\", \"unpin\" or \"rename\", title: for rename}", run(w) { asked(tell(which(w), String(w.do), w.title ? {title: String(w.title)} : {}, String(w.do))) }},
  show: {about: "open a thread in this app, to show it to the person. Then use view.open on Threads. with: {id}", run(w) { open(which(w)); return {opened: true} }}
};
