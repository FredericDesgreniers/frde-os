// Opens a page that frde made in Chrome, runs a test in it, and says what came of it: node page.mjs <page.html> <test.mjs>
import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";

const [page, test] = process.argv.slice(2);
const folder = path.dirname(page);
fs.accessSync(page);
const kinds = { ".html": "text/html", ".js": "text/javascript", ".mjs": "text/javascript", ".css": "text/css" };
const own = fs.mkdtempSync(path.join(os.tmpdir(), "frde-chrome-"));
const start = `import test from "/${path.basename(test)}";
const said = await Promise.race([wrong, test()]).then(() => "well", (e) => String(e?.stack ?? e));
fetch("/said", { method: "POST", body: said });`;
let chrome;
const server = http.createServer((q, a) => {
  if (q.url === "/said") {
    let all = "";
    q.on("data", (p) => (all += p)).on("end", () => { a.end(); over(all); });
    return;
  }
  const name = path.basename(q.url);
  const file = name === path.basename(test) ? test : path.join(folder, name);
  if (name !== "start.mjs" && !fs.existsSync(file)) return a.writeHead(404).end();
  a.setHeader("Content-Type", kinds[path.extname(name)] ?? "text/plain");
  if (name === "start.mjs") return a.end(start);
  if (file !== page) return a.end(fs.readFileSync(file));
  const listen = `<script>var wrong = new Promise((_, no) => { addEventListener("error", (e) => no(e.error ?? e.message)); console.error = no; })</script>`;
  a.end(fs.readFileSync(file, "utf8").replace("<body>", `$&${listen}`) + `<script type="module" src="/start.mjs"></script>`);
}).listen(0, "127.0.0.1", () => {
  const args = ["--headless=new", `--user-data-dir=${own}`, "--no-first-run", "--disable-background-networking", "--disable-gpu"];
  chrome = spawn(process.env.CHROME ?? "google-chrome", [...args, `http://127.0.0.1:${server.address().port}/${path.basename(page)}`], { stdio: "ignore", detached: true });
  chrome.on("error", (e) => over(`Chrome has to be there, as google-chrome or what CHROME says: ${e.message}`));
  setTimeout(() => over("Chrome said nothing in 15 seconds"), 15_000).unref();
});
let is_over = false;
function over(said) {
  if (is_over) return;
  is_over = true;
  if (said !== "well") console.error(said);
  const end = () => { fs.rmSync(own, { recursive: true, force: true, maxRetries: 9, retryDelay: 100 }); process.exit(said === "well" ? 0 : 1); };
  if (!chrome?.pid) return end();
  chrome.on("exit", end);
  process.kill(-chrome.pid, "SIGKILL");
}
