const is = (what, a, b) => { if (a !== b) throw Error(`${what}: ${a} and not ${b}`); };
const all = (s) => [...document.querySelectorAll(s)], one = (s) => document.querySelector(s);
async function becomes(what, f, b) {
  for (const end = performance.now() + 5000; performance.now() < end; await new Promise((f) => setTimeout(f, 5))) if (f() === b) return;
  is(what, f(), b);
}
const links = (within) => all(`${within} a[href]`).map((a) => a.getAttribute("href"));
const fold = (title) => all(".data-fold > button").find((b) => b.textContent.startsWith(title));
const title = () => one(".data-bar h1").textContent;

const HOSTILE = [
  "", "/", "/db", "/db/", "/other/thing/Aa/one", "/db/nothing", "/db/event/", "/db/event/-1", "/db/event/99999999999999999999999", "/db/event/1e9", "/db/event/1?then=x",
  "/db/between/1", "/db/between/2/1", "/db/between/a/b", "/db/room/%", "/db/room////", "/db/room/%3Cimg%20src=x%20onerror=broken()%3E/a", "/db/in/", "/db/in/%", "/db/in/%F", "/db/in/%zz", "/db/in/%FF%FE%00", "/db/thing/", "/db/thing/%E2%82",
  "/db/thing/<img src=x onerror=broken()>", "/db/thing/%3Cimg%20src=x%20onerror=broken()%3E", "/db/in/%3Cscript%3Ebroken()%3C/script%3E", `/db/thing/${"%41".repeat(100_000)}`, "/db/all?then=-5", "/db/all?then=1?then=2",
];

export default async function () {
  globalThis.broken = () => { throw Error("the address ran as a script"); };
  await becomes("without an address of its own it shows what happened", () => all("tbody tr").length, 1);
  is("what a database says is text", one("tbody").textContent.includes("Put <b>it</b> there"), true);
  is("the program says whether the list of all begins open", fold("Browse").ariaExpanded, "false");
  fold("Browse").click();
  await becomes("and it opens", () => links(".data-fold nav").includes("#/db/all"), true);
  for (const k of ["Aa/", "BB/"]) if (fold(k).ariaExpanded !== "true") fold(k).click();
  await becomes("each kind gets its answer, whatever it's called", () => all(".data-fold .data-go").map((a) => a.textContent).filter((t) => t.startsWith("The ")).join(), "The Aa/one,The BB/one");
  is("every address begins as the program wants", links(".data-sidebar").every((a) => a.startsWith("#/db/")) && links(".data-sidebar").length > 3, true);

  location.hash = "#/db/thing/Aa/one";
  await becomes("the words are those of the program", () => one(".data-pane")?.textContent.includes("The Aa/one"), true);
  is("which also says where else it can be seen", links(".data-pane").includes("#/home"), true);
  location.hash = "#/db/thing/BB/one";
  await becomes("or that it's nowhere else", () => one(".data-pane")?.textContent.includes("The BB/one") && !links(".data-pane").includes("#/home"), true);

  const empty = () => `${one(".data-empty")?.textContent} ${links(".data-strip").filter((a) => a.startsWith("#/db/in/"))}`;
  location.hash = "#/db/in/Empty/";
  await becomes("where nothing is now, the program says what that means and where else to look", empty, "None runs now #/db/in/BB/");
  location.hash = "#/db/in/Empty%20too/";
  await becomes("or only that nothing is there", empty, "Nothing here ");
  location.hash = "#/db/in/Empty/?then=1";
  await becomes("and says nothing of now about another time", empty, "Nothing here ");

  location.hash = "#/db/room/";
  const tiles = () => all(".data-tile"), box = (o) => o.getBoundingClientRect(), map = () => box(one(".data-tiles"));
  await becomes("what takes room is drawn, and what takes none isn't", () => tiles().map((t) => t.querySelector("b").textContent).join(), "large,one,<b>itself</b>");
  const shares = tiles().map((t) => Math.round(100 * box(t).width * box(t).height / (map().width * map().height)));
  is("each is as large as what it stands for", shares.join(), "60,30,10");
  const inside = tiles().every((t) => box(t).left > map().left - 1 && box(t).right < map().right + 1 && box(t).top > map().top - 1 && box(t).bottom < map().bottom + 1);
  const apart = tiles().every((a, i) => tiles().every((b, k) => i === k || box(a).right < box(b).left + 1 || box(b).right < box(a).left + 1 || box(a).bottom < box(b).top + 1 || box(b).bottom < box(a).top + 1));
  is("none lies over another or outside", inside && apart, true);
  is("the rows say the same", one("[aria-label=Name] tbody tr").textContent, "large6.0 kB60.0%60100 B");
  tiles()[0].click();
  await becomes("a press goes inside", () => `${location.hash} ${all(".data-path a").map((a) => a.textContent)}`, "#/db/room/large/ Everything,large/");
  await becomes("and there it goes on", () => links(".data-tiles").join(), "#/db/room/large/large/,#/db/thing/Aa/one");

  for (const [i, address] of HOSTILE.entries()) {
    location.hash = `#${address}`;
    await new Promise((f) => setTimeout(f, 30));
    is(`${address.slice(0, 40)} makes nothing of its own`, all(".data-bench img, .data-bench script").length, 0);
    location.hash = `#/db/event/${i + 2}`;
    await becomes(`after ${address.slice(0, 40)} the page goes on`, () => one(".data-pane h2")?.textContent, `Event ${i + 2}`);
  }
}
