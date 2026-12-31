import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { promisify } from "node:util";
import zlib from "node:zlib";

const NETWORKS = { fast3g: { bitsPerSecond: 1.6e6, roundTripMs: 300 }, slow3g: { bitsPerSecond: 0.4e6, roundTripMs: 400 }, wifi: { bitsPerSecond: 40e6, roundTripMs: 30 } };
const ROUND_TRIPS_TO_REACH_A_NEW_SITE = 3, PART_MS = 10;
const TYPES = { html: "text/html", js: "text/javascript", bin: "application/wasm" };
const TELLS_WHEN_APPS_CAN_RUN = `
;if (!self.name) { const looks = setInterval(() => { if (runs?.code) { clearInterval(looks); fetch("/saw/apps", { method: "POST" }); } }, 20); }`;
const TELLS_WHAT_IS_SEEN = `<script>
  const saw = (what) => fetch("/saw/" + what, { method: "POST" });
  new PerformanceObserver((_, me) => { me.disconnect(); saw("sky"); }).observe({ type: "paint", buffered: true });
  const looks = setInterval(() => { if (document.querySelector("#off")?.hidden) { clearInterval(looks); saw("home"); } }, 10);
  addEventListener("DOMContentLoaded", () => new MutationObserver(() => document.querySelector("#rest")?.hidden !== false || saw("stood still")).observe(document.querySelector("#rest") ?? document.body, { attributes: true }));
</script>`;

const [, , ...asked] = process.argv;
if (!asked.length) {
  console.error("loads.mjs network:folder[:folder that the browser visited before] ..., with a network of " + Object.keys(NETWORKS).join(", "));
  process.exit(2);
}

const packed = new Map();
const pack = (file) => {
  const plain = fs.readFileSync(file), params = { [zlib.constants.BROTLI_PARAM_SIZE_HINT]: plain.length };
  packed.has(file) || packed.set(file, promisify(zlib.brotliCompress)(plain, { params }));
  return packed.get(file);
};

function wire({ bitsPerSecond, roundTripMs }) {
  const waiting = [];
  let last = performance.now();
  const timer = setInterval(() => {
    const now = performance.now();
    let left = waiting.length ? ((now - last) * bitsPerSecond) / 8000 : 0;
    last = now;
    while (left >= 1 && waiting.length) {
      const one = waiting.shift(), n = Math.min(Math.ceil(left / (waiting.length + 1)), one.body.length);
      one.to.write(one.body.subarray(0, n));
      one.body = one.body.subarray(n);
      left -= n;
      if (one.body.length) waiting.push(one); else one.to.end();
    }
  }, PART_MS);
  return { send: (to, body, roundTrips) => setTimeout(() => waiting.push({ to, body }), roundTrips * roundTripMs), end: () => clearInterval(timer) };
}

async function visits(network, folder, before) {
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), "fos-loads-"));
  let now, chrome;
  const server = http.createServer(async (q, a) => {
    const { pathname } = new URL(q.url, "http://localhost"), { began, from, slow, saw, sent } = now;
    if (pathname.startsWith("/saw/")) return a.end(), saw(pathname.slice(5), Math.round(performance.now() - began));
    const name = path.basename(pathname === "/os" ? "index.html" : pathname), file = path.join(from, name);
    if (q.method !== "GET" || pathname === "/" || !fs.existsSync(file)) return (a.statusCode = 404), a.end();
    const forGood = q.url.includes("?v=") || /\.[0-9a-f]{12}\./.test(name);
    a.writeHead(200, { "Content-Type": TYPES[path.extname(name).slice(1)], "Content-Encoding": "br", "Cache-Control": forGood ? "public, max-age=31536000, immutable" : "no-cache" });
    const added = { "index.html": TELLS_WHAT_IS_SEEN, "worker.js": TELLS_WHEN_APPS_CAN_RUN }[name.replace(/\.[0-9a-f]{12}\./, ".")];
    const body = added ? zlib.brotliCompressSync(fs.readFileSync(file, "utf8") + added) : await pack(file);
    sent.push([name, body.length]);
    slow.send(a, body, pathname === "/os" ? ROUND_TRIPS_TO_REACH_A_NEW_SITE + 1 : 1);
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const visit = (from, over) => new Promise((done, failed) => {
    const seen = {}, slow = wire(over), sent = [];
    const late = setTimeout(() => failed(new Error(`${from} only showed ${Object.keys(seen)} in time`)), 110_000);
    const saw = (what, ms) => {
      seen[what] ??= ms;
      if (!["sky", "home", "apps"].every((w) => w in seen)) return;
      clearTimeout(late);
      slow.end();
      const ended = new Promise((r) => chrome.on("exit", r));
      const thatTheDiskAndTheCacheAreWritten = 500;
      setTimeout(() => chrome.kill(), thatTheDiskAndTheCacheAreWritten);
      ended.then(() => done({ ...seen, kilobytes: Math.round(sent.reduce((n, [, l]) => n + l, 0) / 1000) }));
    };
    now = { from, slow, saw, sent, began: performance.now() };
    const args = ["--headless=new", `--user-data-dir=${profile}`, "--no-first-run", "--no-default-browser-check", "--disable-background-networking", "--use-angle=swiftshader", "--enable-unsafe-swiftshader", "about:blank"];
    const page = `http://localhost:${server.address().port}/os`;
    chrome = spawn(process.env.CHROME ?? "google-chrome", [...args.slice(0, -1), page], { stdio: "ignore" });
    server.once("request", () => (now.began = performance.now()));
  });
  try {
    if (before) await visit(before, NETWORKS.wifi);
    return await visit(folder, NETWORKS[network]);
  } finally {
    chrome?.kill();
    server.closeAllConnections();
    server.close();
    fs.rmSync(profile, { recursive: true, force: true, maxRetries: 9, retryDelay: 200 });
  }
}

const folders = new Set(asked.flatMap((a) => a.split(":").slice(1)));
await Promise.all([...folders].flatMap((f) => fs.readdirSync(f).filter((n) => n.endsWith(".bin")).map((n) => pack(path.join(f, n)))));
const rows = await Promise.all(asked.map(async (a) => {
  const [network, folder, before] = a.split(":");
  return { network, folder: path.basename(folder), before: before ? path.basename(before) : "first visit", ...await visits(network, folder, before) };
}));
console.table(rows);
