// Calendar: the person's Google Calendar for the next 30 days, read only
// It keeps a copy here, and as text in calendar.txt for other apps.
const API = "https://www.googleapis.com/calendar/v3/";
const DAY = 24 * 60 * 60 * 1000;

let state = {events: [], synced: 0, offset: 0, error: ""};
let every = 10 * 60 * 1000;
// A sync on its way: how many answers are missing, and what came so far.
let round = 0, left = 0, failed = false, found = [];

function get(path, tag) {
  os({do: "web.request", url: API + path, sign_in: "google", tag});
}
function sync() {
  get("users/me/calendarList?fields=items(id,summary,selected,primary)", "calendars");
}
sync();
function tick() { sync() }

function event(e) {
  if (e.type === "network" && e.online && now() > state.synced + every) sync();
  if (e.type !== "web") return;
  const [what, n] = e.tag.split(" ");
  if (what === "events" && Number(n) !== round) return;
  let items = null;
  if (e.status === 200) {
    try { items = JSON.parse(e.body).items || [] } catch (_) { state.error = "Google's answer was too long to read." }
  } else {
    state.error = e.status === 0 ? e.error : `Google answered with error ${e.status}.`;
  }
  if (what === "calendars") {
    if (!items) return {error: state.error};
    const shown = items.filter(c => c.primary || c.selected).slice(0, 8);
    round++; left = shown.length; failed = false; found = [];
    const from = new Date(now() - DAY).toISOString(), to = new Date(now() + 30 * DAY).toISOString();
    for (const c of shown) {
      get(`calendars/${encodeURIComponent(c.id)}/events?singleEvents=true&orderBy=startTime&maxResults=100&timeMin=${from}&timeMax=${to}&fields=items(summary,location,status,start,end)`, `events ${round}`);
    }
    if (left > 0) return;
  } else {
    if (items) found.push(...items.filter(i => i.status !== "cancelled" && i.start && i.end));
    else failed = true;
    if (--left > 0) return;
  }
  // Without all of the answers, what we have is better than what came.
  if (failed) return {error: state.error};
  const timed = found.find(i => i.start.dateTime);
  if (timed) state.offset = offset(timed.start.dateTime);
  state.events = found.map(i => ({
    title: i.summary || "(no title)", place: i.location || "", allDay: !!i.start.date,
    start: i.start.dateTime || i.start.date, end: i.end.dateTime || i.end.date
  })).sort((a, b) => at(a.start) - at(b.start));
  state.synced = now();
  state.error = "";
  found = [];
  const text = state.events.map(line).join("\n");
  if (read("calendar.txt") !== text) os({do: "file.write", path: "calendar.txt", content: text});
  return {events: upcoming(7)};
}

// Times are kept as Google writes them: the clock on the wall, and then how far it is from UTC.
function offset(s) {
  const o = s.slice(19);
  if (o.length < 6) return 0;
  return (o[0] === "-" ? -1 : 1) * (Number(o.slice(1, 3)) * 60 + Number(o.slice(4, 6))) * 60 * 1000;
}
function at(s) {
  const away = s.length > 10 ? offset(s) : state.offset;
  return new Date(s.slice(0, 19)).getTime() - away;
}
function day(t) { return new Date(t + state.offset).toISOString().slice(0, 10) }
function hours(e) { return e.allDay ? "all day" : `${e.start.slice(11, 16)}-${e.end.slice(11, 16)}` }
function line(e) { return `${e.start.slice(0, 10)} ${hours(e)} ${e.title}${e.place ? ` (${e.place})` : ""}` }
function upcoming(days) {
  return state.events.filter(e => at(e.end) > now() && at(e.start) < now() + days * DAY);
}

const actions = {
  upcoming: {
    about: "events that are on now or coming up, soonest first, in local time. with: {days: 7, words: \"dentist\"}, each optional",
    run(w) {
      const words = String((w && w.words) || "").toLowerCase();
      const days = Number((w && w.days) || 30);
      const all = upcoming(days).filter(e => line(e).toLowerCase().includes(words));
      return {events: all.slice(0, 60), more: Math.max(0, all.length - 60), synced: state.synced, error: state.error || undefined};
    }
  },
  refresh: {about: "get the newest events from Google now", run() { sync() }}
};

const NAMES = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
function title(d) {
  if (d === day(now())) return "Today";
  if (d === day(now() + DAY)) return "Tomorrow";
  const t = new Date(d);
  return `${NAMES[t.getUTCDay()]}, ${t.getUTCDate()} ${MONTHS[t.getUTCMonth()]}`;
}
function view() {
  const days = {}, today = day(now());
  for (const e of upcoming(14)) {
    const d = e.start.slice(0, 10) < today ? today : e.start.slice(0, 10);
    (days[d] = days[d] || []).push(e);
  }
  const cards = Object.keys(days).map(d => ({
    type: "card", title: title(d), children: [
      {type: "list", items: days[d].map(e => ({title: e.title, detail: e.place, badge: hours(e), tone: at(e.start) <= now() && !e.allDay ? "accent" : "muted"}))}
    ]
  }));
  const minutes = Math.floor((now() - state.synced) / 60000);
  return [
    {type: "row", children: [{type: "heading", text: "Calendar"}, {type: "button", label: "Refresh", action: sync}]},
    state.error && {type: "text", text: `This may be out of date: ${state.error}`, tone: "bad"},
    state.synced > 0 && {type: "text", text: `The next two weeks, updated ${minutes < 1 ? "just now" : `${minutes} min ago`}`, tone: "muted"},
    ...cards,
    state.synced > 0 && cards.length === 0 && {type: "text", text: "Nothing planned."},
    state.synced === 0 && !state.error && {type: "text", text: "Getting your events from Google."}
  ];
}
