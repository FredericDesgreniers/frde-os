// Threads: coding agents at work in T3 Code. Read, answer, start and steer them
// An unofficial client for T3 Code, not made by or connected to T3 Tools. The
// computer that this one runs on holds the connection and the sign-in.
const ME = "Threads";
const MINUTE = 60000;
// More of a conversation than this is kept until there's twice as much, in letters.
const KEPT = 22000;

let state = {
  // `older` is how many threads there are that the list leaves out: {open, settled}.
  cursor: "", threads: {}, older: null, machines: [], projects: [], problem: "", quiet: false,
  // The thread that is open: {id, cursor, items, head, earlier, error}.
  on: null,
  // What was typed and not sent yet, by thread.
  drafts: {},
  // Files for what was not sent yet, by thread: {id, name, mime, size, state, place, why}. What is in them never comes here.
  files: {},
  // What is on its way to T3 Code, by the id that keeps it from happening twice.
  sent: {},
  // The terminal that shows: {thread, name, cursor, lines, from, end, pen, about, error, line, queue}.
  shell: null,
  // How new threads were started last, by project.
  usual: {}, project: "", folder: "", count: 0
};
let every = 5000;
// What shows: "list", "thread", "new", "changes", "past", "found", "terminal", "add" or "aside", while a side chat begins.
let page = "list";
// One more thing that was asked for, which goes when something else is.
let extra = null;
// Groups of work that are folded out, what is chosen in a question, and the menu of a thread.
let unfolded = {}, picked = {}, menu = "", settled = false;
// How many conversations were opened, so that each one begins at its end.
let opened = 0;
// The thread that we hear about, and when this was on the screen last.
let hears = "", seen = 0;
// What the agent asked for, that needs to know the models first.
let waiting = null;
// What the agent does in terminals, one step after another, by number.
let drives = {};
// Why nobody could be asked for a pairing link.
let byHand = "";
// Why no file can be chosen, and the message that waits for its files.
let cant = "", holds = "";
// Questions for side chats that didn't get there, to ask them again, by thread: {text, files}.
let unasked = {};
// The picture that shows by itself: {src, name}. Those from elsewhere that someone wanted to see.
let big = null, wanted = {};
// The terminal is being asked for its news.
let asking = false;
let fresh = {access: "", plan: false, where: "folder", branch: "", model: null, mine: {}};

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
// With `then`, that is what follows once this is done: a verb and what it needs.
function tell(thread, verb, body, what, then) {
  const id = put(`threads/${encodeURIComponent(thread)}/${verb}`, {...body, thread}, what || verb);
  if (then) state.sent[id].then = then;
  return id;
}

function list() { get(state.cursor ? `threads?after=${encodeURIComponent(state.cursor)}` : "threads", "list", !!state.cursor || state.problem !== "") }
list();
function here() { return now() - seen < 45000 }

function open(id) {
  if (state.on && state.on.id !== id) edited(state.on);
  if (!state.on || state.on.id !== id) state.on = {id, cursor: "", items: [], head: null, earlier: false, error: "", nth: ++opened};
  page = "thread"; extra = big = null; unfolded = {}; menu = ""; picked = {}; seen = now();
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
  if (page === "terminal" && state.shell && !asking && !state.shell.shut) hearShell();
  if (extra && extra.again && now() > extra.again) { extra.again = 0; get(extra.path, extra.tag) }
}

function event(e) {
  if (e.type === "open") {
    seen = e.name === ME ? now() : 0;
    if (e.name === ME && page === "terminal" && state.shell && !asking && !state.shell.shut) hearShell();
    if (e.name === ME && page === "thread" && state.on) { if (hears !== state.on.id) follow(); visit() }
  }
  if (e.type !== "web") return;
  const [what, of, more] = e.tag.split(" ");
  let answer = null;
  if (e.status === 200) try { answer = JSON.parse(e.body) } catch (_) { answer = null }
  const why = e.status === 0 ? e.error : String(e.body || "").slice(0, 400) || `T3 Code answered ${e.status}.`;
  if (what === "list") return heardList(e.status, answer, why);
  if (what === "thread") return heardThread(answer, e.status, why);
  if (what === "shell") return heardShell(answer, e.status, why);
  if (what === "drive") return drive(of, answer, e.status, why);
  if (what === "choose") { cant = e.status === 200 ? "" : why; return }
  if (what === "connect") { byHand = e.status === 200 ? "" : why; return }
  if (what === "put") return heardPut(of, e.status, answer, why);
  if (what === "agent") return forAgent(of, more, answer, why);
  if (what === "branches") { if (of === state.project && answer) { fresh.branches = answer.branches; fresh.branchesLeft = answer.more || answer.branches.length > 24; fresh.branch = fresh.branch || (answer.branches.find(b => b.current) || {name: ""}).name } return }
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
  if (a.about) { state.machines = a.about.machines; state.projects = a.about.projects; state.older = a.about.older || {} }
  heardFiles(a.files || [], a.all);
  // The first project can come while someone is writing what to do in it.
  if (page === "new" && !state.project && state.projects.length) { const was = menu; compose(state.projects[0].id, true); menu = was }
  state.cursor = a.cursor;
  state.problem = "";
  // What is on the screen speaks for itself.
  const say = news.filter(([t]) => !here() || page === "thread" && state.on && state.on.id !== t.id);
  if (say.length && !state.quiet) {
    const [t, what] = say[0];
    os({do: "notice", text: `"${t.title.slice(0, 90)}" ${what}${say.length > 1 ? `, and ${say.length - 1} more` : ""}.`});
  }
  if (state.on && page === "thread" && here()) visit();
  // From before the list said what it leaves out: ask for all of it once.
  if (!state.older) { if (a.all) state.older = {}; else state.cursor = "" }
  list();
}

// ---- Files for a message

// They're chosen, pasted or dropped in the page that shows this screen, which sends them to T3 Code.
// Here they only have a name, how it goes, and what T3 Code calls them.
function filesOf(key) { return (state.files && state.files[key]) || [] }
function setFiles(key, all) {
  if (!state.files) state.files = {};
  if (all.length) state.files[key] = all; else delete state.files[key];
  const keys = Object.keys(state.files);
  if (keys.length > 6) delete state.files[keys[0]];
}
function heardFiles(news, all) {
  for (const key of Object.keys(state.files || {})) setFiles(key, filesOf(key).map(f => {
    const now = news.find(n => n.id === f.id);
    if (now && now.state !== "new") return now;
    return all && !now && f.state === "coming" ? {...f, state: "failed", why: "The connection to T3 Code began again. Add it once more"} : f;
  }));
  const key = !here() ? "" : page === "new" && state.project ? "new" : page === "thread" && state.on ? state.on.id : "";
  for (const f of news) {
    if (f.state !== "new" || Object.values(state.files || {}).some(all => all.some(x => x.id === f.id))) continue;
    if (key) setFiles(key, [...filesOf(key), {...f, state: "coming"}]);
    put(`files/${encodeURIComponent(f.id)}`, !key ? {} : key === "new" ? {project: state.project} : {to: key}, "file");
  }
}
// The files to send along, or nothing if one isn't there yet.
function ready(key) {
  const all = filesOf(key);
  holds = all.some(f => f.state !== "here") ? key : "";
  return holds ? null : all.map(({name, mime, size, place}) => ({name, mime, size, place}));
}
function choosing() { os({do: "web.request", method: "PUT", url: "t3://files", body: "{}", tag: "choose"}) }
function attached(key) {
  const all = filesOf(key);
  return [
    all.length > 0 && chips(all.map(f => row([
      icon(f.state === "failed" ? "circle-alert" : f.mime.startsWith("image/") ? "image" : "file-text", f.state === "failed" ? "bad" : "muted", 14),
      text(f.state === "coming" ? `${f.name}, on its way` : f.name, {size: 13, lines: 1, color: f.state === "failed" ? "bad" : f.state === "coming" ? "muted" : "text"}),
      row([icon("x", "muted", 12)], {pad: 6, radius: 999, width: "fit", label: `Take off ${f.name}`, key: `off ${f.id}`, action: act(() => setFiles(key, filesOf(key).filter(x => x.id !== f.id)))})
    ], {gap: 6, pad: [2, 4, 2, 10], radius: 999, width: "fit", fill: "control"}))),
    ...all.filter(f => f.state === "failed").map(f => text(`${f.name}: ${f.why}.`, {size: 13, color: "bad", pad: [0, 8]})),
    holds === key && all.some(f => f.state !== "here") && text("Wait until every file is there, or take it off.", {size: 13, color: "warn", pad: [0, 8]}),
    cant && text(`No file can be added: ${cant}.`, {size: 13, color: "bad", pad: [0, 8]})
  ];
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
  if (s.drive) { delete state.sent[id]; return a ? drive(s.drive, null, 200, "") : drive(s.drive, null, status === 404 ? 422 : status, why) }
  if (s.what === "type" || s.what === "open") { delete state.sent[id]; return typed(s, a, why) }
  if (!a) {
    if (s.what === "visit") { delete state.sent[id]; return }
    if (s.what === "file") {
      delete state.sent[id];
      for (const key of Object.keys(state.files || {})) setFiles(key, filesOf(key).map(f => s.path === `files/${encodeURIComponent(f.id)}` && f.state === "coming" ? {...f, state: "failed", why} : f));
      return;
    }
    // The thread says what went wrong.
    if (s.what === "side" && !s.asked && page === "aside" && state.on && state.on.id === s.thread) open(s.thread);
    s.error = status === 422 || status === 400 || status === 404 || status === 409 ? why : `It didn't get there: ${why}`;
    return s.asked ? {error: s.error} : undefined;
  }
  // A message stays until the conversation shows it, which can be before this answer.
  const o = state.on && state.on.id === s.thread && !state.on.items.some(i => i.sent === id) ? state.on : null;
  if (s.what === "send" && o) s.done = true; else delete state.sent[id];
  if (s.what === "start") {
    delete state.drafts.new;
    if (!s.asked) setFiles("new", []);
    if (!s.asked) open(a.thread);
  }
  if (s.what === "add") {
    if (s.asked) return {project: a.project};
    if (page === "add") { state.folder = ""; compose(a.project, true) }
    return;
  }
  if (s.then) tell(s.thread, s.then[0], s.then[1]);
  if (s.what === "fork" && !s.asked && a.thread) open(a.thread);
  if (s.what === "side" && a.thread) {
    // Whoever went elsewhere meanwhile finds it with its thread.
    if (!s.asked && page === "aside" && state.on && state.on.id === s.thread) open(a.thread);
    const next = tell(a.thread, "send", {text: s.text, how: "auto", files: s.files, names: true}, "send");
    if (s.asked) state.sent[next].asked = true;
    return;
  }
  // The message comes back to be written differently.
  if (s.what === "back" && s.text) state.drafts[s.thread] = s.text;
  if (["settle", "archive", "delete"].includes(s.what) && !s.asked && state.on && state.on.id === s.thread) leave();
  return s.asked ? {done: true, thread: a.thread} : undefined;
}
// The words after /side or /btw, as in T3 Code. Nothing if it's any other message.
function aside(text) {
  const low = text.toLowerCase(), name = ["/side", "/btw"].find(n => low === n || low.startsWith(`${n} `) || low.startsWith(`${n}\n`));
  if (!name) return null;
  const rest = text.slice(name.length).trim();
  // Claude Code refuses a message that begins with /btw.
  return name === "/btw" && rest.toLowerCase().startsWith("/btw") ? aside(rest) || rest : rest;
}
function beginSide(thread, text, files) {
  const id = tell(thread, "side", {}, "side");
  state.sent[id].text = text; state.sent[id].files = files;
  return id;
}
// Ask something on the side: first the chat, and then the words in it.
// The page changes with the press, and not when T3 Code has answered: by then someone may type
// their next message, and half of it would end up in the other chat.
function askAside(text, files) {
  beginSide(state.on.id, text, files);
  delete unasked[state.on.id];
  page = "aside"; menu = "";
}
function asidePage() {
  const s = Object.values(state.sent).find(s => s.what === "side" && !s.asked && s.thread === state.on.id);
  return [
    row([sign("chevron-left", "Back to its thread", () => open(state.on.id)), muted(`Side chat of ${quoted(state.on.id)}`, {lines: 1, width: "fill"})], {gap: 6}),
    s && s.text && bubble(wrote(s.text, {color: "muted"})),
    s && lostSide(s) ? null : muted("Starting a side chat"),
    ...failed()
  ];
}
function sides(id) { return Object.values(state.threads).filter(t => t.side === id).sort((a, b) => b.at - a.at) }
function parent() { return state.on && (state.on.head && state.on.head.side || (state.threads[state.on.id] || {}).side) || "" }
// Out of a thread: to the list, or to the one that it's a side chat of.
function leave() { const up = parent(); if (up) open(up); else back() }
function send(how) {
  const o = state.on, text = (state.drafts[o.id] || "").trim(), h = o.head || {};
  if (!text && !(filesOf(o.id).length && !o.edits)) {
    // Nothing to say after a stop means: go on.
    if (how === "auto" && !h.run && h.stopped) tell(o.id, "resume", {}, "resume", h.held ? ["release", {}] : null);
    else if (how === "auto" && !h.run && h.held) tell(o.id, "release", {});
    return;
  }
  if (o.edits) {
    tell(o.id, "edit", {item: o.edits, text});
    edited(o);
    return;
  }
  const words = aside(text);
  if (words === "" && !filesOf(o.id).length) { delete state.drafts[o.id]; menu = "side"; return }
  const files = ready(o.id);
  if (!files) return;
  if (words !== null) askAside(words, files);
  // One whose first words didn't arrive still has no name.
  else tell(o.id, "send", {text, how, files, ...(parent() && o.head && o.head.title === "Side chat" ? {names: true} : {})}, "send");
  setFiles(o.id, []);
  delete state.drafts[o.id];
}
function back() {
  const o = state.on;
  if (o) edited(o);
  page = "list"; extra = big = null; state.on = null; hears = ""; menu = "";
  if (o && o.from === "found") search(o.found);
}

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
function more(tag, path, what) { if (tag !== "agents") menu = ""; extra = {tag: `${tag} ${state.count++}`, path, ...what}; get(path, extra.tag) }

// ---- A terminal

function shellAt(s) { return `threads/${encodeURIComponent(s.thread)}/terminal/${encodeURIComponent(s.name)}` }
function openShell(name) {
  state.shell = {thread: state.on.id, name, cursor: "", lines: [], from: 0, end: 0, pen: [0, 0], about: null, error: "", line: "", queue: [], nth: ++opened};
  page = "terminal"; extra = null; menu = ""; seen = now();
  hearShell();
}
function hearShell() {
  const s = state.shell;
  asking = true;
  get(`${shellAt(s)}${s.cursor ? `?after=${encodeURIComponent(s.cursor)}` : ""}`, "shell", s.cursor !== "");
}
// One that is open already stays as it is.
function begins() {
  const s = state.shell;
  s.opened = true; s.shut = false; s.cursor = ""; s.error = "";
  put(`${shellAt(s)}/open`, {thread: s.thread}, "open");
}
function heardShell(a, status, why) {
  const s = state.shell;
  asking = false;
  if (!s) return;
  if (!a && status === 404) {
    s.cursor = "";
    // Whoever comes here wants one.
    if (!s.opened && !s.about) return begins();
    s.shut = true;
    return;
  }
  if (!a) { if (status !== 204) s.error = why; else if (page === "terminal" && here()) hearShell(); return }
  if (!a.all && a.from !== s.cursor) { s.cursor = ""; return hearShell() }
  s.error = "";
  if (a.about) s.about = a.about;
  const fresh = new Set(a.lines.map(l => l.n));
  s.lines = (a.all ? [] : s.lines.filter(l => !fresh.has(l.n))).concat(a.lines).filter(l => l.n >= a.first && l.n < a.end).sort((x, y) => x.n - y.n);
  s.from = a.all ? a.first : Math.max(s.from, a.first);
  s.end = a.end; s.pen = a.pen; s.cursor = a.cursor;
  let all = 0;
  for (const l of s.lines) all += heavy(l);
  while (all > 2 * KEPT && s.lines.length > 1) { all -= heavy(s.lines[0]); s.from = s.lines[0].n + 1; s.lines = s.lines.slice(1) }
  if (page === "terminal" && here()) hearShell();
}
function heavy(l) { return 20 + (l.spans ? l.spans.reduce((n, s) => n + 40 + s.text.length, 0) : l.text.length) }
// One after the other, or a shell could get them in another order.
function type(text, key) {
  const s = state.shell;
  s.queue.push({text, ...(key ? {key} : {})}); s.line = "";
  if (s.queue.length === 1) types();
}
function types() { const s = state.shell; put(`${shellAt(s)}/write`, {thread: s.thread, seen: s.cursor, ...s.queue[0]}, "type") }
function typed(sent, a, why) {
  const s = state.shell;
  if (!s || !sent.path.startsWith(shellAt(s))) return;
  if (sent.what === "open") {
    if (a) return hearShell();
    s.error = why; s.shut = true;
    return;
  }
  if (a) { s.queue = s.queue.slice(1); s.error = ""; if (s.queue.length) types(); return }
  // Nothing is typed again by itself, because it may have arrived.
  s.line = s.queue.map(q => q.text).filter(t => t).join("\n"); s.queue = []; s.error = why;
}
// What the agent does: look, open it if it isn't, type, and look again once it's quiet.
function drive(n, a, status, why) {
  const d = drives[n];
  if (!d) return;
  const over = result => { delete drives[n]; return result };
  const go = (verb, body, next) => { d.next = next; const id = put(`${shellAt(d)}/${verb}`, {thread: d.thread, ...body}, "drive"); state.sent[id].drive = n };
  if (d.next === "typed" || d.next === "opened") {
    if (status !== 200) return over({error: why});
    const words = d.next === "typed";
    d.next = "look";
    get(`${shellAt(d)}${words ? "?words=1" : ""}`, `drive ${n}`);
    d.last = words;
    return;
  }
  if (!a) {
    if (status !== 404 || d.opened) return over({error: why});
    d.opened = true;
    return go("open", {}, "opened");
  }
  if (d.last) return over({...(a.before || a.cut ? {left_out: `${a.cut ? "at least " : ""}${a.before} lines before these are gone${a.cut ? ", and maybe more" : ""}: only the last 300 are kept. Let the command write to a file, and read that in parts`} : {}), shows: a.text, state: a.state, ...(a.code !== null && a.code !== undefined ? {code: a.code} : {}), ...(a.busy ? {busy: "something still runs: look again later"} : {})});
  if ((d.text || d.key) && !d.typed) { d.typed = true; return go("write", {seen: a.cursor, text: d.text, ...(d.key ? {key: d.key} : {})}, "typed") }
  d.last = true;
  get(`${shellAt(d)}?words=1`, `drive ${n}`);
}

// ---- Looks

const text = (text, o) => ({type: "text", text: String(text), ...o});
const muted = (s, o) => text(s, {size: 13, color: "muted", ...o});
const col = (children, o) => ({type: "box", gap: 12, ...o, children});
const row = (children, o) => ({type: "box", flow: "row", gap: 10, align: "center", ...o, children});
const icon = (name, color, size) => ({type: "icon", name, size: size || 16, color: color || "muted"});
// What is at work says so once on a page, in blue words. A mark at each would only pull at the eye, so there is only room for one.
const calm = size => ({type: "box", width: size, height: size, children: []});
const button = (label, f, primary, of) => ({type: "button", label, primary: !!primary, key: `${label} ${page} ${of || topic()}`, action: act(f)});
// What a thing to press is about, so that a press counts also if the page grows meanwhile.
const topic = () => page === "new" ? state.project : state.on ? state.on.id : "";
// What is chosen has a colour, an edge and a mark, so that nobody needs to see the colour.
const chip = (label, on, f, sign, plain) => row([(on || sign) && icon(on ? "check" : sign, on ? "accent" : "muted", 14), text(label, {size: 13, lines: 1})], {gap: 6, pad: [6, 12], radius: 999, width: "fit", fill: on ? "accent/18" : plain ? "clear" : "control", border: on ? "accent" : "clear", key: `${label} ${page} ${topic()}`, action: act(f)});
// One that opens the choices for what it says, right there. Its name can be cut on a narrow screen.
const opens = (label, name, sign, first) => row([icon(sign, "muted", 14), text(label, {size: 13, lines: 1}), icon(menu === name ? "chevron-up" : "chevron-down", "muted", 12)], {gap: 5, pad: [6, 8], radius: 999, width: "fit", min: 84, fill: menu === name ? "control" : "clear", key: `open ${name} ${topic()}`, action: act(() => { menu = menu === name ? "" : name; if (menu && first) first() })});
const sign = (name, label, f, more) => row([icon(name, "text", 16)], {pad: 8, radius: 999, width: "fit", label, key: `${label} ${topic()}`, action: act(f), ...more});
// The two that someone's hand goes to all the time, beside what they write.
const round = (what, label, f, main) => row([what], {pad: 11, radius: 999, width: "fit", label, fill: main ? "accent" : "control", key: `${label} ${topic()}`, action: act(f)});
const full = {type: "box", width: 18, height: 18, pad: 3, children: [{type: "box", width: 12, height: 12, radius: 3, fill: "text"}]};
// A button as low as a chip, for the row under what someone writes.
const small = (label, f, primary, of) => text(label, {key: `${label} ${of || topic()}`, size: 13, bold: true, lines: 1, pad: [7, 14], radius: 999, width: "fit", fill: primary ? "accent" : "control", action: act(f)});
const chips = all => ({type: "box", flow: "wrap", gap: 8, children: all});
const card = (children, o) => col(children, {pad: 16, radius: 16, fill: "card", border: "edge", ...o});
const head = (title, about, ...side) => row([col([text(title, {size: 28}), about && muted(about)], {gap: 2, width: "fill"}), ...side]);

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
  asks: ["circle-help", "warn"], failed: ["circle-alert", "bad"],
  plan: ["list", "blue"], idle: ["circle-check", "muted"]
};
function minutes(since) { return ago(since) === "now" ? "" : `, ${ago(since)}` }
// Whether it's listed under the heading for those that work.
function isTold(t) { return t.state === "works" && !t.settled && !asleep(t) }
// With `told`, a heading above it already says that it works.
function under(t, told) {
  if (t.state === "works" && told) return t.since && minutes(t.since) ? `For ${ago(t.since)}` : "Just started";
  if (t.state === "asks" && t.side) return (t.asks || "").includes("input") ? "A side chat has a question" : "A side chat needs your approval";
  if (t.state === "asks") return (t.asks || "").includes("input") ? "Has a question for you" : "Needs your approval";
  if (t.state === "works") return `Working${t.since ? minutes(t.since) : ""}`;
  if (t.state === "failed") return t.error || "Ran into a problem";
  if (t.state === "plan") return "Has a plan for you";
  return t.unread ? "Done" : "";
}
function project(id) { return state.projects.find(p => p.id === id) }
// Whoever comes from what was found goes back to it, and sees where the words are.
function lookIn(id, by) {
  const words = page === "found" && extra ? extra.words : "";
  open(id);
  if (words) { state.on.from = "found"; state.on.words = words.toLowerCase(); state.on.found = words; state.on.by = by }
}
function threadRow(t, named) {
  const [look, color] = mark[t.state] || mark.idle, p = named && project(t.project), told = page === "list" && isTold(t), says = under(t, told);
  const asks = t.state === "asks", about = [p && p.title, t.branch, t.with].filter(x => x).join(", ");
  return withMenu(t, row([
    t.state === "works" ? calm(18) : icon(asks && !(t.asks || "").includes("input") ? "shield" : look, t.unread && t.state === "idle" ? "good" : color, 18),
    col([
      text(t.title || "Untitled", {bold: !!t.unread || asks, lines: 1}),
      row([
        says && muted(says, {lines: 1, color: asks ? "warn" : t.state === "failed" ? "bad" : t.state === "works" && !told || t.state === "plan" ? "blue" : t.unread ? "good" : "muted"}),
        about && muted(about, {lines: 1, width: "fill"})
      ], {gap: 10})
    ], {gap: 1, width: "fill"}),
    t.pinned && icon("pin", "muted", 14),
    muted(ago(t.at))
  ], {gap: 10, pad: [10, 12], radius: 10, width: "fill", key: `open ${t.id}`, action: act(() => lookIn(t.id))}));
}
// What can be done with a thread without opening it, wherever it's listed.
function withMenu(t, line, look) {
  const name = `row ${t.id}`, on = menu === name, of = t.title || "Untitled", busy = t.state === "works" || t.state === "asks";
  const small = {pad: 7};
  return col([
    row([line,
      !busy && !on && sign(t.settled ? "undo-2" : "check", `${t.settled ? "Reopen" : "Settle"} ${of}`, () => { tell(t.id, t.settled ? "unsettle" : "settle", {}) }, {...small, key: `settle ${t.id}`}),
      sign(on ? "x" : "ellipsis", on ? `Close what to do with ${of}` : `What to do with ${of}`, () => { menu = on ? "" : name }, {...small, key: `menu ${t.id}`})
    ], {gap: 0, radius: 10, pad: [0, 4, 0, 0], ...look}),
    on && {...chips(doings(t.id, t, () => { menu = "" })), pad: [4, 8, 10, 8]}
  ], {gap: 4});
}
function asleep(t) { return !!t.snoozed && t.snoozed > now() && t.state !== "asks" }
function doings(id, t, after) {
  const does = (label, verb, body, look, then) => ({...chip(label, false, () => { tell(id, verb, body); (then || (() => { menu = "" }))() }, look), key: `${label} ${id}`});
  const later = (label, hours) => does(label, "snooze", {until: new Date(now() + hours * 60 * MINUTE).toISOString()}, "moon", after);
  return [
    does(t.settled ? "Reopen" : "Settle", t.settled ? "unsettle" : "settle", {}, "circle-check"),
    does(t.pinned ? "Unpin" : "Pin", t.pinned ? "unpin" : "pin", {}, "pin"),
    ...(asleep(t) ? [does("Wake it up", "unsnooze", {}, "sun")] : [later("Snooze an hour", 1), later("A day", 24), later("A week", 168)]),
    does("Mark unread", "mark-unread", {}, "mail", after),
    does("Archive", "archive", {}, "archive")
  ];
}
function rows(all, named) { return col(all.map(t => threadRow(t, named)), {gap: 0, pad: [4, 4], radius: 16, fill: "card", border: "edge"}) }
function section(title, all, side, named, color) {
  return all.length > 0 && col([row([text(title, {size: 18, bold: true, width: "fill", ...(color ? {color} : {})}), side]), rows(all, named)], {gap: 8, pad: [12, 0, 0, 0]});
}

// What was asked on the side can be asked again, beside whatever was being written since.
function unsent(id) {
  const s = state.sent[id];
  if (s.what !== "side") return;
  open(s.thread);
  menu = "side";
  const had = unasked[s.thread] || {text: "", files: []};
  unasked[s.thread] = {text: [had.text, s.text].filter(t => t).join("\n"), files: [...had.files, ...s.files]};
}
function lostSide(s) { return s.what === "side" && now() - s.at > 2 * MINUTE }
function failed() {
  // What went wrong with something that has no place of its own to say it.
  return Object.keys(state.sent).filter(id => (state.sent[id].error || lostSide(state.sent[id])) && !["send", "start", "add", "drive"].includes(state.sent[id].what)).slice(-3).map(id => row([
    icon("triangle-alert", "warn"), text(state.sent[id].error || "The side chat didn't begin: there was no answer.", {width: "fill"}),
    button("Try again", () => carry(id), false, id), button("Leave it", () => { unsent(id); delete state.sent[id] }, false, id)
  ], {pad: 12, radius: 12, border: "warn"}));
}

// The link is a key, so it's asked for outside of this system, in the page that shows its screen.
function connect() { byHand = ""; os({do: "web.request", method: "PUT", url: "t3://pairing", body: "{}", tag: "connect"}) }
function pairing() {
  return [
    head("Threads", "Your coding agents in T3 Code, on this computer."),
    card([
      text("Connect it once, as you would a phone", {size: 18, bold: true}),
      text("In T3 Code on your phone or computer, make a pairing link under Settings, Sharing & access. Then press this, and paste it in the box that comes up."),
      row([button("Connect a computer", connect, true)]),
      muted("Your threads appear by themselves. The link works once, and the sign-in stays outside of this system.")
    ], {gap: 14}),
    ...byHandCard(),
    muted("An unofficial client for T3 Code, not made by or connected to T3 Tools.")
  ];
}
function byHandCard() {
  const step = (n, title, about) => row([text(String(n), {bold: true, size: 13, pad: [4, 10], radius: 999, fill: "control"}), col([text(title), text(about, {mono: true, color: "muted"})], {gap: 2, width: "fill"})], {align: "start"});
  return byHand ? [card([
    text(`That didn't work: ${byHand}`, {color: "warn"}),
    step(1, "On the computer that runs T3 Code, type:", "t3 pair"),
    step(2, "On the computer that this system runs on, type:", "./os connect t3 <the link>")
  ], {gap: 14})] : [];
}

// First what waits for the person or is done, and last what goes on without them.
function sorted() {
  // Side chats are with their thread, unless one needs the person.
  const all = Object.values(state.threads).filter(t => !t.side || t.state === "asks").sort((a, b) => b.at - a.at);
  const active = all.filter(t => !t.settled && !asleep(t));
  const needs = active.filter(t => t.state === "asks" || (t.unread && t.state !== "works"));
  const first = t => t.state === "asks" ? 0 : t.state === "failed" ? 1 : 2;
  needs.sort((a, b) => first(a) - first(b) || b.at - a.at);
  const busy = active.filter(t => t.state === "works" && !needs.includes(t));
  const pins = active.filter(t => t.pinned && !needs.includes(t) && !busy.includes(t));
  const others = active.filter(t => !needs.includes(t) && !busy.includes(t) && !pins.includes(t));
  return {active, needs, busy, pins, others, done: all.filter(t => t.settled || asleep(t))};
}
// The list beside a thread, where there is room for it.
function sideRow(t) {
  const here = !!state.on && state.on.id === t.id, lit = here || parent() === t.id, [look, color] = mark[t.state] || mark.idle, p = project(t.project), told = isTold(t), says = under(t, told);
  return withMenu(t, row([
    t.state === "works" ? calm(14) : icon(t.state === "asks" && !(t.asks || "").includes("input") ? "shield" : look, t.unread && t.state === "idle" ? "good" : color, 14),
    col([
      text(t.title || "Untitled", {size: 13, bold: lit || !!t.unread || t.state === "asks", lines: 1}),
      text([says, p && p.title].filter(x => x).join(", ") || ago(t.at), {size: 11, color: t.state === "asks" ? "warn" : t.state === "failed" ? "bad" : t.state === "works" && !told ? "blue" : t.unread && t.state === "idle" ? "good" : "muted", lines: 1})
    ], {gap: 0, width: "fill"})
  ], {gap: 8, pad: [6, 4, 6, 8], radius: 10, width: "fill", key: `beside ${t.id}`, action: act(() => { if (!here || page !== "thread") lookIn(t.id) })}), lit ? {fill: "control"} : {});
}
function older(kind) { return (state.older && state.older[kind]) || 0 }
function notHere(n, which) { return n > 0 && muted(`And ${n} ${which}. Search finds what was said in them.`, {pad: [4, 8]}) }
// The page with all threads has those that the list beside one leaves out.
function leftOut(n, key) { return n > 0 && text(`${n} more`, {size: 13, color: "muted", pad: [6, 8], key, action: act(back)}) }
function side() {
  const {needs, busy, pins, others, done} = sorted(), first = [...needs, ...pins, ...others];
  return col([
    row([
      row([text("Threads", {size: 18, bold: true})], {width: "fill", radius: 10, key: "all threads", action: act(back)}),
      sign("plus", "New thread", () => compose((state.on && state.threads[state.on.id] || {}).project || ""), {key: "new beside"})
    ], {gap: 4, pad: [0, 4, 4, 8]}),
    first.length === 0 && muted("Nothing needs you.", {pad: [4, 8]}),
    ...first.slice(0, 60).map(sideRow),
    leftOut(first.length + older("open") - Math.min(60, first.length), "more beside"),
    done.length + older("settled") > 0 && row([icon(settled ? "chevron-down" : "chevron-right", "muted", 14), muted(`Settled and snoozed (${done.length + older("settled")})`)], {gap: 8, pad: [10, 8, 6, 8], radius: 10, key: "settled beside", action: act(() => { settled = !settled })}),
    ...(settled ? done.slice(0, 40).map(sideRow) : []),
    settled && leftOut(done.length + older("settled") - Math.min(40, done.length), "more settled beside"),
    busy.length > 0 && text(`Working (${busy.length})`, {size: 13, color: "blue", pad: [10, 8, 4, 8]}),
    ...busy.map(sideRow)
  ], {side: true, width: 288, gap: 2, pad: [0, 8, 96, 0]});
}
function beside(main) {
  if (state.problem === "pair") return main;
  return Array.isArray(main) ? {type: "box", gap: 16, children: [side(), ...main]} : {...main, children: [side(), ...main.children]};
}
function listPage() {
  if (state.problem === "pair") return pairing();
  const {active, needs, busy, pins, others, done} = sorted();
  const groups = [];
  for (const t of others) {
    const g = groups.find(g => g.id === t.project);
    if (g) g.all.push(t); else groups.push({id: t.project, all: [t]});
  }
  const away = state.machines.filter(m => !m.there);
  const name = id => { const p = project(id); return p ? p.title + (state.machines.length > 1 ? ` on ${p.machine}` : "") : "Other threads" };
  return [
    head("Threads", state.cursor ? needs.length ? `${needs.length} for you` : "Nothing needs you" : "Connecting to T3 Code", button("New thread", () => compose(""), true)),
    ...away.map(m => row([icon("wifi", "warn"), text(`${m.name} isn't reachable: ${m.why}. This is how it was.`, {color: "warn", width: "fill"})])),
    state.problem && row([icon("wifi", "warn"), text(`T3 Code can't be asked now: ${state.problem}`, {color: "warn", width: "fill"})]),
    ...failed(),
    row([{type: "input", name: "words", placeholder: "Search all conversations", width: "fill"}, button("Search", f => { if (f.words.trim()) search(f.words.trim()) })]),
    section("For you", needs, null, true), section("Pinned", pins, null, true),
    ...groups.slice(0, 20).map(g => section(name(g.id), g.all, project(g.id) && button("New", () => compose(g.id), false, g.id))),
    notHere(older("open"), "more open"),
    state.cursor !== "" && active.length === 0 && muted("No open threads. Start one, and an agent gets to work."),
    done.length + older("settled") > 0 && row([button(settled ? "Hide settled" : `Settled and snoozed (${done.length + older("settled")})`, () => { settled = !settled })], {pad: [12, 0, 0, 0]}),
    settled && done.length > 0 && rows(done, true),
    settled && notHere(older("settled"), "older"),
    section("Working", busy, null, true, "blue"),
    row([button(state.quiet ? "Notify me" : "Don't notify me", () => { state.quiet = !state.quiet }), button("Computers", connect)], {pad: [12, 0, 0, 0]}),
    ...byHandCard()
  ];
}

function search(words) { page = "found"; more("search", `search?q=${encodeURIComponent(words)}`, {words}) }
// Every place where a word stands out that was looked for.
function marked(s, words) {
  const low = s.toLowerCase(), out = [];
  let at = 0;
  // Some letters get longer in lower case, and then the places aren't the same.
  while (words && low.length === s.length && out.length < 20) {
    const next = low.indexOf(words, at);
    if (next < 0) break;
    if (next > at) out.push({text: s.slice(at, next)});
    out.push({text: s.slice(next, next + words.length), bold: true, color: "text"});
    at = next + words.length;
  }
  if (at < s.length) out.push({text: s.slice(at)});
  return out;
}
function foundPage() {
  const x = extra || {}, low = (x.words || "").toLowerCase();
  const titled = Object.values(state.threads).filter(t => t.title.toLowerCase().includes(low)).sort((a, b) => b.at - a.at).slice(0, 20);
  const others = ((x.got && x.got.found) || []).filter(f => !titled.some(t => t.id === f.id));
  const found = f => {
    const p = project(f.project), line = f.text.split("\n").join(" ");
    return row([icon(f.by === "user" ? "user" : "message-circle", "muted", 18), col([
      row([text(f.title || "Untitled", {lines: 1, width: "fill"}), p && muted(p.title, {lines: 1}), f.at && muted(ago(f.at))]),
      {type: "text", size: 13, color: "muted", lines: 2, spans: [{text: f.by === "user" ? "You: " : f.by === "assistant" ? "The agent: " : ""}, ...marked(line, low)].filter(s => s.text)}
    ], {gap: 2, width: "fill"})], {pad: [10, 12], radius: 10, align: "start", key: `open ${f.id}`, action: act(() => lookIn(f.id, f.by))});
  };
  return [
    head("Found", `"${x.words}"`, button("Back", () => { page = "list"; extra = null })),
    titled.length > 0 && rows(titled, true),
    others.length > 0 && col(others.map(found), {gap: 0, pad: 4, radius: 16, fill: "card", border: "edge"}),
    x.error ? text(x.error, {color: "bad"}) : !x.got ? muted("Searching.") : titled.length + others.length === 0 ? muted("Nothing found.") : (x.got.more || titled.length === 20) && muted("There may be more. More words find fewer.")
  ];
}

// ---- One thread

const VERBS = {
  ran: ["Ran", "command", "terminal", "Running"], edited: ["Edited", "file", "pencil", "Editing"], created: ["Created", "file", "plus", "Creating"], deleted: ["Deleted", "file", "trash-2", "Deleting"],
  moved: ["Moved", "file", "folder", "Moving"], searched: ["Searched", "time", "search", "Searching for"], read: ["Read", "file", "file-text", "Reading"], "looked up": ["Looked up", "page", "globe", "Looking up"], preparing: ["Prepared", "folder", "folder", "Preparing"], used: ["Used", "tool", "wrench", "Using"], delegated: ["Delegated", "task", "users", "Delegating"]
};
// Of what it thought, the beginning says what about.
function firstLine(i) { return i ? (i.text || "").trim().split("\n")[0].replaceAll("**", "").replaceAll("`", "").slice(0, 300) || "Thought about it" : "" }
const busy = i => i.state === "runs" || i.state === "waits";
// A command that didn't get to its end.
const cut = i => i.what === "ran" && (i.state === "stopped" || i.state === "refused");
function summary(all) {
  const count = {};
  for (const i of all) if (i.k === "did" && !busy(i) && !cut(i)) count[i.what] = (count[i.what] || 0) + 1;
  const parts = Object.keys(count).map((w, n) => { const [verb, thing] = VERBS[w] || VERBS.used; return `${n ? verb.toLowerCase() : verb} ${plural(count[w], thing)}` });
  return parts.join(", ") || firstLine(all.find(i => i.k === "thought"));
}
// What an agent did between two messages is one line, until someone wants to see it. Of a
// turn that is over, only what it was for shows: what was asked, and the last that was said.
const CHANGES = ["edited", "created", "deleted", "moved"];
function grouped(items, past) {
  const out = [], last = {}, own = {}, ran = {}, folds = {};
  for (const i of items) if (i.k === "says") last[i.t] = i.id;
  const inside = i => ["did", "thought", "todo", "ask", "note"].includes(i.k) || i.k === "says" && last[i.t] !== i.id;
  for (const i of items) {
    if (i.k === "did" && CHANGES.includes(i.what)) {
      const all = own[i.t] = own[i.t] || {}, path = within(i.name), was = all[path] || {plus: 0, minus: 0};
      // Not every agent says how much of a file it wrote, and then nobody knows it.
      if (path) all[path] = i.plus === undefined || was.plus === undefined ? {} : {plus: was.plus + i.plus, minus: was.minus + i.minus};
    }
    if (i.k === "did" && i.what === "ran" && !busy(i) && !cut(i)) ran[i.t] = true;
    if (past && past[i.t] && inside(i) && !(i.k === "ask" && i.open)) folds[i.t] = true;
  }
  const half = items.length && items[0].k !== "user" ? items[0].t : -1;
  for (let n = 0; n < items.length; n++) {
    let i = items[n];
    // T3 Code also makes a message of what someone answered.
    const then = items[n + 1];
    if (i.k === "ask" && i.ask === "question" && then && then.k === "user" && then.t === i.t) continue;
    // T3 Code compares the whole folder, also with what others did there meanwhile.
    if (i.k === "changed" && i.t !== half) {
      const files = Object.keys(own[i.t] || {}), told = files.every(f => own[i.t][f].plus !== undefined), sum = name => told ? files.reduce((n, f) => n + own[i.t][f][name], 0) : undefined;
      // A command can change any file, and nobody notes which ones. So can someone else meanwhile.
      if (!files.length && !ran[i.t]) continue;
      if (!files.length && items.some(x => x.k === "plan" && x.t === i.t)) continue;
      if (!files.length) { out.push({id: i.id, item: {...i, unsure: true}}); continue }
      i = {...i, files, ...(files.length === i.count ? {} : {count: files.length, plus: sum("plus"), minus: sum("minus")})};
    }
    if (i.k === "ask" && i.open) continue;
    const over = past && past[i.t], id = `turn ${i.t}`;
    if (over && i.k !== "user" && folds[i.t]) {
      folds[i.t] = false;
      out.push({id, over});
    }
    // One that was stopped before anything came of it.
    else if (over && cutOff(over[1]) && folds[i.t] === undefined && (!then || then.t !== i.t)) {
      out.push({id: i.id, item: i}, {id, over});
      continue;
    }
    if (over && inside(i) && !shows(id, over)) continue;
    const work = i.k === "did" || i.k === "thought", before = out[out.length - 1];
    if (i.k === "says" && over && !cutOff(over[1]) && last[i.t] === i.id) i = {...i, end: "yes", at: over[2]};
    if (work && before && before.work) before.work.push(i);
    else out.push(work ? {id: i.id, work: [i]} : {id: i.id, item: over && i.k === "todo" ? {...i, over: true} : i});
  }
  const end = out.findLast(g => g.item && g.item.end);
  if (end) end.item = {...end.item, end: "last"};
  return out;
}
// Where a file is in the folder of the thread, or nothing if it's somewhere else, as an agent's own notes are.
function within(path) {
  const h = (state.on && state.on.head) || {}, folder = h.folder || (project(h.project) || {folder: ""}).folder;
  if (!path.startsWith("/") && path[1] !== ":") return path;
  return folder && path.startsWith(folder) && "/\\".includes(path[folder.length]) ? path.slice(folder.length + 1) : "";
}
function span(ms) { const s = Math.max(1, Math.round(ms / 1000)); return s < 90 ? `${s} s` : s < 5400 ? `${Math.round(s / 60)} min` : `${Math.floor(s / 3600)} h ${Math.round(s % 3600 / 60)} min` }
// A turn that didn't get to its end shows how far it came.
const cutOff = how => ["interrupted", "cancelled", "failed"].includes(how);
function shows(id, [, how]) { return unfolded[id] === undefined ? cutOff(how) : unfolded[id] }
function turn(g) {
  const [ms, how] = g.over, open = shows(g.id, g.over);
  const says = how === "interrupted" || how === "cancelled" ? "You stopped it after" : how === "failed" ? "It failed after" : "Worked for";
  return row([muted(`${says} ${span(ms)}`), icon(open ? "chevron-down" : "chevron-right", "muted", 14), {type: "box", height: 1, width: "fill", fill: "edge"}],
    {pad: [4, 0], gap: 6, radius: 8, key: `turn ${state.on.id} ${g.id} ${open}`, action: act(() => { unfolded[g.id] = !open })});
}
function output(i) {
  if (!extra || extra.item !== i.id) return false;
  const g = extra.got;
  if (!g) return muted(extra.error || "Getting it.");
  const kind = ["edited", "created", "deleted"].includes(i.what) ? `diff ${ending(i.name)}` : "";
  return col([
    g.text ? code(g.text, kind) : muted("It said nothing."),
    g.next !== undefined && button("Go on reading", () => { const {item, path, got} = extra; const to = path.split("?")[0]; more("item", `${to}?from=${got.next}`, {item, got}) }, false, i.id)
  ], {gap: 8});
}
// What a file is written in, for its colours.
function ending(path) { const parts = path.split("/").pop().split("."); return parts.length > 1 ? parts.pop() : "" }
// Marks in what is shown can't end the block that it's in.
function code(s, kind) {
  return {type: "markdown", text: `\`\`\`${kind}\n${s.replaceAll("```", "'''").slice(0, 26000)}\n\`\`\``};
}
function look(i) {
  const id = state.on.id;
  if (extra && extra.item === i.id) { extra = null; return }
  more("item", `threads/${encodeURIComponent(id)}/items/${i.id}`, {item: i.id});
}
const ENDED = {failed: "Failed", stopped: "Stopped", refused: "Not run"};
function did(i, quiet) {
  if (i.k === "thought") {
    const open = unfolded[i.id], all = (i.text || "").trim();
    return row([icon("lightbulb", "muted", 14), open ? col(pieces(all.replaceAll("**", "").replaceAll("`", ""), {size: 13, color: "muted"}), {gap: 0, width: "fill"}) : muted(firstLine(i), {lines: 1, width: "fill"})],
      {gap: 8, pad: [6, 8], radius: 8, align: "start", key: `thought ${i.id} ${!!open}`, action: act(() => { if (open) delete unfolded[i.id]; else unfolded[i.id] = true })});
  }
  const [past, , sign, going] = VERBS[i.what] || VERBS.used, runs = busy(i), ran = i.what === "ran";
  const color = i.state === "failed" ? "bad" : "muted";
  // Of a file its name says most, and where it is comes after that.
  const file = CHANGES.includes(i.what) || i.what === "read", name = file ? i.name.split("/").pop() : i.name;
  const about = file ? (within(i.name) || i.name).slice(0, -name.length - 1).split("/").slice(-3).join("/") : i.detail && i.detail !== i.name && i.what !== "ran" ? i.detail : "";
  return col([
    row([
      icon(i.state === "failed" ? "circle-alert" : sign, color, 14),
      // Some agents say what a command is for.
      text(ran && ENDED[i.state] ? `${ENDED[i.state]}: ${name}` : ran && i.detail && !i.detail.startsWith(i.name) ? `${runs ? "Running: " : ""}${name}` : `${runs ? going : past} ${name}`, {size: 13, lines: 1, ...(quiet && !runs ? {color: "muted"} : {}), ...(about ? {} : {width: "fill"})}),
      about && muted(about, {lines: 1, width: "fill"}),
      i.plus !== undefined && text(`+${i.plus}`, {size: 13, color: "good"}), i.minus !== undefined && text(`-${i.minus}`, {size: 13, color: "bad"}),
      i.state === "waits" && muted("waiting", {color: "warn"}), !ran && i.state === "stopped" && muted("stopped"), !ran && i.state === "failed" && muted("failed", {color: "bad"}),
      i.thread && icon("chevron-right", "muted", 14)
    ], {pad: [6, 8], radius: 8, gap: 8, key: `look ${i.id}`, action: act(() => i.thread ? open(i.thread) : look(i))}),
    output(i)
  ], {gap: 4});
}
function work(g, last, going) {
  if (g.work.length === 1 && g.work[0].k === "thought") return did(g.work[0]);
  const open = unfolded[g.id], live = g.work.filter((i, n) => cut(i) || (last && going ? n === g.work.length - 1 : busy(i))), says = summary(open ? g.work : g.work.filter(i => !live.includes(i)));
  return col([
    (says || open) && row([icon(open ? "chevron-down" : "chevron-right", "muted", 14), muted(says || "What it's doing", {lines: g.work.every(i => i.k === "thought") ? 1 : 2}), g.work.some(i => i.state === "failed") && icon("circle-alert", "muted", 14)],
      {pad: [6, 8], radius: 8, gap: 8, key: `work ${g.id} ${!!open}`, action: act(() => { if (open) delete unfolded[g.id]; else unfolded[g.id] = true })}),
    // Under what they belong to.
    ...(open ? [col(g.work.slice(-80).map(i => did(i, true)), {gap: 0, pad: [0, 0, 0, 20]})] : live.map(i => did(i)))
  ], {gap: 0});
}
function bubble(children, look, beside) { return row([beside, col(children, {gap: 6, pad: [10, 14], radius: 16, fill: "control", x: "end", max: 640, ...look})], {justify: "end", gap: 4}) }
// What someone wrote keeps its lines, and shows marks if it has any.
function wrote(s, look, mark) {
  if (look) return pieces(s, look);
  const marks = mark || s.includes("`") || s.includes("**") || s.startsWith("- ") || s.includes("\n- ") || s.includes("\n1. ");
  return marks ? [{type: "markdown", text: s.split("\n").join("  \n"), mark}] : pieces(s, {});
}

// ---- Pictures. Only where they are is known here: the page gets them when they come into sight.

const place = () => `t3://threads/${encodeURIComponent(state.on.id)}/pictures`;
const image = (src, name, key) => row([{type: "picture", src, label: name || "Picture", height: 240, key: `picture ${key}`, action: act(() => { big = {src, name} })}]);
const pictures = i => (i.pictures || []).map(p => image(`${place()}/${encodeURIComponent(p.id)}`, p.name, `${i.id} ${p.id}`));
// The files that can't be shown. As many go as are shown, because two can have the same name.
function unseen(i) {
  const files = [...(i.files || [])];
  for (const p of i.pictures || []) { const n = files.indexOf(p.name); if (n >= 0) files.splice(n, 1) }
  return files;
}
// A picture that starts here in a text, as ![name](address "title"): {name, to, end}.
function pictured(s, at) {
  const mid = s.indexOf("](", at + 2);
  if (mid < 0) return null;
  const name = s.slice(at + 2, mid);
  let i = mid + 2, to = "";
  if (s[i] === "<") {
    const end = s.indexOf(">", i);
    if (end < 0) return null;
    to = s.slice(i + 1, end); i = end + 1;
  } else {
    let deep = 0;
    while (i < s.length && s[i] !== " " && (s[i] !== ")" || deep > 0)) { if (s[i] === "(") deep++; if (s[i] === ")") deep--; i++ }
    to = s.slice(mid + 2, i);
  }
  const end = s.indexOf(")", i), title = s.slice(i, end).trim();
  if (end < 0 || !to || title && !["\"", "'"].includes(title[0])) return null;
  return {name, to, end: end + 1};
}
// Where the page gets it from, or nothing if it can't be shown.
function source(to) {
  const ending = to.split("#")[0].split("?")[0].split(".").pop().toLowerCase(), fine = ["png", "jpg", "jpeg", "gif"].includes(ending);
  if (to.startsWith("https://")) return fine || !["svg", "webp", "avif", "mp4", "webm", "mov", "mp3", "wav", "pdf"].includes(ending) ? {src: to, from: to.slice(8).split("/")[0]} : null;
  let path = to.startsWith("file://") ? to.slice(7) : to;
  if (!fine || path.includes("://") || path.startsWith("//") || path.startsWith("data:")) return null;
  try { path = decodeURIComponent(path) } catch (e) { /* Then the name has a % in it. */ }
  return {src: `${place()}?path=${encodeURIComponent(path)}`};
}
// What an agent wrote, with its pictures where they belong. Code and tables stay as they are.
function written(s, mark, id) {
  const words = t => ({type: "markdown", text: t, mark});
  if (!s.includes("![")) return [words(s)];
  const out = [];
  let fence = "", plain = [], n = 0;
  const flush = () => { const t = plain.join("\n"); if (t.trim()) out.push(words(t)); plain = [] };
  for (const line of s.split("\n")) {
    const bare = line.trim(), marks = bare.startsWith("```") ? "```" : bare.startsWith("~~~") ? "~~~" : "";
    if (marks && (!fence || fence === marks)) { fence = fence ? "" : marks; plain.push(line); continue }
    if (fence || line.startsWith("    ") || bare.startsWith("|")) { plain.push(line); continue }
    let rest = line, from = 0;
    while (true) {
      const at = rest.indexOf("![", from);
      if (at < 0) break;
      const p = rest.slice(0, at).split("`").length % 2 === 1 && rest[at - 1] !== "[" && pictured(rest, at), of = p && source(p.to);
      if (!of) { from = at + 2; continue }
      // A picture in a list leaves no empty point behind.
      const before = rest.slice(0, at);
      if (!["", "-", "*", ">"].includes(before.trim())) plain.push(before);
      flush();
      const key = `${id} ${n++}`;
      // A site learns from it that someone looks, and an address can carry what the agent read. So nobody goes there unasked.
      out.push(of.from && !wanted[of.src] ? row([small(`Show the picture from ${of.from.slice(0, 60)}`, () => { wanted[of.src] = true }, false, `from ${key}`)]) : image(of.src, p.name, key));
      rest = rest.slice(p.end); from = 0;
    }
    if (rest.trim() || rest === line) plain.push(rest);
  }
  flush();
  return out;
}
function picturePage() {
  return [
    head(big.name || "Picture", state.on.head && state.on.head.title, button("Back", () => { big = null })),
    {type: "picture", src: big.src, label: big.name || "Picture"}
  ];
}

function answer(i, body) { tell(state.on.id, "answer", {item: i.id, ...body}); picked = {} }
// Some agents hear why with the refusal, and others with a message after it.
function instead(i, text) {
  if (!text) return;
  if (i.advice) answer(i, {decision: "decline", text}); else { tell(state.on.id, "answer", {item: i.id, decision: "decline"}, "answer", ["send", {text, how: "auto"}]); picked = {} }
}
function sending(i) { return Object.values(state.sent).some(s => s.what === "answer" && s.body.item === i.id && !s.error) }
// What was asked and is over.
function asked(i) {
  const said = (i.answers || []).join(", ");
  return row([
    icon(i.ask === "approval" ? "shield" : "circle-help", "muted", 14),
    muted(i.ask === "approval" ? `${DECIDED[i.decided] || "Asked to"} ${ABOUT[i.about] || "go on"}${i.text ? `: ${i.text.split("\n")[0]}` : ""}` : `${i.questions.map(q => q.question).join(" ")}${said ? ` You answered: ${said}` : ""}`, {width: "fill", lines: 3})
  ], {gap: 8, pad: [0, 8], align: "start"});
}
const ABOUT = {command: "run a command", "file-change": "change files", "file-read": "read a file", file_change: "change files", file_read: "read a file"};
const DECIDED = {accept: "Allowed to", acceptForSession: "Allowed for this session to", acceptAlways: "Always allowed to", decline: "Not allowed to", cancel: "Not allowed to"};
const MAY = [{decision: "accept", label: "Allow once"}, {decision: "acceptForSession", label: "Allow for this session"}, {decision: "decline", label: "Refuse"}];
// What it waits for, where one otherwise writes.
function ask(i) {
  if (sending(i)) return [muted("Sending your answer.", {pad: [8, 0]})];
  if (i.ask === "approval") {
    const may = i.options.length ? i.options : MAY;
    return [
      row([icon("shield", "warn", 18), text(`It wants to ${ABOUT[i.about] || "do something that needs your approval"}`, {bold: true, width: "fill"})]),
      i.why && text(i.why), i.text && code(i.text.slice(0, 1500), ""),
      ...may.filter(o => o.warning).map(o => muted(`${o.label}: ${o.warning}`)),
      chips(may.map(o => button(o.label, () => answer(i, {decision: o.decision}), o.decision === "accept", i.id))),
      row([{type: "input", name: "instead", lines: 4, send: true, width: "fill", placeholder: "Or say what it should do instead"}, round(icon("arrow-up", "text", 18), "Refuse, and say this", f => instead(i, (f.instead || "").trim()))], {gap: 8, align: "end"})
    ];
  }
  // One at a time, so that all of it fits.
  const n = Math.min(picked.at || 0, i.questions.length - 1), q = i.questions[n], key = `${i.id} ${n}`;
  const chosen = m => picked[`${i.id} ${m}`] || [], own = m => (picked[`own ${i.id} ${m}`] || "").trim();
  const keep = form => { if (form.own !== undefined) picked[`own ${key}`] = form.own };
  const go = to => form => { keep(form); picked = {...picked, at: to, missing: false} };
  const next = form => {
    keep(form);
    if (!own(n) && !chosen(n).length) { picked.missing = true; return }
    if (n + 1 < i.questions.length) return go(n + 1)(form);
    const answers = {};
    i.questions.forEach((q, m) => {
      if (q.many) answers[q.id] = own(m) ? [...chosen(m), own(m)] : chosen(m);
      else answers[q.id] = own(m) || chosen(m)[0];
    });
    answer(i, {answers});
  };
  return [
    row([icon("circle-help", "warn", 18), text(q.question || q.title, {bold: true, width: "fill"}), i.questions.length > 1 && muted(`${n + 1} of ${i.questions.length}`)], {align: "start"}),
    q.many && q.options.length > 0 && muted("Choose any that fit."),
    q.options.length > 0 && col(q.options.map(o => {
      const on = chosen(n).includes(o.value);
      return row([icon(q.many ? on ? "square-check" : "square" : on ? "circle-check" : "circle", on ? "accent" : "muted", 18), col([text(o.label), o.about && muted(o.about)], {gap: 1, width: "fill"})],
        {pad: [7, 12], radius: 10, fill: on ? "accent/12" : "clear", border: on ? "accent" : "edge", key: `option ${key} ${o.label}`, action: act(form => { keep(form); const all = chosen(n); picked[key] = all.includes(o.value) ? all.filter(x => x !== o.value) : q.many ? [...all, o.value] : [o.value]; picked.missing = false })});
    }), {gap: 6}),
    (q.own || !q.options.length) && {type: "input", name: "own", value: picked[`own ${key}`] || "", placeholder: q.options.length ? "Or in your own words" : "Your answer", lines: 4, send: true},
    picked.missing && text("Choose or write an answer first.", {size: 13, color: "warn"}),
    row([button(n + 1 < i.questions.length ? "Next" : "Answer", next, true, key), n > 0 && button("Back", go(n - 1), false, key)])
  ];
}

function quiet(name, label, i, f) { return row([icon(name, "muted", 14), i.end === "last" && muted(label)], {gap: 5, pad: [5, 8], radius: 999, width: "fit", label: `${label} to this answer`.replace("Fork to", "Fork from"), key: `${label} ${i.id}`, action: act(f)}) }
// The beginning of an answer, to say something about it.
function quote(i) {
  const said = (i.text || "").trim().split("\n```")[0].split("\n").filter(l => l.trim()).slice(0, 3).join("\n").slice(0, 400);
  state.drafts[state.on.id] = `${said.split("\n").map(l => `> ${l}`).join("\n")}\n\n${state.drafts[state.on.id] || ""}`;
}
// Go back to before this message, if nothing goes on now.
const undoes = i => i.back && !i.more && !state.on.head.run && row([icon("pencil", "muted", 14)], {pad: 8, radius: 999, width: "fit", label: "Edit from here", key: `back ${i.id}`, action: act(() => { menu = "back"; state.on.back = i.id })});
function shown(i) {
  if (i.k === "user") return bubble([
    i.by === "agent" && muted("From another agent"),
    ...wrote(i.text || "", null, i.mark), i.more && muted("And more, in T3 Code."),
    ...pictures(i),
    unseen(i).length > 0 && muted(`With ${unseen(i).join(", ")}`),
    i.waits && row([icon("clock", "muted", 14), muted("Waits for its turn", {width: "fill"}), small("Now", () => tell(state.on.id, "hurry", {item: i.id}), false, `now ${i.id}`),
      !i.more && sign("pencil", "Change it", () => { const o = state.on; if (!o.edits) o.had = state.drafts[o.id]; o.edits = i.id; state.drafts[o.id] = i.text }, {key: `edit ${i.id}`}), sign("x", "Don't send", () => tell(state.on.id, "unqueue", {item: i.id}), {key: `unqueue ${i.id}`})], {gap: 6})
  ], i.waits ? {fill: "clear", border: "edge"} : {}, undoes(i));
  if (i.k === "says") return col([
    ...written(i.text || "", i.mark, i.id),
    i.more && !i.live && (output(i) || row([button("Show all of it", () => look(i), false, i.id)])),
    // Without words on all but the last, because every answer has these.
    i.end && row([quiet("reply", "Reply", i, () => quote(i)), quiet("git-branch", "Fork", i, () => tell(state.on.id, "fork", {item: i.id})), i.at && muted(ago(i.at))], {gap: 4})
  ], {gap: 6});
  if (i.k === "plan") {
    // What it's called stands in for a heading of our own.
    const [first, ...rest] = (i.text || "").trim().split("\n"), named = first.startsWith("# ");
    return card([
    row([icon("list", "blue", 18), text(named ? first.slice(2).replaceAll("`", "").replaceAll("**", "") : "The plan", {size: named ? 18 : 15, bold: true, width: "fill"})]), {type: "markdown", text: named ? rest.join("\n") : i.text || "", mark: i.mark},
    i.more && (output(i) || row([button("Show all of it", () => look(i), false, i.id)]))
    ]);
  }
  // In a turn that is over, nothing goes on any more.
  if (i.k === "todo") return card(i.steps.map(s => row([
    icon(s.state === "done" ? "circle-check" : "square", s.state === "done" ? "good" : "muted", 14),
    text(s.text, {size: 13, width: "fill", bold: s.state === "runs" && !i.over, ...(s.state === "done" ? {color: "muted"} : {})})
  ], {gap: 8, align: "start"})), {gap: 6});
  if (i.k === "ask") return asked(i);
  if (i.unsure) return row([icon("file-text", "muted", 14), muted("The folder changed meanwhile"), icon("chevron-right", "muted", 14)], {gap: 8, pad: [6, 8], radius: 8, key: `changed ${i.id}`, action: act(() => changes(i.id))});
  if (i.k === "changed") return row([
    icon("file-text", "muted", 16), text(`Changed ${plural(i.count, "file")}`, {size: 13}), i.plus !== undefined && text(`+${i.plus}`, {size: 13, color: "good"}), i.plus !== undefined && text(`-${i.minus}`, {size: 13, color: "bad"}),
    muted(i.files.map(f => f.split("/").pop()).join(", "), {lines: 1, width: "fill"}), icon("chevron-right", "muted", 14)
  ], {pad: [8, 12], radius: 10, border: "edge", key: `changed ${i.id}`, action: act(() => changes(i.id))});
  if (i.k === "error") return row([icon("circle-alert", "bad"), text(i.text || "Something went wrong.", {color: "bad", width: "fill"})], {align: "start"});
  return muted(i.text || "", {align: "center", ...(i.open ? {color: "warn"} : {})});
}

const ACCESS = [["approval-required", "Ask first"], ["auto-accept-edits", "Edit freely"], ["auto", "Automatic"], ["full-access", "Full access"]];
const access = a => (ACCESS.find(x => x[0] === a) || ["", a || "Access"])[1];

function outgoing(id) {
  return Object.keys(state.sent).filter(k => state.sent[k].what === "send" && state.sent[k].thread === id).map(k => {
    const s = state.sent[k], lost = s.error || !s.done && now() - s.at > 2 * MINUTE;
    return bubble([
      ...wrote(s.body.text, lost ? null : {color: "muted"}),
      s.body.files && s.body.files.length > 0 && muted(`With ${s.body.files.map(f => f.name).join(", ")}`),
      lost ? col([text(s.error || "There was no answer to this.", {size: 13, color: "bad"}), row([button("Try again", () => carry(k), false, k), button("Take it back", () => { state.drafts[id] = s.body.text; setFiles(id, [...(s.body.files || []).map(f => ({...f, id: f.place, state: "here"})), ...filesOf(id)]); delete state.sent[k] }, false, k)])], {gap: 6}) : muted("Sending")
    ]);
  });
}

// What was being written before a waiting message was changed is there again.
function edited(o) {
  if (!o.edits) return;
  if (o.had) state.drafts[o.id] = o.had; else delete state.drafts[o.id];
  delete o.edits; delete o.had;
}

function threadPage() {
  const o = state.on, h = o.head, t = state.threads[o.id] || {}, going = !!(h && h.run);
  const groups = grouped(o.items, h && h.past), title = (h && h.title) || t.title || "Thread";
  const p = project((h && h.project) || t.project);
  // The last place that has the words that someone searched for.
  const hit = o.words && groups.findLast(g => o.sought ? g.id === o.sought : g.item && (!o.by || (o.by === "user") === (g.item.k === "user")) && (g.item.text || "").toLowerCase().includes(o.words)), sought = hit && hit.id;
  const inside = [p && p.title, h && h.branch].filter(x => x).join(", "), up = parent();
  return {type: "box", follow: `${o.id} ${o.nth}`, max: 860, gap: 16, children: [
    col([text(title, {size: 24}), inside && muted(inside),
      up && row([icon("chevron-left", "muted", 14), muted(`Side chat of ${quoted(up)}`, {lines: 1})], {gap: 6, pad: [4, 0], radius: 10, width: "fit", key: `up ${o.id}`, action: act(() => open(up))})], {gap: 2, pad: [0, 0, 8, 0]}),
    o.earlier && o.items.length > 0 && row([button("What came before", () => { page = "past"; more("past", `threads/${encodeURIComponent(o.id)}/before/${o.items[0].id}`, {}) })], {justify: "center"}),
    !h && !o.error && muted("Getting the conversation."),
    ...groups.map((g, n) => {
      return g.over ? turn(g) : g.work ? work(g, n === groups.length - 1, going) : shown(g.item && g.id === sought ? {...g.item, mark: o.words} : g.item);
    }),
    ...outgoing(o.id),
    Object.values(state.sent).some(s => s.what === "side" && s.thread === o.id && !s.error && !lostSide(s)) && muted("Starting a side chat"),
    going && !o.items.some(i => i.k === "ask" && i.open) && text(`Working${minutes(h.run.since)}`, {size: 13, color: "blue"}),
    o.error && row([icon("wifi", "warn"), text(o.error, {color: "warn", width: "fill"})]),
    ...failed(),
    h && !o.gone ? composer(o, h, title, inside, going) : row([sign("chevron-left", up ? "Back to its thread" : "All threads", leave), text(title, {size: 13, bold: true, lines: 1, width: "fill"})], {foot: true, gap: 8})
  ]};
}
function quoted(id) { const t = state.threads[id]; return t && t.title ? `"${t.title}"` : "another thread" }
// The side chats of a thread are one line, which opens.
function sidesLine(all) {
  const asks = all.some(t => t.state === "asks"), news = all.filter(t => t.unread).length;
  return row([icon("message-circle", asks ? "warn" : "muted", 14),
    text(asks ? "A side chat needs you" : `${plural(all.length, "side chat")}${news ? `, ${news} new` : ""}`, {size: 13, color: asks ? "warn" : news ? "good" : "muted"}),
    icon(menu === "sides" ? "chevron-down" : "chevron-up", "muted", 12)
  ], {gap: 6, pad: [4, 8], radius: 999, width: "fit", key: `sides ${topic()}`, action: act(() => { menu = menu === "sides" ? "" : "sides" })});
}
function sidesCard(all) {
  return card(all.map(t => row([
    row([col([text(t.title || "Untitled", {lines: 1, bold: !!t.unread}), muted([under(t), ago(t.at)].filter(x => x).join(", "), {lines: 1, color: t.state === "asks" ? "warn" : t.state === "works" ? "blue" : "muted"})], {gap: 1, width: "fill"})],
      {width: "fill", pad: [8, 10], radius: 10, key: `open ${t.id}`, action: act(() => open(t.id))}),
    sign("trash-2", `Delete ${t.title || "Untitled"}`, () => { menu = `drop ${t.id}` }, {key: `drop ${t.id}`})
  ], {gap: 4})), {gap: 0, pad: 6, fill: "raised"});
}
function composer(o, h, title, inside, going) {
  const beside = sides(o.id), up = parent(), again = unasked[o.id] || {text: "", files: []}, drops = beside.find(t => menu === `drop ${t.id}`);
  const id = o.id, asks = o.items.find(i => i.k === "ask" && i.open), w = h.with || {}, on = !going && !!(h.stopped || h.held);
  const raised = (children, gap) => card(children, {gap: gap || 12, fill: "raised"});
  return col([
    menu === "sides" && beside.length > 0 && sidesCard(beside),
    drops && raised([
      text(`Delete the side chat "${drops.title}" for good?`, {bold: true}),
      chips([small("Delete it", () => { tell(drops.id, "delete", {}); menu = "" }, true, drops.id), small("Cancel", () => { menu = "sides" })])
    ], 10),
    menu === "side" && raised([
      text("Ask something on the side", {bold: true}), muted("It knows this conversation. What you say there stays out of here."),
      again.files.length > 0 && muted(`With ${again.files.map(f => f.name).join(", ")}`),
      row([{type: "input", name: "aside", lines: 4, value: again.text, placeholder: "What do you want to know?", focus: true, send: true, width: "fill"}, button("Ask", f => { if ((f.aside || "").trim() || again.files.length) askAside((f.aside || "").trim(), again.files) }, true), button("Cancel", () => { menu = ""; delete unasked[id] })])
    ], 10),
    menu === "more" && moreCard(id, h, title, inside),
    menu === "access" && raised([muted("What it may do without asking you"), chips(ACCESS.map(([a, label]) => chip(label, a === h.access, () => { tell(id, "access", {access: a}); h.access = a; menu = "" })))], 10),
    menu === "model" && raised([
      ...(extra && extra.got && extra.got.agents ? picker(extra.got, h.model || {}, m => { tell(id, "model", {model: m}); h.model = m; h.with = {model: calls(extra.got, m)} }) : [muted((extra && extra.error) || "Asking which there are.")]),
      muted("The next message goes to this one.")
    ]),
    menu === "back" && raised([
      text("Go back to before this message?", {bold: true}),
      muted(`"${firstLine(o.items.find(i => i.id === o.back))}"`, {lines: 1, color: "text"}),
      muted("What came after it goes away, and it comes back here so that you can write it differently."),
      chips([
        small("Go back", () => rewind(o, false), true),
        (o.items.find(i => i.id === o.back) || {}).back === "files" && small("Also take back all changes to files", () => rewind(o, true)),
        small("Cancel", () => { menu = "" })
      ])
    ], 10),
    menu === "delete" && raised([
      text("Delete this thread for good?", {bold: true}), !up && muted(`${beside.length ? "Its side chats go too. " : ""}Archive only puts it out of sight.`),
      chips([small("Delete it", () => tell(id, "delete", {}), true), small("Cancel", () => { menu = "" })])
    ], 10),
    o.edits && row([icon("pencil", "muted", 14), muted("Changing a message that waits", {width: "fill"}), small("Cancel", () => edited(o), false, "edits")], {gap: 8, pad: [0, 8]}),
    beside.length > 0 && sidesLine(beside),
    // Its title is far up by now.
    row([
      sign("chevron-left", up ? "Back to its thread" : "All threads", leave),
      going && asks && row([icon("circle-help", "warn", 14)], {width: "fit", label: "Waits for you"}),
      text(title, {size: 13, bold: true, lines: 1, width: "fill"}),
      asks && going && small("Stop", () => tell(id, "stop", {})),
      sign("terminal", "Terminal", () => openShell("term-1")), sign("file-text", "What changed", () => changes("")), sign("ellipsis", "More", () => { menu = menu === "more" ? "" : "more" })
    ], {gap: 6}),
    ...(asks || o.edits ? [] : attached(o.id)),
    ...(asks ? [card(ask(asks), {border: "warn", fill: "surface", gap: 10})] : [
      row([
        {type: "input", name: "text", lines: 8, send: true, focus: true, width: "fill", value: state.drafts[id] || "", placeholder: going ? "Say something while it works" : on ? "Say something, or let it go on" : "What should it do next?"},
        going && round(full, "Stop", () => tell(id, "stop", {})), round(icon(o.edits || !on || filesOf(id).length ? "arrow-up" : "play", "text", 18), o.edits || !on || filesOf(id).length ? "Send" : "Go on", () => send("auto"), true)
      ], {gap: 8, align: "end"}),
      row([
        !o.edits && sign("paperclip", "Add files", choosing),
        opens([w.model || "Model", w.effort].filter(x => x).join(", "), "model", "cpu", models), opens(access(h.access), "access", "shield"),
        h.plan && chip("Plans first", true, () => plan(id, h)),
        going && row([sign("clock", "Queue", () => send("queue"))], {width: "fill", justify: "end"})
      ], {gap: 0, height: 34})
    ])
  ], {foot: true, gap: 8, pad: [4, 0, 0, 0]});
}
function rewind(o, files) {
  const i = o.items.find(i => i.id === o.back);
  menu = "";
  if (i) state.sent[tell(o.id, "back", {item: i.id, files})].text = i.text;
}
function plan(id, h) { tell(id, "plan", {on: !h.plan}); h.plan = !h.plan }
function moreCard(id, h, title, inside) {
  return card([
    muted([inside, h.folder].filter(x => x).join("\n")),
    chips([
      // It comes and goes with its thread.
      ...(parent() ? [] : [...doings(id, {...(state.threads[id] || {}), settled: h.settled, pinned: h.pinned}, back), chip("Side chat", false, () => { menu = "side" }, "message-circle")]),
      chip("Delete", false, () => { menu = "delete" }, "trash-2"),
      chip("New title", false, () => { tell(id, "retitle", {}); menu = "" }, "sparkles"),
      chip("Plan first", h.plan, () => plan(id, h), "list")
    ]),
    row([{type: "input", name: "words", placeholder: "Find in this thread", width: "fill"}, button("Find", f => { if (f.words.trim()) seek(f.words.trim()) })]),
    row([{type: "input", name: "title", value: title, width: "fill"}, button("Rename", f => { if (f.title.trim() && f.title.trim() !== title) { tell(id, "rename", {title: f.title.trim()}); menu = "" } })])
  ], {gap: 12, fill: "raised"});
}

// ---- Words in one thread

function seek(words) { page = "found"; more("seek", `threads/${encodeURIComponent(state.on.id)}/find?q=${encodeURIComponent(words)}`, {words, within: true}) }
function goTo(f, words) {
  const o = state.on;
  // To what is here already, or to a page of what came before.
  if (o.items.some(i => i.id === f.item) || !f.next) {
    o.words = words.toLowerCase(); o.sought = f.item; o.nth = ++opened;
    page = "thread"; extra = null; follow();
    return;
  }
  page = "past";
  more("past", `threads/${encodeURIComponent(o.id)}/before/${f.next}`, {words, sought: f.item});
}
function withinPage(x) {
  const found = (x.got && x.got.found) || [], low = x.words.toLowerCase();
  return [
    head(`"${x.words}"`, `In ${(state.on.head && state.on.head.title) || "this thread"}`, button("Back", () => { page = "thread"; extra = null; follow() })),
    row([{type: "input", name: "words", value: x.words, width: "fill"}, button("Find", f => { if (f.words.trim()) seek(f.words.trim()) })]),
    found.length > 0 && col(found.map(f => row([icon(f.by === "user" ? "user" : "message-circle", "muted", 18),
      {type: "text", size: 13, color: "muted", lines: 2, width: "fill", spans: [{text: f.by === "user" ? "You: " : "The agent: "}, ...marked(f.text.split("\n").join(" "), low)]}
    ], {pad: [10, 12], radius: 10, align: "start", key: `go to ${f.item}`, action: act(() => goTo(f, x.words))})), {gap: 0, pad: 4, radius: 16, fill: "card", border: "edge"}),
    x.error ? text(x.error, {color: "bad"}) : !x.got ? muted("Looking through all of it.") : found.length === 0 ? muted(x.got.more ? "Not in the part of it that was looked through. It goes back even further." : "Nobody said that here.") : x.got.more && muted("There may be more, further back.")
  ];
}

// ---- What a terminal shows

const KEYS = [["Ctrl+C", "ctrl-c"], ["Tab", "tab"], ["Up", "up"], ["Down", "down"], ["Esc", "escape"]];
const MORE = [["Enter", "enter"], ["Left", "left"], ["Right", "right"], ["Ctrl+D", "ctrl-d"], ["Ctrl+Z", "ctrl-z"], ["Ctrl+R", "ctrl-r"], ["Ctrl+L", "ctrl-l"], ["Ctrl+U", "ctrl-u"], ["Backspace", "backspace"], ["Page up", "page-up"], ["Page down", "page-down"], ["Home", "home"], ["End", "end"]];
const SMALL = {size: 13, mono: true};
function shellLine(s, l, n, live) {
  if (!live || n !== s.pen[0]) return l ? {type: "text", ...SMALL, ...(l.spans ? {spans: l.spans} : {text: l.text || " "})} : text(" ", SMALL);
  // Where the next letter goes.
  const out = [];
  let left = s.pen[1];
  for (const p of l ? l.spans || [{text: l.text}] : []) {
    const all = Array.from(p.text);
    if (left < 0 || left >= all.length) { out.push(p); left -= left < 0 ? 0 : all.length; continue }
    out.push({...p, text: all.slice(0, left).join("")}, all[left] === " " ? {text: "█", color: "accent"} : {text: all[left], color: "accent"}, {...p, text: all.slice(left + 1).join("")});
    left = -1;
  }
  if (left >= 0) out.push({text: `${" ".repeat(left)}█`, color: "accent"});
  return {type: "text", ...SMALL, spans: out.filter(p => p.text)};
}
function terminalPage() {
  const s = state.shell, a = s.about || {}, all = (a.all || []).filter(t => t.open || t.name === s.name), live = a.state === "running" && !s.shut;
  const byNumber = new Map(s.lines.map(l => [l.n, l])), lines = [];
  for (let n = s.from; n < s.end; n++) lines.push(shellLine(s, byNumber.get(n), n, live));
  const number = t => t.name.startsWith("term-") ? t.name.slice(5) : "", name = t => t.label || `Terminal ${number(t)}`.trim();
  // Two that run the same need their numbers.
  const called = t => all.filter(o => name(o) === name(t)).length > 1 ? `${name(t)} ${number(t)}` : name(t);
  let free = 1;
  while ((a.all || []).some(t => t.name === `term-${free}`) || s.name === `term-${free}`) free++;
  const press = ([label, key]) => small(label, f => type(f.line || "", key), false, `key ${s.name}`);
  const over = s.shut ? "This terminal is closed." : a.state === "exited" ? `It ended${a.code ? ` with code ${a.code}` : ""}.` : a.state === "error" ? a.why || "It couldn't start." : "";
  return {type: "box", follow: `terminal ${s.name} ${s.nth}`, max: 1000, gap: 12, children: [
    lines.length > 0 && {type: "box", gap: 0, pad: [12, 14], radius: 12, fill: "surface", border: "edge", children: lines},
    lines.length === 0 && !over && !s.error && muted("Opening a terminal."),
    over && row([icon("circle-alert", "muted"), text(over, {width: "fill"}), button(s.shut ? "Open one" : "Start again", begins, true, s.name)]),
    s.error && row([icon("triangle-alert", "warn"), text(s.error, {color: "warn", width: "fill"})]),
    col([
      menu === "keys" && card([
        chips(MORE.map(press)),
        a.busy ? muted("Something still runs in it. Closing it ends that too.") : null,
        chips([small("Close this terminal", () => { menu = ""; s.shut = true; tell(s.thread, `terminal/${encodeURIComponent(s.name)}/close`, {}, "close") }, false, s.name)])
      ], {gap: 12, fill: "raised"}),
      row([
        sign("chevron-left", "Back to the thread", () => { page = "thread"; menu = ""; state.shell = null; follow() }),
        a.busy && text("Running", {size: 13, color: "blue", width: "fit"}),
        {type: "box", flow: "wrap", gap: 6, width: "fill", children: (all.length ? all : [{name: s.name, label: a.label}]).map(t => chip(called(t), t.name === s.name, () => { if (t.name !== s.name) openShell(t.name) }, "", true))},
        sign("plus", "Another terminal", () => openShell(`term-${free}`))
      ], {gap: 6}),
      live && row([
        {type: "input", name: "line", lines: 6, send: true, focus: true, width: "fill", value: s.line, placeholder: a.busy ? "Type to what runs" : "Type a command"},
        round(icon("arrow-up", "text", 18), "Enter", f => type(f.line || "", "enter"), true)
      ], {gap: 8, align: "end"}),
      live && chips([...KEYS.map(press), opens("More", "keys", "ellipsis")])
    ], {foot: true, gap: 8, pad: [4, 0, 0, 0]})
  ]};
}

function pastPage() {
  const x = extra || {}, items = (x.got && x.got.items) || [];
  const id = state.on.id, words = (x.words || "").toLowerCase();
  return {type: "box", ...(words ? {follow: `past ${x.tag}`} : {}), max: 860, gap: 16, children: [
    head("Before that", state.on.head && state.on.head.title, button("Back to now", () => { page = "thread"; extra = null })),
    x.got && x.got.earlier && items.length > 0 && row([button("Further back", () => more("past", `threads/${encodeURIComponent(id)}/before/${items[0].id}`, {}))], {justify: "center"}),
    !x.got && muted(x.error || "Getting it."),
    // Only looking: what is folded out takes the one place that this page has.
    ...grouped(items, null).map(g => g.work ? muted(summary(g.work), {pad: [0, 8]}) : shown(g.item.k === "changed" && !g.item.unsure ? {k: "note", text: `Changed ${plural(g.item.count, "file")}${g.item.plus === undefined ? "" : `, +${g.item.plus} -${g.item.minus}`}`} : {...g.item, more: false, ...(words && g.id === x.sought ? {mark: words} : {})}))
  ]};
}

function changes(item) { page = "changes"; more("changes", `threads/${encodeURIComponent(state.on.id)}/changes${item ? `?item=${item}` : ""}`, {item}) }
function changesPage() {
  const x = extra || {}, id = state.on.id, same = c => c.files.map(f => `${f.path} ${f.plus} ${f.minus}`).join();
  // Before anything is committed, the branch has nothing else.
  const all = ((x.got && x.got.changes) || []).filter((c, n, all) => n === 0 || same(c) !== same(all[0]));
  const files = x.got && x.got.changes.length ? x.got.changes[0].files : [], sum = name => files.reduce((n, f) => n + f[name], 0);
  // Of many, first which ones.
  const few = all.reduce((n, c) => n + c.files.length, 0) < 2;
  const only = path => {
    const q = [x.item && `item=${x.item}`, `file=${encodeURIComponent(path)}`].filter(p => p).join("&");
    more("changes", `threads/${encodeURIComponent(id)}/changes?${q}`, {item: x.item, got: x.got, file: path});
  };
  return [
    head("Changes", state.on.head && state.on.head.title, all.length > 0 && text(`+${sum("plus")}`, {color: "good"}), all.length > 0 && text(`-${sum("minus")}`, {color: "bad"}), button("Back", () => { page = "thread"; extra = null })),
    !x.got && muted(x.error || "Comparing the files."),
    x.got && x.error && text(x.error, {color: "bad"}),
    x.got && all.every(c => c.files.length === 0) && muted("Nothing has changed."),
    ...all.filter(c => c.files.length).map(c => col([
      row([text(c.title, {size: 18, bold: true, width: "fill"}), muted(`${plural(c.files.length + (c.more || 0), "file")}${c.cut ? ", and more than T3 Code shows" : ""}`)]),
      ...c.files.map(f => {
        const key = `${c.title} ${f.path}`, open = f.diff !== undefined && (unfolded[key] === undefined ? few : unfolded[key]);
        return card([
          row([icon(open ? "chevron-down" : "chevron-right", "muted", 14), text(f.path, {size: 13, mono: true, width: "fill"}), f.how && muted(f.how), text(`+${f.plus}`, {size: 13, color: "good"}), text(`-${f.minus}`, {size: 13, color: "bad"})],
            {gap: 8, key: `file ${key}`, action: act(() => { if (f.diff === undefined) { unfolded[key] = true; only(f.path) } else unfolded[key] = !open })}),
          open && f.diff && code(f.diff, `diff ${ending(f.path)}`), open && !f.diff && muted("Nothing in it to show."), open && f.cut && muted("The rest of this file is too long for here.")
        ], {pad: 12, gap: 8});
      })
    ], {gap: 10}))
  ];
}

// ---- New threads, and which model

// The computer that a project is on.
function machine(id) { const p = project(id); return p ? p.machine : (state.machines[0] || {name: ""}).name }
function models() { more("agents", `agents?on=${encodeURIComponent(machine(state.on ? state.on.head.project : state.project))}`, {}) }
// With `on`, the thread that is being written goes to another project. What someone chose for it
// themselves stays, above all what it may do. The rest is what is usual there.
function compose(id, on) {
  const mine = on && fresh.mine || {}, before = machine(state.project);
  state.project = id || (project(state.project) ? state.project : (state.projects[0] || {id: ""}).id);
  page = "new"; state.on = null; hears = ""; menu = "";
  const u = state.usual[state.project] || state.usual.any || {};
  // Another computer may not have that model.
  if (machine(state.project) !== before) {
    delete mine.model;
    setFiles("new", filesOf("new").map(f => ({...f, state: "failed", why: `It went to ${before}. Add it once more`})));
  }
  fresh = {access: u.access || "", plan: false, where: u.where || "folder", model: u.model || null, ...mine, mine, branch: "", branches: null};
  models();
  if (fresh.where === "worktree") branches();
}
function choose(what) { fresh = {...fresh, ...what, mine: {...(fresh.mine || {}), ...what}} }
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
    col([muted("Model"), chips([
      ...agent.models.filter((m, n) => n < 6 || m === model || unfolded.models).map(m => chip(m.name, m === model, () => choose({instance: agent.instance, model: m.model, options: []}))),
      agent.models.length > 6 && !unfolded.models && chip("More models", false, () => { unfolded.models = true }, "ellipsis", true)
    ])], {gap: 6}),
    ...((model && model.options) || []).filter(o => o.choices.length > 1).map(o => col([muted(o.label), chips(o.choices.map(c => chip(c.label, c.id === value(o), () => choose({...now, options: [...(now.options || []).filter(x => x.id !== o.id), {id: o.id, value: c.id}]}))))], {gap: 6}))
  ];
}
function start() {
  const words = (state.drafts.new || "").trim(), got = extra && extra.got;
  const model = fresh.model || (got && usualModel(got));
  if (!words && !filesOf("new").length) return;
  if (!model || !state.project) { fresh.tried = true; return }
  const files = ready("new");
  if (!files) return;
  const body = {project: state.project, text: words, files, model, access: fresh.access || (got && got.access) || "approval-required", plan: fresh.plan, where: fresh.where};
  if (fresh.where === "worktree" && fresh.branch) body.branch = fresh.branch;
  state.usual[state.project] = state.usual.any = {model, access: body.access, where: body.where};
  put("threads", body, "start");
}
function newPage() {
  const got = extra && extra.got && extra.got.agents ? extra.got : null, model = fresh.model || (got && usualModel(got));
  const going = Object.keys(state.sent).filter(id => state.sent[id].what === "start" && !state.sent[id].asked).pop();
  const s = going && state.sent[going], p = project(state.project);
  const may = fresh.access || (got && got.access) || "approval-required", copy = fresh.where === "worktree";
  const titled = p => state.machines.length > 1 ? `${p.title} on ${p.machine}` : p.title;
  const choices = {
    project: () => [chips([...state.projects.slice(0, 40).map(x => chip(titled(x), x.id === state.project, () => compose(x.id, true))), chip("Add a project", false, adding, "plus")])],
    model: () => got ? picker(got, model || {}, m => choose({model: m})) : [muted((extra && extra.error) || "Asking which there are.")],
    access: () => [muted("What it may do without asking you"), chips(ACCESS.map(([a, label]) => chip(label, a === may, () => { choose({access: a}); menu = "" })))],
    where: () => [
      muted("A copy keeps its changes apart, in a worktree of its own."),
      chips([
        chip("In the project's folder", !copy, () => { choose({where: "folder"}); menu = "" }, "folder"),
        chip("In a copy of its own", copy, () => { choose({where: "worktree"}); branches() }, "copy")
      ]),
      copy && fresh.branches && fresh.branches.length > 0 && col([muted("Starting from branch"), chips(fresh.branches.slice(0, 24).map(b => chip(b.name, b.name === fresh.branch, () => { fresh.branch = b.name; menu = "" }))), fresh.branchesLeft && muted("There are more in T3 Code.")], {gap: 6})
    ]
  };
  return {type: "box", max: 860, gap: 16, children: [
    head("New thread", p ? `In ${titled(p)}` : "", button("Cancel", back)),
    state.projects.length === 0 && row([text("T3 Code has no projects yet.", {width: "fill"}), button("Add a project", adding, true)]),
    s && s.error && row([icon("circle-alert", "bad"), text(s.error, {color: "bad", width: "fill"}), button("Try again", () => carry(going)), button("Change it", () => { delete state.sent[going] })]),
    got && !model && row([icon("circle-alert", "warn"), text("No agent is ready on that computer. Sign in to one in T3 Code, and it can start.", {color: "warn", width: "fill"}), button("Look again", models)]),
    fresh.tried && !model && !got && row([icon("circle-alert", "warn"), text((extra && extra.error) || "Still asking that computer which agents there are.", {color: "warn", width: "fill"}), button("Ask again", models)]),
    fresh.tried && !state.project && muted("It needs a project to work in."),
    s && !s.error ? muted("Starting it.") : col([
      ...attached("new"),
      row([
        {type: "input", name: "text", lines: 16, height: 106, send: true, focus: true, width: "fill", value: state.drafts.new || "", placeholder: `What should be done${p ? ` in ${p.title}` : ""}?`},
        round(icon("arrow-up", "text", 18), "Start", start, true)
      ], {gap: 8, align: "end"}),
      {type: "box", flow: "wrap", gap: 2, children: [
        p && opens(p ? p.title : "Project", "project", "folder"),
        opens(got && model ? calls(got, model) : "Model", "model", "cpu"), opens(access(may), "access", "shield"),
        opens(copy ? `Own copy${fresh.branch ? ` of ${fresh.branch}` : ""}` : "Project's folder", "where", copy ? "copy" : "house"),
        sign("paperclip", "Add files", choosing),
        chip("Plan first", fresh.plan, () => choose({plan: !fresh.plan}), "list", true)
      ]},
      choices[menu] && card(choices[menu](), {gap: 12})
    ], {gap: 10})
  ]};
}
// ---- Another project

function adding() { page = "add"; browse("~/") }
function browse(path) { state.folder = path; more("folders", `folders?path=${encodeURIComponent(path)}&on=${encodeURIComponent(where())}`, {}) }
function where() { return state.machines.some(m => m.name === fresh.on) ? fresh.on : (state.machines[0] || {name: ""}).name }
function addPage() {
  const x = extra || {}, got = x.got && x.got.folders ? x.got : null, up = got && got.in ? got.in.split("/").slice(0, -1).join("/") : "";
  const going = Object.keys(state.sent).filter(id => state.sent[id].what === "add" && !state.sent[id].asked).pop(), s = going && state.sent[going];
  const add = f => { const folder = (f.folder || "").trim(); if (folder) { state.folder = folder; if (s) delete state.sent[going]; put("projects", {folder, on: where(), create: !!fresh.create}, "add") } };
  return {type: "box", max: 860, gap: 16, children: [
    head("Add a project", "A folder that agents work in", button("Cancel", () => compose("", true))),
    state.machines.length > 1 && chips(state.machines.map(m => chip(m.name, m.name === where(), () => { fresh.on = m.name; browse("~/") }))),
    row([{type: "input", name: "folder", value: state.folder || "", placeholder: "~/Code/shop", focus: true, width: "fill"}, button("Look", f => { const p = (f.folder || "").trim(); browse(p ? p.endsWith("/") ? p : `${p}/` : "~/") }), button("Add it", add, true)]),
    chips([chip("Make the folder if it isn't there", !!fresh.create, () => { fresh.create = !fresh.create }, "folder")]),
    s && s.error ? text(s.error, {color: "bad"}) : s && muted("Adding it."),
    x.error ? muted(x.error) : !got && muted("Looking."),
    got && col([
      up && row([icon("arrow-up"), text(up, {size: 13, color: "muted"})], {pad: [8, 12], radius: 10, key: "up", action: act(() => browse(`${up}/`))}),
      ...got.folders.map(f => row([icon("folder"), text(f.name, {lines: 1, width: "fill"}), icon("chevron-right", "muted", 14)], {pad: [8, 12], radius: 10, key: `folder ${f.path}`, action: act(() => browse(`${f.path}/`))})),
      got.folders.length === 0 && muted("No folders in it.", {pad: [8, 12]}),
      got.more && muted("There are more. Type the path of the one you mean.", {pad: [8, 12]})
    ], {gap: 0, pad: 4, radius: 16, fill: "card", border: "edge"})
  ]};
}
// What people call a model, and how hard it thinks.
function calls(got, now) {
  const a = got.agents.find(a => a.instance === now.instance), m = a && a.models.find(m => m.model === now.model);
  if (!m) return now.model;
  const o = (m.options || []).find(o => o.id.toLowerCase().includes("effort")), v = o && ((now.options || []).find(x => x.id === o.id) || {value: o.usual}).value;
  const c = o && o.choices.find(c => c.id === v);
  return c ? `${m.name}, ${c.label}` : m.name;
}

function view() {
  if (page === "list" || (!state.on && ["thread", "past", "changes", "terminal", "aside"].includes(page))) return listPage();
  if (big && state.on && (page === "thread" || page === "past")) return beside(picturePage());
  if (page === "new") return beside(newPage());
  if (page === "found") return beside(extra && extra.within && state.on ? withinPage(extra) : foundPage());
  if (page === "terminal" && state.shell && state.on) return beside(terminalPage());
  if (page === "add") return beside(addPage());
  if (page === "aside" && state.on) return beside(asidePage());
  if (page === "past") return beside(pastPage());
  if (page === "changes") return beside(changesPage());
  return beside(threadPage());
}

// ---- What the agent and other apps can ask

const brief = t => ({id: t.id, title: t.title, project: (project(t.project) || {title: ""}).title, state: t.state, ...(t.asks ? {asks: t.asks} : {}), last: new Date(t.at).toISOString(), ...(t.unread ? {unread: true} : {}), ...(t.settled ? {settled: true} : {}), ...(t.side ? {side_chat_of: t.side} : {})});
function forIt(id) { state.sent[id].asked = true }
function which(w) {
  const t = state.threads[w.id];
  if (!t) throw new Error("there's no such thread: take an id from `threads`");
  return t.id;
}
function forAgent(what, id, a, why) {
  if (!a) return {error: why};
  if (what === "find") return a;
  // All of one item, or a part of a very long one.
  if (!a.items) return a;
  const items = a.items.map(({id, k, ...rest}) => ({kind: k, ...(k === "ask" || rest.more ? {item: id} : {}), ...rest}));
  return {
    ...(a.head ? {title: a.head.title, working: !!a.head.run} : {}),
    ...(a.earlier && a.items.length ? {left_out: `more came before this: read again with before: "${a.items[0].id}"`} : {}),
    ...(items.some(i => i.more) ? {cut: "what has `more` is only its start: give its item to read all of it"} : {}),
    conversation: items
  };
}
function begin(a, why) {
  const w = waiting;
  waiting = null;
  if (!w) return;
  if (!a) return {error: why};
  const model = (state.usual[w.project] || {}).model || usualModel(a);
  if (!model) return {error: "no agent is ready on that computer"};
  forIt(put("threads", {project: w.project, text: w.text, model, access: (state.usual[w.project] || {}).access || a.access || "approval-required", plan: false, where: w.where}, "start"));
}
const actions = {
  threads: {
    about: "the person's coding threads in T3 Code: the newest 80, of which 30 settled ones. `find` searches all. state is asks (needs the person), works, failed, plan or idle. with: {words, state}, each optional",
    run(w) {
      const words = String((w && w.words) || "").toLowerCase();
      const all = Object.values(state.threads).filter(t => (!w || !w.state || t.state === w.state) && `${t.title} ${(project(t.project) || {title: ""}).title}`.toLowerCase().includes(words)).sort((a, b) => b.at - a.at);
      return {threads: all.map(brief), older: state.older || undefined, projects: state.projects.map(p => ({id: p.id, title: p.title})), problem: state.problem === "pair" ? "not paired with T3 Code: open Threads to see how" : state.problem || undefined};
    }
  },
  read: {
    about: "the end of a thread's conversation. with: {id, before: an item, for what came before it (optional), item: one of its items, for all of that (optional), from: where in it to go on (optional)}",
    run(w) {
      const of = w.item ? `/items/${encodeURIComponent(String(w.item))}?from=${Number(w.from) || 0}` : w.before ? `/before/${encodeURIComponent(String(w.before))}` : "";
      get(`threads/${encodeURIComponent(String(w.id))}${of}`, "agent read");
    }
  },
  find: {about: "search what was said in all threads. with: {words}", run(w) { get(`search?q=${encodeURIComponent(String(w.words))}`, "agent find") }},
  send: {about: "tell the agent of a thread something, or give it work. with: {id, text}", run(w) { forIt(tell(which(w), "send", {text: String(w.text), how: "auto"}, "send")) }},
  start: {
    about: "start a new thread. with: {project: its id or title, text: what to do, where: \"folder\" or \"worktree\" (optional)}",
    run(w) {
      const p = state.projects.find(p => p.id === w.project || p.title.toLowerCase() === String(w.project).toLowerCase());
      if (!p) return {error: "there's no such project: `threads` lists them"};
      waiting = {project: p.id, text: String(w.text), where: w.where === "worktree" ? "worktree" : "folder"};
      get(`agents?on=${encodeURIComponent(p.machine)}`, "start");
    }
  },
  answer: {about: "answer what a thread asks. Read it first. with: {id, item, decision: \"accept\" or \"decline\"} for an approval, or {id, item, answers: {question id: answer}}", run(w) { forIt(tell(which(w), "answer", {item: String(w.item), ...(w.decision ? {decision: String(w.decision)} : {answers: w.answers})})) }},
  change: {
    about: "with: {id, do: \"stop\", \"resume\" after a stop, \"settle\", \"unsettle\", \"archive\", \"delete\", \"pin\", \"unpin\", \"rename\" with title, \"fork\" with item: an answer, \"side\" with text: ask that in a new side chat, which knows the conversation and stays out of it, or \"back\" with item: the message to go back to before, and files: true to take back changes too}",
    run(w) {
      const {id, do: what, ...rest} = w, text = String(w.text || "").trim();
      if (what === "side" && !text) return {error: "give the text to ask"};
      forIt(what === "side" ? beginSide(which(w), text, []) : tell(which(w), String(what), rest, String(what)));
    }
  },
  terminal: {
    about: "a terminal of a thread, in its folder: type something and see what it shows. with: {id, text (optional), key (optional): \"enter\" after a command, or \"ctrl-c\", \"up\", \"tab\" and so on, name (optional): \"term-1\"}. Without text and key it only looks",
    run(w) {
      const n = `d${state.count++}`;
      drives[n] = {thread: which(w), name: String(w.name || "term-1"), text: String(w.text || ""), key: w.key ? String(w.key) : ""};
      get(shellAt(drives[n]), `drive ${n}`);
    }
  },
  add_project: {about: "add a folder of that computer as a project. with: {folder, create: true if it should be made}", run(w) { forIt(put("projects", {folder: String(w.folder), on: String(w.on || where()), create: w.create === true}, "add")) }},
  show: {about: "open a thread in this app, to show it to the person. Then use view.open on Threads. with: {id}", run(w) { open(which(w)); return {opened: true} }}
};
