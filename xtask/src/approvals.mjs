// Goes through the sheet of `approvals.html` in Chrome, with a device that Chrome plays: approvals.mjs address
// It adds a passkey, asks for two more, and approves the last one with the first. The keys and signatures are real, and the
// machine behind the address is too. Whoever starts this looks at what the machine made of it.
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const url = process.argv[2], folder = fs.mkdtempSync(path.join(os.tmpdir(), "fos-approvals-"));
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
chrome.on("error", (e) => over(`Chrome has to be there to try the sheet, as google-chrome or what CHROME says: ${e.message}`));
chrome.on("exit", () => over(`Chrome ended.\n${noise}`));
// However busy the computer is.
setTimeout(() => over(`Chrome wasn't done after 5 minutes. It waited for ${awaited}`), 300_000).unref();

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
  const { result, exceptionDetails: wrong } = await chromes("Runtime.evaluate", { expression, returnByValue: true });
  if (wrong) over(`${expression}: ${wrong.exception?.description}`);
  return result.value;
}
const sheet = `document.querySelector("#approvals")`;
/** Until this holds in the page. Nothing here should go wrong on the sheet, so what it says about that ends it, and else the time above does. */
async function until(expression) {
  awaited = expression;
  while (!done && !(await run(expression))) {
    const wrong = await run(`${sheet}?.querySelector("output").textContent`);
    if (wrong) over(`The sheet said "${wrong}" while this was awaited: ${expression}`);
    await new Promise((r) => setTimeout(r, 50));
  }
}
/** On the sheet, or on the machine's own screen, which has a button for a screen reader wherever there is one. */
async function press(what, on, nth = 0) {
  const all = `[...${on ?? "document"}.querySelectorAll("button")].filter((b) => ${on ? "true" : `!b.closest("dialog")`} && !b.disabled)`;
  const one = `${all}.filter((b) => (b.ariaLabel ?? b.textContent).startsWith(${JSON.stringify(what)}))[${nth}]`;
  await until(`!!${one}`);
  await run(`${one}.click()`);
}
const device = async (touched = true) => (await chromes("WebAuthn.addVirtualAuthenticator", { options: {
  protocol: "ctap2", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: touched,
} })).authenticatorId;
async function add(name, button) {
  await press("Approvals");
  await until(`${sheet}.open`);
  await run(`${sheet}.querySelector("input").value = ${JSON.stringify(name)}`);
  await press(button, sheet);
  await until(`!${sheet}.open`);
}

for (const part of ["Runtime", "Page", "WebAuthn"]) await chromes(`${part}.enable`);
const phone = await device();
const { identifier: ofTheApp } = await chromes("Page.addScriptToEvaluateOnNewDocument", { source: "window.ownPasskeys = true" });
await chromes("Page.navigate", { url });
await press("Skip the tour");
await press("Approvals");
await until(`${sheet}.open && ${sheet}.innerText.includes("Set up your phone or a browser first") && ${sheet}.querySelectorAll("button").length === 1`);
await chromes("Page.removeScriptToEvaluateOnNewDocument", { identifier: ofTheApp });
await chromes("Page.reload");
await until(`!!${sheet} && !${sheet}.open`);
await add("Phone", "Set up this device");
await until(`[...document.querySelectorAll("button")].some((b) => (b.ariaLabel ?? b.textContent).includes("1 passkey"))`);
const [key] = (await chromes("WebAuthn.getCredentials", { authenticatorId: phone })).credentials;
await chromes("WebAuthn.removeVirtualAuthenticator", { authenticatorId: phone });
// Each on a device of its own.
for (const name of ["Laptop", "Tablet"]) {
  const authenticatorId = await device();
  await add(name, "Add this device");
  await until(`[...document.querySelectorAll("button")].filter((b) => !b.closest("dialog") && b.textContent.startsWith("Answer")).length === ${name === "Laptop" ? 1 : 2}`);
  await chromes("WebAuthn.removeVirtualAuthenticator", { authenticatorId });
}
const shows = (name) => until(`${sheet}.open && ${sheet}.innerText.includes('Let "${name}" approve requests too, on localhost')`);
const authenticatorId = await device(false);
await chromes("WebAuthn.addCredential", { authenticatorId, credential: key });
// Someone thinks better of the laptop, and only touches the device once the tablet is on the sheet. That may not count for the laptop.
await press("Answer");
await shows("Laptop");
await press("Approve", sheet);
for (const type of ["keyDown", "keyUp"]) await chromes("Input.dispatchKeyEvent", { type, key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
await until(`!${sheet}.open`);
await press("Answer", undefined, 1);
await shows("Tablet");
await chromes("WebAuthn.setAutomaticPresenceSimulation", { authenticatorId, enabled: true });
await new Promise((r) => setTimeout(r, 500));
if (!(await run(`${sheet}.open && !${sheet}.querySelector("output").textContent`))) over("What was asked before still did something on the sheet of another question.");
await press("Approve", sheet);
await until(`!${sheet}.open`);
await until(`[...document.querySelectorAll("button")].some((b) => (b.ariaLabel ?? b.textContent).includes("2 passkeys"))`);

const userAgent = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)";
await chromes("Emulation.setUserAgentOverride", { userAgent });
async function sheetOfTheMacApp(offers) {
  await chromes("Page.reload");
  await until(`!document.querySelector("#approvals")?.open`);
  await press("Approvals");
  await until(`${sheet}.open && [...${sheet}.querySelectorAll("button")].some((b) => b.textContent === ${JSON.stringify(offers)})`);
}
await sheetOfTheMacApp("Open in the browser");
await chromes("Page.addScriptToEvaluateOnNewDocument", { source: "window.ownPasskeys = true" });
await sheetOfTheMacApp("Add this device");
await until(`${sheet}.querySelector("input").value === "Mac app"`);
await press("Close", sheet);
await press("Answer");
await shows("Laptop");
await run(`navigator.credentials.get = async () => { throw new DOMException("", "NotFoundError"); }`);
await press("Approve", sheet);
const toldWhatToDo = `${sheet}.querySelector("output").textContent.includes("Add it under Approvals first")`;
awaited = toldWhatToDo;
while (!done && !(await run(toldWhatToDo))) await new Promise((r) => setTimeout(r, 50));
over();
