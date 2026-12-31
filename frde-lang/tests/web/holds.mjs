const is = (what, a, b) => { if (a !== b) throw new Error(`${what}: ${JSON.stringify(a)} and not ${JSON.stringify(b)}`); };
const text = (s) => document.querySelector(s)?.textContent ?? null;
const click = (s) => document.querySelector(`#${s}`).click();
const now = () => { click("see"); return text("#is"); };
async function becomes(what, look, wanted) {
  const end = performance.now() + 20000;
  while (look() !== wanted && performance.now() < end) await new Promise((f) => setTimeout(f, 1));
  is(what, look(), wanted);
}
const shows = (what, wanted) => becomes(what, () => text("#shown"), wanted);
const free = (what) => becomes(`${what}, then`, now, "free");

export default async function () {
  is("at first", now(), "free");
  const panics = (f) => { globalThis.may_panic = true; f(); };
  for (let n = 0; n < 2; n++) {
    click("answers");
    await becomes("an answer that waits", now, "taken");
    await shows("an answer", "7");
    await free("an answer");
    panics(() => click("answers-stops"));
    await becomes("an answer that waits, before it panics", now, "taken");
    await shows("an answer that panics", "failed");
    is("after an answer that panics", now(), "free");
    click("waits");
    is("a calculation that waits", now(), "free");
    await shows("a calculation that waited", "8");
    is("after a calculation that waited", now(), "free");
    click("stops");
    await shows("a calculation that panics", "failed");
    is("after a calculation that panics", now(), "free");
    for (const how of ["acts", "begins-stops", "given"]) {
      const before = Number(text("#done"));
      click(how);
      await becomes(`${how}, while it waits`, now, "taken");
      await becomes(`${how}, done`, () => text("#done"), String(before + 1));
      await free(how);
    }
    for (const how of ["acts-stops", "given-stops"]) {
      const before = text("#done");
      click(how);
      await new Promise((f) => setTimeout(f, 80));
      is(`after ${how}`, now(), "free");
      is(`${how}, not done`, text("#done"), before);
    }
    click("handler-stops");
    is("after a handler that panics", now(), "free");
    click("keeps-stops");
    is("a part of the page from a handler that panics", now(), "looked at");
    click("nothing");
    await free("a part of the page that is gone");
    click("puts-away-stops");
    click("acts");
    click("takes-out");
    is("who gives back only gives back its own", now(), "taken");
    await free("who gave back its own");
  }
}
