const is = (what, a, b) => { if (a !== b) throw new Error(`${what}: ${JSON.stringify(a)} and not ${JSON.stringify(b)}`); };
const one = (s) => document.querySelector(s), all = (s) => [...document.querySelectorAll(s)], box = (s) => one(s).getBoundingClientRect();
async function becomes(what, f, wanted) {
  const end = performance.now() + 10000;
  while (f() !== wanted && performance.now() < end) await new Promise((f) => setTimeout(f, 1));
  is(what, f(), wanted);
}
const button = (name) => all("button").find((b) => (b.ariaLabel ?? b.textContent) === name);
const rows = () => all("tbody tr").length, foot = () => one("main .data-foot").textContent;
const has_room = matchMedia("(min-width: 900px)").matches;

export default async function () {
  await becomes("the rows", rows, 40);
  is("they are narrow", all("tbody tr").every((r) => r.offsetHeight <= (matchMedia("(pointer: coarse)").matches ? 37 : 29)), true);
  is("a long name doesn't make the page wider", document.documentElement.scrollWidth <= innerWidth, true);
  is("the page itself doesn't scroll, its table does", [document.documentElement.scrollHeight <= innerHeight, one(".data-table").scrollHeight > one(".data-table").clientHeight].join(), "true,true");
  one(".data-table").scrollTop = 300;
  is("the names of the columns stay in sight", Math.round(box("thead th").top - box(".data-table").top), 0);
  one(".data-table").scrollTop = 0;
  is("the sidebar is there if there is room", button("Sidebar").getAttribute("aria-pressed") === "true", has_room);
  const was = box(".data-page").left;
  button("Sidebar").click();
  await becomes("and it opens and shuts", () => one(".data-bench").classList.contains("is-open"), !has_room);
  if (has_room) is("which gives its room to the page", [was > 0, box(".data-page").left].join(), "true,0");
  button("Sidebar").click();
  await becomes("and back", () => one(".data-bench").classList.contains("is-open"), has_room);
  is("what is folded isn't there", all(".data-fold nav").length, 1);
  all(".data-fold > button")[1].click();
  await becomes("until it's opened", () => all(".data-quiet").map((q) => q.textContent).join(), "Nothing here");
  all(".data-fold > button")[0].click();
  await becomes("and what was open folds", () => [all(".data-go").length, all(".data-fold > button").map((b) => b.ariaExpanded).join()].join(), "0,false,true");

  if (!has_room) await becomes("the sidebar is out of the way", () => box(".data-sidebar").right <= 0, true);
  is("no row has to hold what is laid over it, as not every browser lets it", getComputedStyle(one("tbody tr")).position, "static");
  const first = all("tbody tr")[2].getBoundingClientRect();
  const leads_to = (x) => document.elementFromPoint(x, first.top + 10)?.closest("a")?.getAttribute("href");
  is("the whole row leads to one place", [first.left + 4, (first.left + Math.min(first.right, innerWidth)) / 2, Math.min(first.right, innerWidth) - 30].map(leads_to).join(), "#3,#3,#3");
  document.elementFromPoint(first.left + 4, first.top + 10).click();
  await becomes("a row leads somewhere wherever it's pressed", () => one(".data-pane h2")?.textContent, "Trade 3");
  is("and is the one that's here", all("tbody tr[aria-current]").map((r) => r.cells[0].textContent).join(), "3");
  one("a[aria-label=Close]").click();
  await becomes("the pane is gone again", () => one(".data-pane"), null);

  const find = one(".data-find input");
  find.value = "Trade 1";
  find.dispatchEvent(new Event("input"));
  await becomes("what is sought", () => [rows(), foot()].join(), "11,11 of 40 rows");
  find.value = "nobody";
  find.dispatchEvent(new Event("input"));
  await becomes("what is said if nothing is found, and only then", () => [rows(), getComputedStyle(one(".data-empty")).display].join(), "0,block");
  find.value = "";
  find.dispatchEvent(new Event("input"));
  await becomes("all of them", () => [rows(), getComputedStyle(one(".data-empty")).display].join(), "40,none");
  button("Only two").click();
  await becomes("how many there are follows", () => [rows(), foot()].join(), "2,2 rows");
}
