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

const settles = () => new Promise((f) => setTimeout(f, 20));
const points = (edge, type, x) => { edge.dispatchEvent(new PointerEvent(type, { bubbles: true, pointerId: 7, clientX: x })); return settles(); };
async function becomes_later(what, width) {
  const again = document.createElement("iframe");
  again.style = "position:fixed;inset:0;width:100%;height:100%;border:0";
  again.src = location.pathname;
  document.body.append(again);
  const sidebar = () => again.contentDocument?.querySelector(".data-sidebar");
  await becomes(`${what}: it opens`, () => again.contentDocument?.querySelectorAll("tbody tr").length, 40);
  await settles();
  await becomes(what, () => Math.round(sidebar().getBoundingClientRect().width), width);
  again.remove();
}

export default async function () {
  if (parent !== window) return new Promise(() => {});
  await becomes("the rows", rows, 40);
  is("they are narrow", all("tbody tr").every((r) => r.offsetHeight <= (matchMedia("(pointer: coarse)").matches ? 37 : 29)), true);
  is("a long name doesn't make the page wider", document.documentElement.scrollWidth <= innerWidth, true);
  is("the page itself doesn't scroll, its table does", [document.documentElement.scrollHeight <= innerHeight, one(".data-table").scrollHeight > one(".data-table").clientHeight].join(), "true,true");
  if (!has_room) {
    const bar = getComputedStyle(one(".data-bar")), its = box(".data-bar");
    is("an iPhone blurs the top of an installed page unless a solid bar is fixed there", [bar.position, its.top, its.width === innerWidth, bar.backgroundColor === getComputedStyle(one(".data-bench")).backgroundColor].join(), "fixed,0,true,true");
    is("the bar covers nothing", box(".data-beside").top >= its.bottom, true);
  }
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

  if (has_room) {
    const wide = () => Math.round(box(".data-sidebar").width), kept = () => localStorage.getItem("Width of the sidebar"), usual = wide(), held = [];
    const edge = one(".data-edge");
    edge.setPointerCapture = (id) => held.push(id);
    await points(edge, "pointermove", 500);
    await points(edge, "pointerdown", usual + 2);
    for (const x of [usual + 32, usual + 62, usual + 62]) await points(edge, "pointermove", x);
    await becomes("the edge goes where it's dragged, and doesn't jump", wide, usual + 60);
    is("also when the pointer is elsewhere", held.join(), "7");
    await points(edge, "pointermove", 5);
    await becomes("something always stays of the sidebar", wide, 180);
    await points(edge, "pointermove", 5000);
    await becomes("and of the page", () => Math.round(box(".data-page").width), 320);
    await points(edge, "pointermove", usual + 42);
    await points(edge, "pointerup", usual + 42);
    await points(edge, "pointermove", 300);
    await becomes("until it's let go", wide, usual + 40);
    is("which the browser remembers", kept(), String(usual + 40));
    edge.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, key: "ArrowRight" }));
    await becomes("keys move it too, and that is remembered as well", () => [wide(), kept()].join(), `${usual + 56},${usual + 56}`);
    await becomes_later("whoever comes back finds it as it was", usual + 56);
    await points(edge, "pointerdown", usual + 54);
    await points(edge, "pointercancel", usual + 54);
    await points(edge, "pointermove", usual + 90);
    await becomes("a drag that the browser ends is over", () => [wide(), kept()].join(), `${usual + 56},${usual + 56}`);
    edge.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, key: "Home" }));
    await becomes("a key goes back to the usual width", () => [wide(), kept()].join(), `${usual},`);
    edge.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    await becomes("and back to the usual width", () => [wide(), kept()].join(), `${usual},`);
    for (const nonsense of ["NaN", "1e999", "wide"]) {
      localStorage.setItem("Width of the sidebar", nonsense);
      await becomes_later(`${nonsense} is no width`, usual);
    }
    localStorage.setItem("Width of the sidebar", "5");
    await becomes_later("a width that nobody could see or take hold of becomes the least one", 180);
    localStorage.clear();
  }
  if (!has_room) await becomes("the sidebar is out of the way", () => box(".data-sidebar").right <= 0, true);
  is("no row has to hold what is laid over it, as not every browser lets it", getComputedStyle(one("tbody tr")).position, "static");
  const first = all("tbody tr")[2].getBoundingClientRect();
  const leads_to = (x) => document.elementFromPoint(x, first.top + 10)?.closest("a")?.getAttribute("href");
  is("the whole row leads to one place", [first.left + 4, (first.left + Math.min(first.right, innerWidth)) / 2, Math.min(first.right, innerWidth) - 30].map(leads_to).join(), "#3,#3,#3");
  globalThis.may_panic = true;
  document.elementFromPoint(first.left + 4, first.top + 10).click();
  await becomes("a row leads somewhere wherever it's pressed", () => one(".data-pane h2")?.textContent, "Trade 3");
  is("and is the one that's here", all("tbody tr[aria-current]").map((r) => r.cells[0].textContent).join(), "3");
  if (matchMedia("(min-width: 1100px)").matches) {
    const edge = one(".data-edge.is-right"), x = box(".data-pane").left, usual = Math.round(box(".data-pane").width);
    edge.setPointerCapture = () => {};
    for (const [type, at] of [["pointerdown", x], ["pointermove", x - 50], ["pointerup", x - 50]]) await points(edge, type, at);
    await becomes("the pane gets wider to the left", () => Math.round(box(".data-pane").width), usual + 50);
  }
  const heading = one(".data-part > h3"), colour = (e) => getComputedStyle(e).backgroundColor;
  is("a part begins with a bar of its own colour", colour(heading) !== colour(one(".data-pane")) && heading.offsetWidth === one(".data-part").offsetWidth, true);
  is("through which nothing shows that scrolls under it", [getComputedStyle(heading).position, colour(heading).startsWith("rgb(")].join(), "sticky,true");

  const table = (name) => one(`table[aria-label=${name}]`).parentElement, sign = (name, s) => table(name).querySelector(`tbody > ${s}`);
  const empty = (name) => { const e = table(name).querySelector(".data-empty"); return e ? getComputedStyle(e).display : "none"; };
  const sides = (name, s) => { const [t, e] = [table(name), sign(name, s)].map((e) => e.getBoundingClientRect()); return [e.left - t.left, t.right - e.right].map(Math.round).join(); };
  const first_column = (name) => Math.round(table(name).querySelector("th").getBoundingClientRect().width);
  await becomes("what stands for rows that are on their way", () => !!sign("Late", "is-coming") && !!sign("None", "is-coming"), true);
  is("is as wide as the table, without its sides", sides("Late", "is-coming"), "12,12");
  is("and as high as three rows", sign("Late", "is-coming").offsetHeight, 3 * (matchMedia("(pointer: coarse)").matches ? 36 : 28));
  is("there is only one sign, also if what is said of none is on its way", [...table("Late").querySelectorAll("is-coming")].filter((s) => s.offsetHeight > 0).length, 1);
  is("nobody says that there is nothing before that's known", table("Late").textContent.includes("Nothing came"), false);
  await becomes("what went wrong", () => sign("Fails", "went-wrong")?.textContent, "It broke Try again");
  globalThis.may_panic = false;
  is("is as wide as the table too", sides("Fails", "went-wrong"), "12,12");
  is("and isn't nothing", empty("Fails"), "none");
  is("neither makes a column wider", [first_column("Late") < 60, first_column("Fails") < 60, table("Late").scrollWidth <= table("Late").clientWidth].join(), "true,true,true");
  sign("Fails", "went-wrong").querySelector("button").click();
  await becomes("asked again, it comes", () => [sign("Fails", "went-wrong"), sign("Fails", "tr")?.textContent].join(), ",1came");
  button("Let it come").click();
  await becomes("the rows take the place of what stood for them", () => [sign("Late", "is-coming"), sign("Late", "tr")?.textContent, empty("Late")].join(), ",1came,none");
  await becomes("and nothing is said to be nothing", () => [sign("None", "is-coming"), empty("None")].join(), ",block");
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
