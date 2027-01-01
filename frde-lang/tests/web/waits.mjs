const is = (what, a, b) => { if (a !== b) throw new Error(`${what}: ${JSON.stringify(a)} and not ${JSON.stringify(b)}`); };
const one = (s) => document.querySelector(s);
const text = (s) => one(s)?.textContent ?? null;
const all = (s) => [...document.querySelectorAll(s)].map((e) => e.firstChild.data).join();
// WHY: no timer can run in between, however busy the computer is, so this is what is shown before any answer.
async function click(s) {
  one(s).click();
  for (let i = 0; i < 20; i++) await null;
}
async function becomes(what, f, wanted) {
  const end = performance.now() + 20000;
  while (f() !== wanted && performance.now() < end) await new Promise((f) => setTimeout(f, 1));
  is(what, f(), wanted);
}

export default async function () {
  await click("#pay");
  await becomes("what was read before the wait", () => text("#paid"), "28");
  // WHY: the first answer must not be there before anyone looks.
  await click("#start");
  is("it loads", text("#loading"), "loading");
  is("and all else is there", text("#count"), "0");
  is("what everything inside can use", text("#tone"), "dark");
  await becomes("the first answer", () => all("#list li"), "a 1,a 2,a 3");
  await becomes("what a function was given, until it is done", () => text("#looks"), "((7, 3), 13, 4)");
  await becomes("what is chosen by its value", () => text("#opened") + text("#tab"), "[a light 4]b none 4");
  one("#opens").click();
  await becomes("another one, that fails", () => text("#opened") + text("#tab"), "failed: no");
  await becomes("who heard that it's gone", () => [...text("#gone")].sort().join(""), "abc");
  one("#opens").click();
  await becomes("and back", () => text("#opened"), "[a light 4]");
  await becomes("what an object was, that a function took", () => text("#runs"), "1");
  await becomes("what is held by who waits", () => text("#holds"), "3 8 0 1 1 3 true true");
  is("and what comes from it", text("#twice"), "6");
  is("no longer loading", one("#loading"), null);

  await click("#slow");
  is("a change waits as a whole", text("#team"), "a");
  is("the old list stays", all("#list li"), "a 1,a 2,a 3");
  is("and says so", one("#list").className, "old");
  is("but one can look ahead", text("#newest"), "slow");
  await click("#other");
  is("another change goes ahead", text("#count"), "1");
  await click("#b");
  await becomes("the last question counts", () => all("#list li"), "b 1,b 2,b 3");
  is("together with its question", text("#team"), "b");
  is("and isn't old", one("#list").className, "");
  await new Promise((f) => setTimeout(f, 80));
  is("a late answer to another question is nothing", all("#list li"), "b 1,b 2,b 3");

  await click("#bad");
  await becomes("what fails", () => one("#wrong")?.firstChild.data, "there is no such team");
  is("lands with its question", text("#team"), "bad");
  await click("#wrong button");
  await becomes("and tries again", () => all("#list li"), "a 1,a 2,a 3");
  is("without the error", one("#wrong"), null);

  const robots = (of) => [...document.querySelectorAll(`${of} p`)].map((p) => p.textContent.replace("go", "")).join();
  const row = one("#robots p"), only = one("#first p"), inside = [one("#robots u"), one("#first u")];
  await click("#robots p button");
  is("a guess in a row", robots("#robots"), "r1works1?,r2rests0");
  await click("#first p button");
  is("a guess in the only one", robots("#first"), "r1works1?");
  await click("#rename");
  is("a row goes on while something in it is guessed", robots("#robots"), "r1+works1?,r2+rests0");
  is("the only one too", robots("#first"), "r1+works1?");
  await click("#swap");
  is("a guess moves with its row", robots("#robots"), "r2+rests0,r1+works1?");
  await click("#swap");
  await click("#robots p:nth-child(2) button");
  await click("#one-works");
  await becomes("the end of one guess leaves the other", () => robots("#robots"), "r1+works1,r2+works1?");
  await click("#works");
  await becomes("what was guessed has come", () => robots("#robots"), "r1+works1,r2+works1");
  await becomes("in the only one too", () => robots("#first"), "r1+works1");
  is("the same rows all along", one("#robots p") === row && one("#first p") === only, true);
  is("nothing in them was made anew", one("#robots u") === inside[0] && one("#first u") === inside[1], true);
  await click("#pair span button");
  await click("#next");
  is("a guess about what has no id", text("#pair span"), "a!1more");
  await becomes("and its end", () => text("#pair span"), "a1more");
  const were_gone = +text("#robots-gone");
  await click("#robots p button");
  await click("#none");
  is("nothing is left of a row that goes while it guesses", robots("#robots") + robots("#first"), "");
  await becomes("each is gone once", () => text("#robots-gone"), String(were_gone + 3));
  is("a list of ours", all("#own li"), "x,y");
  await click("#own li:nth-child(2) button");
  is("gone at once", all("#own li"), "x");
  is("while it runs", text("#action"), "runs");
  await becomes("and back when it fails", () => all("#own li"), "x,y");
  await becomes("which it says", () => text("#action"), "stillit stays");
  await click("#own li button");
  is("gone at once too", all("#own li"), "y");
  await becomes("and it stays gone", () => text("#action"), "still");
  is("in the answer itself", all("#own li"), "y");

  await becomes("fails twice", () => text("#flaky"), "failed 1again");
  await click("#flaky button");
  await becomes("fails twice", () => text("#flaky"), "failed 2again");
  await click("#flaky button");
  await becomes("and then works", () => text("#flaky"), "worked at 3");
  await becomes("in order", () => text("#together").trim(), "firstsecond");
  await becomes("in pieces", () => text("#ticks"), "3");

  is("nothing elsewhere", one("#dialog"), null);
  await click("#open");
  is("elsewhere on the page", one("#dialog").parentNode, document.body);
  await click("#open");
  is("gone with what it belongs to", one("#dialog"), null);
  is("and told", text("#closed"), "1");
}
