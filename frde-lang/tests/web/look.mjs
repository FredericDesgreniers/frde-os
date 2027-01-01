const is = (what, a, b) => { if (a !== b) throw new Error(`${what}: ${JSON.stringify(a)} and not ${JSON.stringify(b)}`); };
const one = (s) => document.querySelector(s), all = (s) => [...document.querySelectorAll(s)];
const looks = (s, name) => getComputedStyle(one(s))[name];
async function becomes(what, f, wanted) {
  const end = performance.now() + 10000;
  while (f() !== wanted && performance.now() < end) await new Promise((f) => setTimeout(f, 1));
  is(what, f(), wanted);
}
const rows = () => all(".ui-list")[0].querySelectorAll(".ui-item").length;
const button = (name) => all("button").find((b) => b.textContent === name);

export default async function () {
  await becomes("the rows", rows, 1);
  is("what isn't given isn't there", all(".ui-card h3").map((h) => h.textContent).join(), "Vacuum,Blinds,Rows,Chart,To");
  is("what is said if a list is empty, and only then", all(".ui-nothing").map((e) => getComputedStyle(e).display === "none").join(), "true,false");
  is("the page that one is on", all("a.ui-card").map((a) => a.getAttribute("aria-current")).join(), "true,");
  is("a tone colors a fill", looks(".ui-stat .ui-bar > i", "backgroundColor"), "rgb(238, 90, 76)");
  is("and a word", looks(".ui-stat[data-tone] > b", "color"), "rgb(122, 73, 0)");
  is("a row that leads somewhere, and says that it's here", [one("a.ui-item").getAttribute("href"), one("a.ui-item").getAttribute("aria-current")].join(), "#a,true");
  await document.fonts.ready;
  is("it has the letters of the system", document.fonts.check("15px Inter") && [...document.fonts].some((f) => f.status === "loaded"), true);
  is("a bar as long as what it says", one(".ui-stat .ui-bar > i").style.width, "40%");
  is("and one as long as its share", all(".ui-chart i").map((i) => i.style.width).join(), "50%,100%");
  is("tall enough for a finger", all("main button").every((b) => b.offsetHeight >= 40), true);

  button("Three").click();
  await becomes("a choice looks pressed at once", () => all(".ui-choices [aria-pressed=true]").map((b) => b.textContent).join(), "Three");
  is("while the old rows are still there", rows(), 1);
  await becomes("until the new ones come", rows, 3);
  is("one of them has nothing at its side", all(".ui-list")[0].querySelectorAll(".ui-item > :nth-child(2) > span").length, 2);

  const slider = one(".ui-slider");
  slider.value = 70;
  slider.dispatchEvent(new Event("input"));
  await becomes("a slider follows the finger", () => slider.style.getPropertyValue("--at"), "70%");
  is("but says nothing yet", one(".ui-stat[data-tone] > b").textContent, "40%");
  slider.dispatchEvent(new Event("change"));
  await becomes("until it's let go", () => one(".ui-stat[data-tone] > b").textContent, "70%");
  button("Empty").click();
  await becomes("and it goes where it's told", () => [slider.value, slider.style.getPropertyValue("--at")].join(), "0,0%");

  is("what can't be pressed", button("Off").disabled, true);
  const [name, password] = all(".ui-field input");
  is("a password isn't shown", password.type, "password");
  name.value = "Ada";
  name.dispatchEvent(new Event("input"));
  await becomes("what is typed", () => one("main p.ui-note").textContent, "Ada is written");
  button("Go").click();
  await becomes("what went wrong", () => all("main .ui-notice").at(-1).textContent, "No room");
  is("in its color", getComputedStyle(all("main .ui-notice").at(-1)).color, "rgb(159, 32, 25)");
}
