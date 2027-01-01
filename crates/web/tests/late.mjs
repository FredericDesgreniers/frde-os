import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";

const [, , folderOfTheWebsite, whereToPutPictures] = process.argv;
const TYPES = { html: "text/html", js: "text/javascript", bin: "application/wasm" };
const APP = `let state = {n: 0}; function key() { state.n++ } function view() { return [{type: "text", text: "Pressed " + state.n}] }`;
const comesLater = (name) => /^(rest|apps)\./.test(name);
const pause = (ms) => new Promise((r) => setTimeout(r, ms));

async function inABrowser(part, does) {
  const waiting = [], replies = [], site = { others: "wait", loads: 0 };
  const server = http.createServer((q, a) => {
    const { pathname } = new URL(q.url, "http://localhost"), name = path.basename(pathname === "/os" ? "index.html" : pathname), file = path.join(folderOfTheWebsite, name);
    if (pathname === "/os/api/model") return a.end(JSON.stringify(replies.shift() ?? { say: "", done: true }));
    if (q.method !== "GET" || pathname === "/" || !fs.existsSync(file)) return (a.statusCode = 404), a.end();
    if (pathname === "/os") site.loads++;
    const send = () => {
      if (comesLater(name) && typeof site.others === "number") return (a.statusCode = site.others), a.end();
      a.writeHead(200, { "Content-Type": TYPES[path.extname(name).slice(1)], "Cache-Control": comesLater(name) ? "public, max-age=31536000, immutable" : "no-cache" });
      a.end(fs.readFileSync(file));
    };
    if (!comesLater(name)) return send();
    if (site.others === "wait") waiting.push(send); else send();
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
        const waits = () => document.querySelector("#rest").checkVisibility();
        const type = (line, last = "Enter") => [...line, last].forEach((key) => document.querySelector("#typed").dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true })));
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
    const press = async (label) => {
      await until(`shown().includes(${JSON.stringify(label)}) || !!off()`);
      const middle = () => run(`(() => {
        const { x, y, width, height } = [...document.querySelectorAll("#words > *, #below button")].find((o) => (o.ariaLabel ?? o.textContent) === ${JSON.stringify(label)})?.getBoundingClientRect() ?? {};
        return [x + width / 2, y + height / 2];
      })()`);
      const onceItStandsStill = async (was) => { await pause(150); const at = await middle(); return at[0] && `${at}` === `${was}` ? at : onceItStandsStill(at); };
      const [x, y] = await onceItStandsStill(await middle());
      for (const type of ["mouseMoved", "mousePressed", "mouseReleased"]) await cdp("Input.dispatchMouseEvent", { type, x, y, button: type === "mouseMoved" ? "none" : "left", clickCount: 1 });
    };
    const askForTheApp = async () => {
      replies.push({ say: "", commands: [{ do: "view.save", name: "Counter", code: APP }, { do: "view.open", name: "Counter" }] });
      await run(`type("make a counter")`);
    };
    const theyArrive = () => ((site.others = "here"), waiting.splice(0).forEach((send) => send()));
    await cdp("Page.enable");
    await cdp("Page.navigate", { url: `${here}/os` });
    await until(`!off() && shown().length > 20`);
    await does({ site, waiting, run, until, picture, press, askForTheApp, theyArrive, cdp, here });
  } finally {
    chrome.kill("SIGKILL");
    await ended;
    server.closeAllConnections();
    server.close();
    fs.rmSync(folder, { recursive: true, force: true, maxRetries: 9, retryDelay: 100 });
  }
}
const fail = (why) => { throw new Error(why); };

async function onlyAnAppIsWaitedFor({ run, until, picture, press, askForTheApp, theyArrive, cdp, here }) {
  const seesWhetherItEverWaits = () => run(`(() => {
    const rest = document.querySelector("#rest");
    window.waited = !rest.hidden;
    new MutationObserver(() => (window.waited ||= !rest.hidden)).observe(rest, { attributes: true });
  })()`);
  const nothingWaited = async (when) => { if (await run(`waited`)) fail(`${when} waits for more than the first file`); };
  await cdp("WebAuthn.enable");
  await cdp("WebAuthn.addVirtualAuthenticator", { options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true, hasPrf: true } });
  await seesWhetherItEverWaits();
  await until(`shown().includes("Set up passkey")`);
  await picture("lock-with-one-file");
  await press("Set up passkey");
  await until(`shown().includes("Only your passkey opens it now.")`);
  await until(`shown().includes("What should we do first?")`);
  await nothingWaited("locking");
  await cdp("Page.navigate", { url: `${here}/os` });
  await until(`off().includes("This machine is locked")`);
  await seesWhetherItEverWaits();
  await run(`(document.querySelector("#rest").hidden = false)`);
  if (await run(`waits()`)) fail("the message lies over what opens the lock");
  await run(`(document.querySelector("#rest").hidden = true)`);
  await seesWhetherItEverWaits();
  await press("Unlock");
  await until(`!off() && shown().includes("What should we do first?")`);
  await run(`type("h", "i")`);
  await until(`shown().includes("Type what you need: hi")`);
  await run(`type("", "Backspace"), type("", "Backspace")`);
  await picture("home-with-one-file");
  await nothingWaited("the first screen");
  await askForTheApp();
  await until(`waits()`);
  const untilItHasFadedIn = 700, untilThePictureOfThePageHas = whereToPutPictures ? 2500 : 0;
  await pause(untilItHasFadedIn + untilThePictureOfThePageHas);
  await picture("waits-for-apps");
  await run(`type("typed meanwhile")`);
  theyArrive();
  await until(`!waits() && shown().includes("Pressed 0")`);
  await picture("app-runs");
  const thePromptGivesUpItsRoomToAnAppWithKeysUntilItIsPressed = "Type what you need";
  await press(thePromptGivesUpItsRoomToAnAppWithKeysUntilItIsPressed);
  await press("Open the conversation");
  await until(`shown().includes("typed meanwhile")`);
}

async function theMachineStopsWithoutBlamingTheAppAndGoesOn({ site, run, until, picture, askForTheApp, theyArrive, cdp, here }) {
  theyArrive();
  await askForTheApp();
  await until(`shown().includes("Pressed 0")`);
  await cdp("Network.enable");
  await cdp("Network.clearBrowserCache");
  site.others = 503;
  await cdp("Page.navigate", { url: `${here}/os` });
  await until(`off().startsWith("The rest of the machine")`);
  await picture("apps-did-not-arrive");
  site.others = "here";
  await until(`!off() && shown().includes("Pressed 0")`);
  if (await run(`shown().includes("stopped")`)) fail("the app was said to be broken");
}

async function anOlderPageGetsTheNewVersion({ site, waiting }) {
  site.others = 404;
  waiting.splice(0).forEach((send) => send());
  for (const end = Date.now() + 50_000; site.loads < 2; await pause(100)) if (Date.now() > end) fail("it stays on a version that is gone");
  site.others = "here";
}

const parts = { onlyAnAppIsWaitedFor, theMachineStopsWithoutBlamingTheAppAndGoesOn, anOlderPageGetsTheNewVersion };
const how = await Promise.allSettled(Object.entries(parts).map(([part, does]) => inABrowser(part, does)));
const wrong = how.filter((h) => h.status === "rejected");
wrong.forEach((h) => console.error(h.reason));
if (!wrong.length) console.log("the lock and the first screen need one file, and only an app waits for the others and is never blamed");
process.exit(wrong.length ? 1 : 0);
