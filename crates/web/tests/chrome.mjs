// Runs something in Chrome, for the tests next to this. Chrome works out what a graphics processor would, so it runs anywhere.
import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";

const here = path.dirname(new URL(import.meta.url).pathname);

/** Runs `what` in Chrome in a worker, after all that is in `worker.js`, with this program at /page.wasm. */
export function inWorker(what, program) {
  const server = http.createServer((q, a) => {
    const file = (type, body) => { a.setHeader("Content-Type", type); a.end(body); };
    if (q.url === "/page.wasm") return file("application/wasm", fs.readFileSync(program));
    if (q.url === "/worker.js") {
      // Not in the workers that it starts itself.
      const say = `if (self.name === "test") (${what})().then((well) => ({ well }), (e) => ({ wrong: String(e.stack ?? e) })).then((said) => fetch("/said", { method: "POST", body: JSON.stringify(said) }));`;
      return file("text/javascript", fs.readFileSync(path.join(here, "../page/worker.js"), "utf8") + "\n" + say);
    }
    if (q.url !== "/said") return file("text/html", `<script>new Worker("/worker.js", { name: "test" }).onerror = (e) => fetch("/said", { method: "POST", body: JSON.stringify({ wrong: e.message }) });</script>`);
    const parts = [];
    q.on("data", (p) => parts.push(p)).on("end", () => { a.end(); over(JSON.parse(Buffer.concat(parts).toString())); });
  }).listen(0, "127.0.0.1", () => begin(server.address().port));
}

const folder = fs.mkdtempSync(path.join(os.tmpdir(), "fos-chrome-"));
let chrome, noise = "", done = false;

function begin(port) {
  const args = ["--headless=new", `--user-data-dir=${folder}`, "--no-first-run", "--no-default-browser-check", "--disable-background-networking", "--use-angle=swiftshader", "--enable-unsafe-swiftshader", `http://127.0.0.1:${port}/`];
  chrome = spawn(process.env.CHROME ?? "google-chrome", args, { stdio: ["ignore", "ignore", "pipe"], detached: true });
  chrome.stderr.on("data", (d) => (noise = (noise + d).slice(-2000)));
  chrome.on("error", (e) => over({ wrong: `Chrome has to be there to try the page, as google-chrome or what CHROME says: ${e.message}` }));
  chrome.on("exit", () => over({ wrong: `Chrome ended.\n${noise}` }));
  setTimeout(() => over({ wrong: `Chrome said nothing in 3 minutes.\n${noise}` }), 180_000).unref();
}

function over({ well, wrong }) {
  if (done) return;
  done = true;
  if (well) console.log(well); else console.error(wrong);
  const end = () => {
    fs.rmSync(folder, { recursive: true, force: true, maxRetries: 9, retryDelay: 100 });
    process.exit(well ? 0 : 1);
  };
  if (!chrome?.pid || chrome.exitCode !== null) return end();
  chrome.on("exit", end);
  // With all that it started.
  process.kill(-chrome.pid, "SIGKILL");
}
