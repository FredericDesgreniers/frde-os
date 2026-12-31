// Maps: finds places and the way between them, on a map
// Places come from Photon, and routes from OSRM at FOSSGIS. Both are free for everyone who
// asks for little: only when someone presses a button, and never a list of things.
const PHOTON = "https://photon.komoot.io/api/", OSRM = "https://routing.openstreetmap.de/";
const WAYS = {foot: "Walk", bike: "Cycle", car: "Drive"};
const MOST = 8, ENOUGH_POINTS_TO_DRAW_IT = 60;
const ZOOMS = {house: 17, street: 16, locality: 14, district: 13, city: 11, county: 9, state: 7, country: 5};

let state = {words: "", places: [], chosen: null, from: "", to: "", by: "foot", route: null, error: ""};
let questionsOnTheirWay = {}, count = 0, here = null;

function get(url, tag) {
  os({do: "web.request", url, tag, headers: {"User-Agent": "frde_os"}});
}
function look(words, tag, limit) {
  const near = here ? `&lat=${here.center[0].toFixed(2)}&lon=${here.center[1].toFixed(2)}&zoom=${Math.round(here.zoom)}` : "";
  get(`${PHOTON}?q=${encodeURIComponent(words)}&limit=${limit}&lang=en${near}`, tag);
}
function begin(job) {
  const someWereNeverAnswered = Object.keys(questionsOnTheirWay).length > 9;
  if (someWereNeverAnswered) questionsOnTheirWay = {};
  questionsOnTheirWay[++count] = job;
  state.error = "";
  return count;
}
function fail(id, why) {
  delete questionsOnTheirWay[id];
  state.error = why;
  return {error: why};
}

function find(words) {
  words = String(words || "").trim().slice(0, 200);
  if (!words) return {error: "say what to look for"};
  state.words = words;
  look(words, `find ${begin({})}`, MOST);
}
function route(from, to, by) {
  const ends = [from, to].map(w => String(w || "").trim().slice(0, 200));
  if (!ends[0] || !ends[1]) return fail(0, "A route needs a place to start from and one to go to.");
  if (!WAYS[by]) return fail(0, "The ways to go are foot, bike and car.");
  [state.from, state.to, state.by] = [ends[0], ends[1], by];
  const id = begin({ends: [null, null], by});
  ends.forEach((words, i) => {
    const at = words.split(",").map(n => n.trim() ? Number(n) : NaN);
    const isLatitudeAndLongitude = at.length === 2 && Math.abs(at[0]) <= 90 && Math.abs(at[1]) <= 180;
    if (isLatitudeAndLongitude) questionsOnTheirWay[id].ends[i] = {name: words, detail: "", at};
    else look(words, `end ${id} ${i}`, 1);
  });
  return go(id);
}
function go(id) {
  const {ends: [a, b], by, tooLongToRead} = questionsOnTheirWay[id];
  if (!a || !b) return;
  const everyCornerCanBeSeen = !tooLongToRead && Math.abs(a.at[0] - b.at[0]) + Math.abs(a.at[1] - b.at[1]) < 0.4;
  get(`${OSRM}routed-${by}/route/v1/driving/${a.at[1]},${a.at[0]};${b.at[1]},${b.at[0]}?overview=${everyCornerCanBeSeen ? "full" : "simplified"}&geometries=geojson`, `route ${id}`);
}

function placeOnEarthOrNull(c) {
  const [lon, lat] = Array.isArray(c) ? c : [];
  return Math.abs(lat) <= 90 && Math.abs(lon) <= 180 ? [Number(lat), Number(lon)] : null;
}
function place(f) {
  const at = placeOnEarthOrNull(f && f.geometry && f.geometry.coordinates), p = {};
  if (!at) return null;
  for (const k of ["name", "street", "housenumber", "city", "county", "state", "country", "type"]) p[k] = String((f.properties && f.properties[k]) || "").slice(0, 200);
  const street = [p.street, p.housenumber].filter(Boolean).join(" ");
  const name = p.name || street || p.city || p.country || "A place";
  const detail = [street, p.city || p.county, p.state, p.country].filter((w, i, all) => w && w !== name && all.indexOf(w) === i).join(", ");
  return {name, detail, at, zoom: ZOOMS[p.type] || 15};
}

function event(e) {
  if (e.type === "map" && e.name === "Maps") here = {center: e.center, zoom: e.zoom};
  if (e.type !== "web") return;
  const [what, id, n] = e.tag.split(" "), job = questionsOnTheirWay[id];
  if (!job) return;
  if (what === "route" && e.truncated && !job.tooLongToRead) {
    job.tooLongToRead = true;
    return go(id);
  }
  let data = null;
  try { data = JSON.parse(e.body) } catch (_) {}
  if (e.status === 0) return fail(id, e.error || "There is no answer.");
  const thereIsNoWay = what === "route" && data && (data.code === "NoRoute" || data.code === "NoSegment");
  if (thereIsNoWay) return fail(id, `There is no way to go there: ${WAYS[job.by].toLowerCase()}.`);
  if (e.status !== 200) return fail(id, `The map service answered with error ${e.status}.`);
  if (!data) return fail(id, "The map service gave an answer that I can't read.");
  if (what === "route") {
    const r = (data.routes || [])[0];
    if (!r) return fail(id, "There is no way to go there.");
    const all = r.geometry && r.geometry.coordinates, path = (Array.isArray(all) ? all : []).map(placeOnEarthOrNull).filter(Boolean);
    if (path.length < 2 || !Number.isFinite(r.distance) || !Number.isFinite(r.duration)) return fail(id, "The map service gave an answer that I can't read.");
    delete questionsOnTheirWay[id];
    state.route = {from: job.ends[0], to: job.ends[1], by: job.by, metres: Math.round(r.distance), minutes: Math.round(r.duration / 60), path};
    [state.places, state.chosen] = [[], null];
    const step = Math.ceil(path.length / ENOUGH_POINTS_TO_DRAW_IT);
    return {from: job.ends[0], to: job.ends[1], by: job.by, km: Math.round(r.distance / 100) / 10, minutes: state.route.minutes, path: path.filter((_, i) => i % step === 0 || i === path.length - 1)};
  }
  const places = (Array.isArray(data.features) ? data.features : []).slice(0, MOST).map(place).filter(Boolean);
  if (what === "end") {
    if (places.length === 0) return fail(id, `I can't find ${n === "0" ? state.from : state.to}.`);
    job.ends[Number(n)] = places[0];
    return go(id);
  }
  delete questionsOnTheirWay[id];
  [state.places, state.route, state.chosen] = [places, null, places.length === 1 ? 0 : null];
  if (places.length === 0) state.error = `Nothing is called ${state.words}.`;
  return {places};
}

const actions = {
  find: {about: "places by name or address, the best first, each with `at` as latitude and longitude. The Maps app shows them too. with: {words: \"Eiffel Tower\"}", run(w) { return find(w && w.words) }},
  route: {about: "the way between two places: km, minutes, and its `path` for a shape on a map of your own. The Maps app shows it too. with: {from: \"Gare du Nord, Paris\", to: \"48.8584, 2.2945\", by: \"foot\"}, or by bike or car", run(w) { return route(w && w.from, w && w.to, (w && w.by) || "foot") }}
};

function far(metres) { return metres < 950 ? `${Math.round(metres / 10) * 10} m` : `${(metres / 1000).toFixed(metres < 20000 ? 1 : 0)} km` }
function long(minutes) { return minutes < 60 ? `${Math.max(1, minutes)} min` : `${Math.floor(minutes / 60)} h ${minutes % 60} min` }
function map() {
  const r = state.route, chosen = state.places[state.chosen];
  const m = {type: "map", name: "Maps", height: "fill"};
  if (r) return {...m, shapes: [{path: r.path, width: 6, color: "blue"}], markers: [{at: r.from.at, label: r.from.name, color: "green"}, {at: r.to.at, label: r.to.name, icon: "flag", color: "red"}]};
  if (chosen) return {...m, center: chosen.at, zoom: chosen.zoom, markers: [{at: chosen.at, label: chosen.name, icon: "map-pin", color: "red"}]};
  return {...m, markers: state.places.map((p, i) => ({at: p.at, label: p.name, icon: "map-pin", color: "red", action: () => { state.chosen = i }}))};
}
function results() {
  return state.places.map((p, i) => ({type: "box", flow: "row", gap: 12, pad: [10, 14], radius: 12, fill: i === state.chosen ? "accent/20" : "card",
    action: () => { state.chosen = i === state.chosen ? null : i }, children: [
      {type: "icon", name: "map-pin", color: "accent"},
      {type: "box", width: "fill", children: [{type: "text", text: p.name, bold: true}, p.detail && {type: "text", text: p.detail, size: 13, color: "muted"}]}
    ]}));
}
function view() {
  const r = state.route, chosen = state.places[state.chosen];
  const way = by => ({type: "button", label: WAYS[by], primary: by === state.by, action: f => route(f.from, f.to, by)});
  return [
    {type: "box", flow: "row", gap: 12, align: "end", children: [
      {type: "input", name: "words", label: "Find a place", placeholder: "A name or an address", value: state.words, width: "fill"},
      {type: "button", label: "Find", primary: true, action: f => find(f.words)}
    ]},
    state.error && {type: "text", text: state.error, tone: "bad"},
    r && {type: "text", text: `${long(r.minutes)}, ${far(r.metres)}: ${WAYS[r.by].toLowerCase()} from ${r.from.name} to ${r.to.name}`, size: 20},
    map(),
    chosen && {type: "button", label: `Go to ${chosen.name}`, action: () => { state.to = chosen.at.map(n => n.toFixed(5)).join(", ") }},
    state.places.length > 0 && {type: "box", gap: 8, children: results()},
    {type: "card", title: "Directions", children: [
      {type: "row", children: [
        {type: "input", name: "from", label: "From", placeholder: "Where you start", value: state.from},
        {type: "input", name: "to", label: "To", placeholder: "Where you go", value: state.to}
      ]},
      {type: "row", children: ["foot", "bike", "car"].map(way)}
    ]},
    {type: "text", text: "Places by Photon. Routes by OSRM at FOSSGIS. Both use data from OpenStreetMap.", size: 11, color: "muted"}
  ];
}
