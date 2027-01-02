import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const addressOfARealMachine = process.argv[2], folder = fs.mkdtempSync(path.join(os.tmpdir(), "fos-chrome-"));
const args = ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${folder}`, "--no-first-run", "--no-default-browser-check", "--disable-background-networking", "about:blank"];
const chrome = spawn(process.env.CHROME ?? "google-chrome", args, { stdio: ["ignore", "ignore", "pipe"], detached: true });
let noise = "", done = false, awaited = "Chrome";

function over(wrong) {
  if (done) return;
  done = true;
  if (wrong) console.error(wrong);
  const end = () => {
    fs.rmSync(folder, { recursive: true, force: true, maxRetries: 9, retryDelay: 100 });
    process.exit(wrong ? 1 : 0);
  };
  if (!chrome.pid || chrome.exitCode !== null) return end();
  chrome.on("exit", end);
  process.kill(-chrome.pid, "SIGKILL");
}
chrome.on("error", (e) => over(`Chrome has to be there to try the page, as google-chrome or what CHROME says: ${e.message}`));
chrome.on("exit", () => over(`Chrome ended.\n${noise}`));
const longerThanABusyComputerNeeds = 300_000;
setTimeout(() => over(`Chrome wasn't done after 5 minutes. It waited for ${awaited}`), longerThanABusyComputerNeeds).unref();

const where = await new Promise((r) => chrome.stderr.on("data", (d) => {
  noise = (noise + d).slice(-4000);
  const found = noise.match(/ws:\/\/[^/]+/);
  if (found) r(found[0].replace("ws:", "http:"));
}));
const page = (await (await fetch(`${where}/json`)).json()).find((t) => t.type === "page");
const socket = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((r) => (socket.onopen = r));
let count = 0;
const waiting = new Map();
socket.onmessage = ({ data }) => {
  const { id, method, params, result, error } = JSON.parse(data);
  if (id) waiting.get(id)(error ? over(error.message) : result);
  else if (method === "Runtime.exceptionThrown") over(`The page failed: ${params.exceptionDetails.exception?.description}`);
};
const chromes = (method, params = {}) => new Promise((r) => {
  waiting.set(++count, r);
  socket.send(JSON.stringify({ id: count, method, params }));
});
async function run(expression) {
  const { result, exceptionDetails: wrong } = await chromes("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
  if (wrong) over(`${expression}: ${wrong.exception?.description}`);
  return result.value;
}
const sheet = `document.querySelector("#approvals")`;
async function until(expression) {
  awaited = expression;
  while (!done && !(await run(expression))) {
    const wrong = await run(`${sheet}?.querySelector("output").textContent`);
    if (wrong) over(`The sheet said "${wrong}" while this was awaited: ${expression}`);
    await new Promise((r) => setTimeout(r, 50));
  }
}
// WHY: the machine draws its screen itself, but has a button for a screen reader wherever it draws one.
async function press(what, on, nth = 0) {
  const all = `[...${on ?? "document"}.querySelectorAll("button")].filter((b) => ${on ? "true" : `!b.closest("dialog")`} && !b.disabled)`;
  const one = `${all}.filter((b) => (b.ariaLabel ?? b.textContent).startsWith(${JSON.stringify(what)}))[${nth}]`;
  await until(`!!${one}`);
  await run(`${one}.click()`);
}
for (const part of ["Runtime", "Page"]) await chromes(`${part}.enable`);
