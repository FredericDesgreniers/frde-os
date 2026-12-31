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
  is("who is around", text("#tones"), "none(a(b)a)");
  is("the same children twice", text("#twice"), "0|0");
  is("children that can be left out", text("#maybe"), "head 0/rest");
  is("what a value shows", text("#then"), "even00");
  one(".counts").click();
  await shows("#then", "even10");
  is("a match", text("#match"), "zero");
  is("rows", text("#rows"), "one0two!01");
  one("#more").click();
  await shows("#then", "");
  await shows("#gone", "even");
  is("each of the children", text("#twice") + text("#maybe"), "1|1head 1/rest");
  is("a tag from a match", one("#match").innerHTML.includes("<b"), true);
  is("no dialog yet", one("dialog"), null);
  one("#more").click();
  await becomes("a dialog", () => one("dialog")?.open, true);
  is("its text is chosen", one("#chosen").selectionEnd, 9);
  is("what a value shows now", text("#then"), "even0many2");
  is("text from a match", text("#match"), "2!");
  globalThis.may_panic = true;
  one("#more").click();
  await becomes("a panic in a part", () => one("#again") !== null, true);
  is("its dialog is gone", one("dialog"), null);
  one("#again").click();
  await new Promise((f) => setTimeout(f, 20));
  is("it panics again", one("#again") !== null, true);
  one("#more").click();
  await shows("#match", "5");
  one("#again")?.click();
  await shows("#fails", "4");
  globalThis.may_panic = false;
  // One that was made for a change that still waited, and then again, is gone too.
  await becomes("each that is gone", () => text("#gone").startsWith("even,even"), true);
  one("#rows li").click();
  await becomes("a row that is open", () => text("#rows"), "one3 open0two!01");
  is("and says so", one("#rows li").className, "open");
  const first = one("#rows li");
  one("#change").click();
  await becomes("rows that moved", () => text("#rows"), "two01one?3 open0three012");
  is("the same tag", one("#rows li:nth-child(2)"), first);
  const input = one("#text");
  input.value = "hello";
  input.dispatchEvent(new Event("input", { bubbles: true }));
  await shows("#count", "5 long");
  const sent = new Event("submit", { bubbles: true, cancelable: true });
  one("#form").dispatchEvent(sent);
  is("a form isn't sent by itself", sent.defaultPrevented, true);
  await shows("#said", "sent hello");
  input.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
  is("what is typed", input.value, "");
  await shows("#said", "sent hello,cleared");
  is("nothing", text("#count"), "0 nothing");
  one("#seen").click();
  await shows("#said", "sent hello,cleared,seen 10");
}
