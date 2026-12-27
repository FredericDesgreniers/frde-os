// The machine's way to other sites, straight from the browser. Only to services
// that offer an API for this and allow it, at the pace that they ask for. The
// list, with where to read their rules, is in sites.json.
const FRESH_MS = 60_000, MAX_WAITING = 40, TIMEOUT_MS = 30_000;

/** The address in full and its site, if it's one of ours. */
export function find(sites, address) {
  let url;
  try {
    url = new URL(address.includes("://") ? address : `https://${address}`);
  } catch {
    return undefined;
  }
  if (url.protocol === "http:") url.protocol = "https:";
  if (url.username || url.password) return undefined;
  const site = sites.find((s) => s.starts.some((start) => url.href.startsWith(start)));
  // Wikipedia only answers other pages that say who may read it.
  if (site && url.pathname === "/w/api.php") url.searchParams.set("origin", "*");
  return site && { site, url: url.href };
}

/**
 * Returns a function that gets an address. It gives `{status, type, body}`, or
 * throws an `Error` that says why not, with `refused` if nothing was sent.
 */
export function way(sites, { get = fetch, wait = (ms) => new Promise((r) => setTimeout(r, ms)), now = Date.now } = {}) {
  const lines = new Map(sites.map((s) => [s, { waiting: [], busy: 0, next: 0, going: false }]));
  const recent = new Map();
  const refuse = (why) => Object.assign(new Error(why), { refused: true });

  async function go(site, line) {
    if (line.going) return;
    line.going = true;
    while (line.waiting.length && line.busy < site.atOnce) {
      const early = line.next - now();
      if (early > 0) await wait(early);
      line.next = now() + site.gap;
      line.busy++;
      line.waiting.shift()().finally(() => {
        line.busy--;
        go(site, line);
      });
    }
    line.going = false;
  }

  async function load(site, url) {
    const r = await get(url, {
      credentials: "omit",
      signal: AbortSignal.timeout(TIMEOUT_MS),
      // How Wikimedia asks programs in a browser to say who they are.
      headers: site.says ? { [site.says]: "frde-os-demo (https://frde.me/os)" } : {},
    });
    return { status: r.status, type: r.headers.get("content-type") ?? "", body: new Uint8Array(await r.arrayBuffer()) };
  }

  return async (method, address) => {
    const names = sites.map((s) => s.name).join(", ");
    if (method !== "GET") throw refuse("this demo can only read from the web, with GET");
    const found = find(sites, address);
    if (!found) throw refuse(`this demo only uses services that allow it, through their APIs: ${names}`);
    const { site, url } = found;
    for (const [key, r] of recent) if (r.at + FRESH_MS < now()) recent.delete(key);
    const before = recent.get(url);
    if (before) return { site, ...(await before.answer) };
    const line = lines.get(site);
    if (line.waiting.length >= MAX_WAITING) throw refuse(`too many requests to ${site.name} at once`);
    const answer = new Promise((done, failed) => {
      line.waiting.push(() => load(site, url).then(done, failed));
    });
    recent.set(url, { at: now(), answer });
    answer.catch(() => recent.delete(url));
    go(site, line);
    return { site, ...(await answer) };
  };
}
