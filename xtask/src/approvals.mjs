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

await chromes("WebAuthn.enable");
const phone = await device();
const { identifier: ofTheApp } = await chromes("Page.addScriptToEvaluateOnNewDocument", { source: "window.ownPasskeys = true" });
await chromes("Page.navigate", { url: addressOfARealMachine });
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
for (const name of ["Laptop", "Tablet"]) {
  const authenticatorId = await device();
  await add(name, "Add this device");
  await until(`[...document.querySelectorAll("button")].filter((b) => !b.closest("dialog") && b.textContent.startsWith("Answer")).length === ${name === "Laptop" ? 1 : 2}`);
  await chromes("WebAuthn.removeVirtualAuthenticator", { authenticatorId });
}
const shows = (name) => until(`${sheet}.open && ${sheet}.innerText.includes('Let "${name}" approve requests too, on localhost')`);
const authenticatorId = await device(false);
await chromes("WebAuthn.addCredential", { authenticatorId, credential: key });
// WHY: a touch that comes once the tablet is on the sheet may not count for the laptop, which was asked about before.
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
