// Mail: the person's Gmail: the inbox, search and reading, read only
// It keeps the start of the latest mails in the
// inbox here. Searching and reading a whole mail ask Google each time.
const API = "https://gmail.googleapis.com/gmail/v1/users/me/messages";

let state = {mails: [], unread: [], synced: 0, error: ""};
let every = 5 * 60 * 1000;
// Lists on their way: the ids in each, and the mails that came so far.
let jobs = {}, count = 0;
// What is on screen instead of the inbox.
let reading = null, results = null;

function get(path, tag) {
  os({do: "web.request", url: API + path, sign_in: "google", tag});
}
function sync() {
  get("?q=in:inbox%20is:unread&maxResults=100&fields=messages/id", "unread");
  get("?q=in:inbox&maxResults=20&fields=messages/id", "inbox");
}
sync();
function tick() { sync() }

// `what` is "search" for what the person wants on screen, and "find" for others.
function search(words, what) {
  get(`?q=${encodeURIComponent(words)}&maxResults=10&fields=messages/id`, what);
}
function open(id) {
  get(`/${encodeURIComponent(id)}?format=full&fields=id,payload(mimeType,body/data,parts(mimeType,body/data,parts(mimeType,body/data,parts(mimeType,body/data))))`, `read ${id}`);
}

function event(e) {
  if (e.type === "network" && e.online && now() > state.synced + every) sync();
  if (e.type !== "web") return;
  const [what, n] = e.tag.split(" ");
  if (e.status !== 200) {
    state.error = e.status === 0 ? e.error : `Google answered with error ${e.status}.`;
    if (what === "mail") return arrived(n, null);
    return {error: state.error};
  }
  if (what === "read") {
    const mail = known(n);
    const text = content(e.body) || (mail ? mail.start : "");
    if (reading && reading.id === n) reading.text = text;
    return {id: n, from: mail && mail.from, subject: mail && mail.subject, text: text.slice(0, 20000)};
  }
  let data;
  try { data = JSON.parse(e.body) } catch (_) {
    state.error = "Google's answer was too long to read.";
    return what === "mail" ? arrived(n, null) : {error: state.error};
  }
  if (what === "mail") return arrived(n, data);
  const ids = (data.messages || []).map(m => m.id);
  if (what === "unread") { state.unread = ids; return }
  // The start of a mail never changes, so only get those that are new here.
  const missing = ids.filter(id => !known(id));
  const job = String(++count);
  jobs[job] = {what, ids, left: missing.length, got: []};
  for (const id of missing) {
    get(`/${id}?format=metadata&metadataHeaders=From&metadataHeaders=Subject&fields=id,snippet,internalDate,payload/headers`, `mail ${job}`);
  }
  if (missing.length === 0) return done(job);
}
function known(id) {
  return state.mails.find(m => m.id === id) || (results || []).find(m => m.id === id);
}
function arrived(job, data) {
  if (!jobs[job]) return;
  if (data) {
    const header = name => ((data.payload.headers || []).find(h => h.name.toLowerCase() === name) || {value: ""}).value;
    jobs[job].got.push({
      id: data.id, from: header("from"), subject: header("subject") || "(no subject)",
      start: plain(data.snippet || ""), time: Number(data.internalDate)
    });
  }
  if (--jobs[job].left === 0) return done(job);
}
function done(job) {
  const {what, ids, got} = jobs[job];
  delete jobs[job];
  // One that didn't come is asked for again next time.
  const mails = ids.map(id => got.find(m => m.id === id) || known(id)).filter(m => m);
  if (mails.length === ids.length) state.error = "";
  if (what === "find") return {found: mails.map(short)};
  if (what === "search") { results = mails; return }
  state.mails = mails;
  state.synced = now();
  return {inbox: mails.map(short)};
}

// The text of a mail. Even if the answer was cut off, its first part is useful.
function content(body) {
  let parts = [];
  const collect = p => {
    if (p.body && p.body.data) parts.push([p.mimeType, p.body.data]);
    (p.parts || []).forEach(collect);
  };
  try { collect(JSON.parse(body).payload) } catch (_) {
    const kind = body.includes('"text/plain"') ? "text/plain" : "text/html";
    const from = body.indexOf('"data"', body.indexOf(`"${kind}"`));
    if (from < 0) return "";
    parts = [[kind, body.slice(from + 6).split('"')[1] || ""]];
  }
  const text = parts.find(p => p[0] === "text/plain");
  if (text) return atob(text[1]).trim();
  const html = parts.find(p => p[0] === "text/html");
  return html ? words(atob(html[1])) : "";
}
function words(html) {
  let out = "", hidden = "";
  for (const piece of html.split("<")) {
    const end = piece.indexOf(">");
    const tag = piece.slice(0, 7).toLowerCase();
    if (hidden) { if (tag.startsWith("/" + hidden)) hidden = ""; else continue }
    else if (tag.startsWith("style")) { hidden = "style"; continue }
    else if (tag.startsWith("script")) { hidden = "script"; continue }
    if (["br", "p", "/p", "div", "tr", "li", "h1", "h2", "h3"].some(t => tag === t || tag.startsWith(t + ">") || tag.startsWith(t + " "))) out += "\n";
    out += end < 0 && out === "" ? piece : piece.slice(end + 1);
  }
  return plain(out).split("\n").map(l => l.trim()).filter(l => l).join("\n");
}
function plain(s) {
  return s.replaceAll("&nbsp;", " ").replaceAll("&#39;", "'").replaceAll("&quot;", '"').replaceAll("&lt;", "<").replaceAll("&gt;", ">").replaceAll("&amp;", "&");
}

function short(m) { return {...m, time: new Date(m.time).toISOString(), unread: state.unread.includes(m.id)} }
const actions = {
  inbox: {
    about: "the latest mails in the inbox, newest first, with their first words. with: {unread: true, words: \"invoice\"}, each optional",
    run(w) {
      const words = String((w && w.words) || "").toLowerCase();
      const all = state.mails.map(short).filter(m => !(w && w.unread) || m.unread)
        .filter(m => `${m.from} ${m.subject} ${m.start}`.toLowerCase().includes(words));
      return {mails: all, unread_in_total: state.unread.length, synced: state.synced, error: state.error || undefined};
    }
  },
  search: {about: "find mails anywhere in Gmail, also old ones. with: {words: \"from:sam invoice after:2026/01/01\"}, as in Gmail's own search", run(w) { search(String(w.words), "find") }},
  read: {about: "the whole text of one mail. with: {id}, as the others give it", run(w) { open(String(w.id)) }},
  refresh: {about: "look for new mail now", run() { sync() }}
};

function when(t) {
  const minutes = Math.floor((now() - t) / 60000);
  if (minutes < 60) return `${Math.max(minutes, 0)} min ago`;
  return minutes < 48 * 60 ? `${Math.floor(minutes / 60)} h ago` : `${Math.floor(minutes / 1440)} days ago`;
}
function sender(m) { return m.from.split("<")[0].replaceAll('"', "").trim() || m.from }
function view() {
  const problem = state.error && {type: "text", text: `Something went wrong: ${state.error}`, tone: "bad"};
  if (reading) {
    return [
      {type: "row", children: [{type: "heading", text: reading.subject}, {type: "button", label: "Back", action: () => { reading = null }}]},
      {type: "text", text: `${reading.from}, ${when(reading.time)}`, tone: "muted"},
      problem,
      {type: "card", children: [{type: "text", text: reading.text.slice(0, 20000) || "Getting the rest of it."}]}
    ];
  }
  const mails = results || state.mails;
  return [
    {type: "row", children: [
      {type: "heading", text: results ? "Found in your mail" : "Mail"},
      results ? {type: "button", label: "Back to the inbox", action: () => { results = null }} : {type: "button", label: "Refresh", action: sync}
    ]},
    problem,
    {type: "row", children: [
      {type: "input", name: "words", placeholder: "Search all of your mail"},
      {type: "button", label: "Search", action: f => { if (f.words.trim()) search(f.words, "search") }}
    ]},
    ...mails.map(m => ({type: "card", title: m.subject, children: [
      {type: "text", text: `${sender(m)}, ${when(m.time)}${state.unread.includes(m.id) ? ", new" : ""}`, tone: state.unread.includes(m.id) ? "accent" : "muted"},
      {type: "text", text: m.start.slice(0, 160)},
      {type: "button", label: "Read", action: () => { reading = {...m, text: ""}; open(m.id) }}
    ]})),
    mails.length === 0 && {type: "text", text: state.synced || state.error ? "No mails here." : "Getting your mail from Google.", tone: "muted"}
  ];
}
