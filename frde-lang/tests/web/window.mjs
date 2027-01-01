const is = (what, a, b) => { if (a !== b) throw new Error(`${what}: ${JSON.stringify(a)} and not ${JSON.stringify(b)}`); };
const one = (s) => document.querySelector(s);
const text = (s) => one(s)?.textContent ?? null;
async function becomes(what, look, wanted) {
  const end = performance.now() + 10000;
  while (look() !== wanted && performance.now() < end) await new Promise((f) => setTimeout(f, 1));
  is(what, look(), wanted);
}
const shows = (s, wanted) => becomes(s, () => text(s), wanted);

export default async function () {
  await shows("#where", "home");
  is("what is around it", text("#around"), `${location.hostname} ${location.pathname} ${navigator.userAgent}`);
  one("#to").click();
  await shows("#where", "machine 7");
  is("someone else who looks at it", text("#another"), "m/7");
  history.back();
  await shows("#where", "home");
  one("#go").click();
  await shows("#where", `machine ${encodeURI("ä b")}`);
  one("#gone").click();
  await shows("#another", null);
  await shows("#wide", `${matchMedia("(min-width: 700px)").matches ? "wide" : "narrow"} and seen`);
  is("the time", text("#time"), new Date(18e11).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }));
  is("a moment, to the second, where the browser is", [text("#moment").length, new Date(text("#moment").replace(" ", "T")).getTime()].join(), "19,1800000000000");
  const point = (s, x, y) => { const b = one(s).getBoundingClientRect(); one(s).dispatchEvent(new PointerEvent("pointermove", { bubbles: true, clientX: b.x + x, clientY: b.y + y })); };
  point("#drawing", 50, 100);
  await shows("#at", "100 50");
  point("#box", 50, 10);
  await shows("#at", "50 10");
  point("#inside", 5, 5);
  await shows("#at", "40 300");
  is("nothing is known yet", text("#known"), "nothing");
  one("#remember").click();
  await shows("#known", "ä 7");
  Object.defineProperty(globalThis, "localStorage", { get() { throw new Error("this site may keep nothing"); } });
  one("#remember").click();
  await shows("#known", "nothing");
  one("#down").click();
  await shows("#at", "300 0");
}
