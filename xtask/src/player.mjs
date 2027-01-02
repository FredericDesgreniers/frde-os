await chromes("Emulation.setDeviceMetricsOverride", { width: 1000, height: 700, deviceScaleFactor: 1, mobile: false });
await chromes("Page.navigate", { url: addressOfARealMachine });
await press("A green window");

// WHY: what is on the screen is drawn by the graphics processor, so only a picture of the page says what a person sees.
async function placeInTheMiddleOfTheGreen() {
  const { data } = await chromes("Page.captureScreenshot", { format: "png" });
  return run(`(async () => {
    const image = await createImageBitmap(await (await fetch("data:image/png;base64,${data}")).blob());
    const { width, height } = image, canvas = new OffscreenCanvas(width, height).getContext("2d");
    canvas.drawImage(image, 0, 0);
    const dots = canvas.getImageData(0, 0, width, height).data, green = [];
    for (let n = 0; n < dots.length; n += 4) if (dots[n + 1] > dots[n] + 90 && dots[n + 1] > dots[n + 2] + 90) green.push(n / 4);
    const middle = green[green.length >> 1];
    return green.length > 1000 ? [middle % width, Math.floor(middle / width)] : null;
  })()`);
}
awaited = "the green window";
let place = null;
while (!done && !(place = await placeInTheMiddleOfTheGreen())) await new Promise((r) => setTimeout(r, 300));
const [x, y] = place;
for (const type of ["keyDown", "keyUp"]) await chromes("Input.dispatchKeyEvent", { type, key: "k", code: "KeyK", windowsVirtualKeyCode: 75 });
await chromes("Input.dispatchMouseEvent", { type: "mouseMoved", x, y });
for (const type of ["mousePressed", "mouseReleased"]) await chromes("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 });
awaited = "no green window";
while (!done && await placeInTheMiddleOfTheGreen()) await new Promise((r) => setTimeout(r, 300));
over();
