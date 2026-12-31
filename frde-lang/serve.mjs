import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { Readable } from "node:stream";
import { pathToFileURL } from "node:url";

const kinds = { ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".png": "image/png", ".woff2": "font/woff2", ".ico": "image/x-icon" };
// WHY: what only the server may know is written in its script, and that lies next to what everyone may have.
const file_of = (folder, name) => {
  const file = path.join(folder, name);
  return path.basename(name) === name && !name.startsWith(".") && !name.endsWith(".server.js") && fs.existsSync(file) ? file : null;
};
export async function serve(script, port, host = "127.0.0.1", also = () => null) {
  const { default: page } = await import(pathToFileURL(path.resolve(script)));
  const folder = path.dirname(script);
  const answer = async (q, a) => {
    const url = new URL(q.url, "http://here");
    const own = also(q, a);
    if (own) return own;
    const name = decodeURIComponent(url.pathname.slice(1));
    const kind = kinds[path.extname(name)];
    if (kind && q.method === "GET") {
      const file = file_of(folder, name);
      if (!file) return a.writeHead(404).end();
      return a.setHeader("content-type", kind).end(fs.readFileSync(file));
    }
    const has_body = q.method !== "GET" && q.method !== "HEAD";
    const said = await page.fetch(new Request(url, { method: q.method, headers: q.headers, body: has_body ? Readable.toWeb(q) : undefined, duplex: "half" }));
    a.writeHead(said.status, Object.fromEntries(said.headers));
    if (!said.body) return a.end();
    const from = said.body.getReader();
    a.on("close", () => from.cancel().catch(() => {}));
    for (let p; !(p = await from.read()).done; ) a.write(p.value);
    a.end();
  };
  const server = http.createServer((q, a) => answer(q, a).catch((e) => {
    console.error(e);
    if (!a.headersSent) a.writeHead(400);
    a.end();
  }));
  await new Promise((f) => server.listen(port, host, f));
  return server;
}
if (import.meta.main) {
  const [script, port = "8000"] = process.argv.slice(2);
  if (!script) {
    console.error("Serves a page that `frde build --server` made, with the files next to it: node serve.mjs <page.server.js> [port]");
    process.exit(1);
  }
  const server = await serve(script, Number(port));
  console.log(`http://127.0.0.1:${server.address().port}`);
}
