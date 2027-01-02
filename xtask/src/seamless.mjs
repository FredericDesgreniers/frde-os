for (const part of ["Runtime", "Page"]) await chromes(`${part}.enable`);
await chromes("Emulation.setDeviceMetricsOverride", { width: 1000, height: 700, deviceScaleFactor: 1, mobile: false });
await chromes("Page.navigate", { url: addressOfARealMachine });
const key = (key) => chromes("Input.dispatchKeyEvent", { type: "keyDown", key, text: key.length === 1 ? key : undefined }).then(() => chromes("Input.dispatchKeyEvent", { type: "keyUp", key }));
const type = async (text) => { for (const c of text) await key(c); };
const pill = `[...document.querySelectorAll("#words > *")].find((w) => w.textContent.startsWith("Type what you need"))`;
const holds = (text) => until(`${pill}?.textContent === ${JSON.stringify(text ? `Type what you need: ${text}` : "Type what you need")} && document.querySelector("#off").hidden`);

async function picture() {
  const { data } = await chromes("Page.captureScreenshot", { format: "png" });
  return `await createImageBitmap(await (await fetch("data:image/png;base64,${data}")).blob())`;
}
async function partThatDiffers(a, b, [x, y, w, h]) {
  return run(`(async () => {
    const [a, b] = [${a}, ${b}].map((image) => {
      const c = new OffscreenCanvas(${w}, ${h}).getContext("2d");
      c.drawImage(image, ${-x}, ${-y});
      return c.getImageData(0, 0, ${w}, ${h}).data;
    });
    let n = 0;
    for (let i = 0; i < a.length; i += 4) n += Math.abs(a[i] - b[i]) + Math.abs(a[i + 1] - b[i + 1]) + Math.abs(a[i + 2] - b[i + 2]) > 60;
    return n / (a.length / 4);
  })()`);
}

await holds("");
await until(`getComputedStyle(document.querySelector("#off")).visibility === "hidden"`);
for (const [name, version, staysTheSamePage] of [["two", "222222222222", true], ["three", "333333333333", true], ["four", "444444444444", false]]) {
  const isLoadedAgain = new Promise((r) => socket.addEventListener("message", ({ data }) => JSON.parse(data).method === "Page.loadEventFired" && r()));
  await type("/update");
  await key("Enter");
  await type(`/write before-${name} x`);
  await key("Enter");
  await holds("");
  const half = `/write typed-`;
  await type(half);
  await holds(half);
  await run(`(window.isStillTheSamePage = true, window.blinked = false, new MutationObserver(() => (window.blinked ||= !document.querySelector("#off").hidden)).observe(document.querySelector("#off"), { attributes: true }))`);
  const before = await picture();
  const { x, y, width, height } = await run(`${pill}.getBoundingClientRect().toJSON()`);
  const textInThePill = [x, y, width, height].map(Math.round);
  const runsNow = `performance.getEntriesByType("resource").some((e) => e.name.includes("worker.js?v=${version}"))`;
  awaited = `version ${name}`;
  let pictures = 0;
  if (!staysTheSamePage) await isLoadedAgain;
  else while (!done && !(await run(runsNow))) {
    const differs = await partThatDiffers(before, await picture(), textInThePill);
    if (differs > 0.05) over(`What is typed went away from the screen while version ${name} came: ${differs}`);
    pictures++;
  }
  await type(`during-${name} `);
  if (staysTheSamePage) for (let i = 0; i < 10; i++) {
    const nothingIsThere = await partThatDiffers(before, await picture(), [0, 0, 1000, 700]);
    if (nothingIsThere > 0.5) over(`The screen was empty while version ${name} came: ${nothingIsThere}`);
  }
  await holds(`${half}during-${name} `);
  if (staysTheSamePage && pictures < 3) over("It changed before anyone could look");
  if ((await run(`!!window.isStillTheSamePage`)) !== staysTheSamePage) over(`The page was ${staysTheSamePage ? "" : "not "}loaded again for version ${name}`);
  if (staysTheSamePage && await run(`window.blinked`)) over(`The sky came over the screen while version ${name} came`);
  await type("x");
  await key("Enter");
  await holds("");
}
over();
