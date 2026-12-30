// Goes through the sheet of `approvals.html` in Chrome, with a device that Chrome plays: approvals.mjs address
// It adds a passkey, asks for a second one, and approves that with the first. The keys and signatures are real, and the
// machine behind the address is too. Whoever starts this looks at what the machine made of it.
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const url = process.argv[2], folder = fs.mkdtempSync(path.join(os.tmpdir(), "fos-approvals-"));
const args = ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${folder}`, "--no-first-run", "--no-default-browser-check", "--disable-background-networking", "about:blank"];
const chrome = spawn(process.env.CHROME ?? "google-chrome", args, { stdio: ["ignore", "ignore", "pipe"], detached: true });
let noise = "", done = false;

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
setTimeout(() => over("Chrome wasn't done after 5 minutes."), 300_000).unref();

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
/** Until this holds in the page. If it never does, the time above is over. */
async function until(expression) {
  while (!done && !(await run(expression))) await new Promise((r) => setTimeout(r, 50));
}
const sheet = `document.querySelector("#approvals")`;
/** On the sheet, or on the machine's own screen, which has a button for a screen reader wherever there is one. */
async function press(what, on) {
  const all = `[...${on ?? "document"}.querySelectorAll("button")].filter((b) => ${on ? "true" : `!b.closest("dialog")`} && !b.disabled)`;
  const one = `${all}.find((b) => (b.ariaLabel ?? b.textContent).startsWith(${JSON.stringify(what)}))`;
  await until(`!!${one}`);
  await run(`${one}.click()`);
}
const device = async () => (await chromes("WebAuthn.addVirtualAuthenticator", { options: {
  protocol: "ctap2", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true,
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
await chromes("Page.navigate", { url });
await add("Phone", "Set up this device");
await until(`[...document.querySelectorAll("button")].some((b) => (b.ariaLabel ?? b.textContent).includes("1 passkey"))`);
const [key] = (await chromes("WebAuthn.getCredentials", { authenticatorId: phone })).credentials;
await chromes("WebAuthn.removeVirtualAuthenticator", { authenticatorId: phone });
const laptop = await device();
await add("Laptop", "Add this device");
await press("Answer");
await until(`${sheet}.open && ${sheet}.innerText.includes('Let "Laptop" approve requests too, on localhost')`);
await chromes("WebAuthn.removeVirtualAuthenticator", { authenticatorId: laptop });
await chromes("WebAuthn.addCredential", { authenticatorId: await device(), credential: key });
await press("Approve", sheet);
await until(`!${sheet}.open`);
over();
