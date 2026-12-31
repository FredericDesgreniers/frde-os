const is = (what, a, b) => { if (a !== b) throw new Error(`${what}: ${JSON.stringify(a)} and not ${JSON.stringify(b)}`); };
const one = (s) => document.querySelector(s);
const text = (s) => one(s)?.textContent ?? null;
const signs = (s) => document.querySelectorAll(`${s} is-coming`).length;
const busy = () => [...document.querySelectorAll("[aria-busy=true]")].map((e) => e.id || e.localName).join();
// No timer can run in between, so this is what is shown before any answer.
async function click(s) {
  one(s).click();
  for (let i = 0; i < 20; i++) await null;
}
async function becomes(what, f, wanted) {
  const end = performance.now() + 10000;
  while (f() !== wanted && performance.now() < end) await new Promise((f) => setTimeout(f, 1));
  is(what, f(), wanted);
}

export default async function () {
  await click("#open");
  is("a click shows at once what is known", text("h1"), "Here at once");
  is("what isn't yet has a sign", [signs("#name"), signs("#inside"), signs("#part"), signs("ul")].join(), "1,1,2,1");
  is("only one of them for each part of the page", [...document.querySelectorAll("#part is-coming")].filter((e) => getComputedStyle(e).display !== "none").length, 1);
  is("as wide as a word in a text", one("#inside is-coming").getBoundingClientRect().height < 20, true);
  is("not seen if it's quick", getComputedStyle(one("#name is-coming")).opacity, "0");
  is("nobody has to hear of it", one("#name is-coming").getAttribute("aria-hidden"), "true");
  is("nothing is held back", busy(), "own");
  await becomes("the answer", () => text("#name"), "name 1");
  is("all of it", ["#inside", "#part", "ul"].map(text).join("|"), "1|a partanother|row 0 of 1row 1 of 1");
  is("an attribute too", one("#name").title, "name 1");
  is("and no sign is left", signs("main"), 0);
  is("each is made once", text("#counts"), "2 1");

  const row = one("li");
  await click("#next i");
  is("the old ones stay until the next are there", ["#name", "ul", "#of"].map(text).join("|"), "name 1|row 0 of 1row 1 of 1|1");
  is("what was pressed says so, and so does what will change", busy().split(",").filter((s) => ["name", "ul", "next"].includes(s)).join(), "name,ul,next");
  is("but nothing else", one("main").hasAttribute("aria-busy") || one("h1").hasAttribute("aria-busy"), false);
  is("and not what only has an attribute that changes, if there is more in it", [one("#around"), one("#empty")].map((e) => e.hasAttribute("aria-busy")).join(), "false,true");
  await click("#more");
  is("both that were pressed, when their changes become one", ["#next", "#more"].map((s) => one(s).hasAttribute("aria-busy")).join(), "true,true");
  await becomes("the next", () => ["#name", "ul", "#of"].map(text).join("|"), "name 3|row 0 of 3row 1 of 3|3");
  is("which is over then, but not what the page said itself", busy(), "own");
  is("the rows stayed", one("li") === row, true);

  await click("#go");
  is("a button whose action runs", busy(), "own,go");
  await becomes("until it's done", busy, "own");
  is("a page has the last word on how it looks", getComputedStyle(one("#own")).opacity, "1");

  // It also goes to the console, which is wrong everywhere else.
  globalThis.may_panic = true;
  await click("#fail");
  is("waits", [signs("#fails"), text("#fails")].join(), "2,");
  await becomes("says why, once", () => text("#fails"), "try 1 went wrong Try again–");
  is("aloud", one("went-wrong").getAttribute("role"), "alert");
  await click("went-wrong button");
  is("tries again", [busy(), text("#fails")].join(), "button,try 1 went wrong Try again–");
  await becomes("in vain", () => text("#fails"), "try 2 went wrong Try again–");
  await click("went-wrong button");
  await becomes("and then it's right", () => text("#fails"), "1right");
  is("and nothing is left", [one("went-wrong"), busy()].join(), ",");
}
