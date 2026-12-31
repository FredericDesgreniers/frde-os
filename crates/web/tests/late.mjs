import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";

const [, , folderOfTheWebsite, whereToPutPictures] = process.argv;
const TYPES = { html: "text/html", js: "text/javascript", bin: "application/wasm" };
const APP = `let state = {n: 0}; function key() { state.n++ } function view() { return [{type: "text", text: "Pressed " + state.n}] }`;
const isWhatRunsApps = (name) => name.startsWith("apps.");
const pause = (ms) => new Promise((r) => setTimeout(r, ms));

async function inABrowser(part, does) {
  const waiting = [], replies = [], site = { apps: "wait", loads: 0 };
  const server = http.createServer((q, a) => {
    const { pathname } = new URL(q.url, "http://localhost"), name = path.basename(pathname === "/os" ? "index.html" : pathname), file = path.join(folderOfTheWebsite, name);
    if (pathname === "/os/api/model") return a.end(JSON.stringify(replies.shift() ?? { say: "", done: true }));
    if (q.method !== "GET" || pathname === "/" || !fs.existsSync(file)) return (a.statusCode = 404), a.end();
    if (pathname === "/os") site.loads++;
    const send = () => {
      if (isWhatRunsApps(name) && typeof site.apps === "number") return (a.statusCode = site.apps), a.end();
      a.writeHead(200, { "Content-Type": TYPES[path.extname(name).slice(1)], "Cache-Control": isWhatRunsApps(name) ? "public, max-age=31536000, immutable" : "no-cache" });
      a.end(fs.readFileSync(file));
    };
    if (!isWhatRunsApps(name)) return send();
    if (site.apps === "wait") waiting.push(send); else send();
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "fos-late-")), here = `http://localhost:${server.address().port}`;
  const args = ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${folder}`, "--no-first-run", "--no-default-browser-check", "--disable-background-networking", "--window-size=1100,760", "--use-angle=swiftshader", "--enable-unsafe-swiftshader", "about:blank"];
  const chrome = spawn(process.env.CHROME ?? "google-chrome", args, { stdio: ["ignore", "ignore", "pipe"] }), ended = new Promise((r) => chrome.on("exit", r));
  try {
    const debug = await new Promise((r, no) => {
      let noise = "";
      chrome.on("error", no);
      chrome.stderr.on("data", (d) => { const found = (noise += d).match(/ws:\/\/[^/]+/); if (found) r(found[0].replace("ws:", "http:")); });
    });
    const { webSocketDebuggerUrl } = await (await fetch(`${debug}/json/new?about:blank`, { method: "PUT" })).json();
    const socket = new WebSocket(webSocketDebuggerUrl), answers = new Map();
    await new Promise((r) => (socket.onopen = r));
    socket.onmessage = ({ data }) => { const { id, result, error } = JSON.parse(data); answers.get(id)?.(error ?? result); };
    const cdp = (method, params = {}) => new Promise((r) => { const id = answers.size + 1; answers.set(id, r); socket.send(JSON.stringify({ id, method, params })); });
    const run = async (expression) => {
      const { result, exceptionDetails: wrong } = await cdp("Runtime.evaluate", { expression: `(() => {
        const shown = () => [...document.querySelectorAll("#words > *")].map((o) => o.ariaLabel ?? o.textContent).join(" | ");
        const off = () => document.querySelector("#off").hidden ? "" : document.querySelector("#below p").textContent;
        const waits = () => document.querySelector("#apps").checkVisibility();
        const type = (line) => [...line, "Enter"].forEach((key) => document.querySelector("#typed").dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true })));
        return (${expression}); })()`, returnByValue: true });
      if (wrong) throw new Error(`${expression}: ${wrong.exception?.description}`);
      return result?.value;
    };
    const until = async (expression, seconds = 40) => {
      for (const end = Date.now() + seconds * 1000; !(await run(expression).catch(() => false)); await pause(30)) {
        if (Date.now() > end) throw new Error(`${part}: waited for ${expression}, but the page says: ${await run(`off() + " / " + waits() + " / " + shown()`)}`);
      }
    };
    const picture = async (name) => {
      if (!whereToPutPictures) return;
      fs.writeFileSync(path.join(whereToPutPictures, `${name}.png`), Buffer.from((await cdp("Page.captureScreenshot")).data, "base64"));
    };
    const askForTheApp = async () => {
      replies.push({ say: "", commands: [{ do: "view.save", name: "Counter", code: APP }, { do: "view.open", name: "Counter" }] });
      await run(`type("make a counter")`);
    };
    const appsArrive = () => ((site.apps = "here"), waiting.splice(0).forEach((send) => send()));
    await cdp("Page.enable");
    await cdp("Page.navigate", { url: `${here}/os` });
    await until(`!off() && shown().length > 20`);
    await does({ site, waiting, run, until, picture, askForTheApp, appsArrive, cdp, here });
  } finally {
    chrome.kill("SIGKILL");
    await ended;
    server.closeAllConnections();
    server.close();
    fs.rmSync(folder, { recursive: true, force: true, maxRetries: 9, retryDelay: 100 });
  }
}
const fail = (why) => { throw new Error(why); };

async function anAppWaitsAndThenRuns({ run, until, picture, askForTheApp, appsArrive }) {
  await picture("home-without-apps");
  if (await run(`waits()`)) fail("it waits for apps that nobody wants");
  if (whereToPutPictures) await run(`(type("/home"), 0)`), await pause(2500);
  await askForTheApp();
  await until(`waits()`);
  const untilItHasFadedIn = 700, untilThePictureOfThePageHas = whereToPutPictures ? 2500 : 0;
  await pause(untilItHasFadedIn + untilThePictureOfThePageHas);
  await picture("waits-for-apps");
  await run(`type("typed meanwhile")`);
  appsArrive();
  const everyKeyAndEnter = "typed meanwhile".length + 1;
  await until(`!waits() && shown().includes("Pressed ${everyKeyAndEnter}")`);
  await picture("app-runs");
}

async function theMachineStopsWithoutBlamingTheAppAndGoesOn({ site, run, until, picture, askForTheApp, appsArrive, cdp, here }) {
  appsArrive();
  await askForTheApp();
  await until(`shown().includes("Pressed 0")`);
  await cdp("Network.enable");
  await cdp("Network.clearBrowserCache");
  site.apps = 503;
  await cdp("Page.navigate", { url: `${here}/os` });
  await until(`off().startsWith("The rest of the machine")`);
  await picture("apps-did-not-arrive");
  site.apps = "here";
  await until(`!off() && shown().includes("Pressed 0")`);
  if (await run(`shown().includes("stopped")`)) fail("the app was said to be broken");
}

async function anOlderPageGetsTheNewVersion({ site, waiting }) {
  site.apps = 404;
  waiting.splice(0).forEach((send) => send());
  for (const end = Date.now() + 50_000; site.loads < 2; await pause(100)) if (Date.now() > end) fail("it stays on a version that is gone");
  site.apps = "here";
}

const parts = { anAppWaitsAndThenRuns, theMachineStopsWithoutBlamingTheAppAndGoesOn, anOlderPageGetsTheNewVersion };
const how = await Promise.allSettled(Object.entries(parts).map(([part, does]) => inABrowser(part, does)));
const wrong = how.filter((h) => h.status === "rejected");
wrong.forEach((h) => console.error(h.reason));
if (!wrong.length) console.log("apps that are late are waited for, and never blamed");
process.exit(wrong.length ? 1 : 0);
