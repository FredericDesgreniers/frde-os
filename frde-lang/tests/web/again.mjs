const is = (what, a, b) => { if (a !== b) throw new Error(`${what}: ${JSON.stringify(a)} and not ${JSON.stringify(b)}`); };
const one = (s) => document.querySelector(s);
const plain = (s) => one(s).innerHTML.replace(/<!--[^>]*-->| h="[^"]*"/g, "");
async function becomes(what, look, wanted) {
  const end = performance.now() + 10000;
  while (look() !== wanted && performance.now() < end) await new Promise((f) => setTimeout(f, 1));
  is(what, look(), wanted);
}

export default async function () {
  one("#early").click();
  const all = async (n, order) => {
    for (const s of ["#closes", "#one", "#way"]) await becomes(`who it is in ${s} with ${n}`, () => plain(s), `<b>person ${n}</b>`);
    is("rows that never change", plain("#words"), "onetwo");
    is("rows that are a text", plain("#texts"), [order.join(""), "a".repeat(order.length), order.join(""), order.map((r) => `${r}<i>.</i>`).join("")].join("|"));
    await becomes("a text shown until it's there", () => plain("#text"), "a<b>late</b>");
    await becomes("a part shown until it's there", () => plain("#part"), "<b>late</b>");
    await becomes("one that waits, in the place of another", () => plain("#inner"), "<i>done </i><b>late</b>");
    await becomes("what fails", () => plain("#fails"), "<u>no</u>");
  };
  const chosen = () => [...document.querySelectorAll("#chosen select")].map((e) => e.value).join();
  await all(1, [1, 2]);
  is("what is chosen first", chosen(), "1,1,2,1");
  is("what isn't there can't be chosen", one("#picks").value, "");
  one("#again").click();
  await becomes("chosen as soon as it's there", () => one("#picks").value, "c");
  one("#picks").value = "a";
  one("#picks").dispatchEvent(new Event("change"));
  await becomes("a choice of someone", () => one("#picked").textContent, "a");
  one("#fewer").click();
  await becomes("no choice while it's gone", () => one("#picks").value, "");
  one("#again").click();
  await becomes("the same choice again", () => one("#picks").value, "a");
  is("a page that has all doesn't wait for what is gone", performance.now() < 20000, true);
  is("ways that never change", [...document.querySelectorAll("main > div, main > span")].map((e) => e.textContent).join(), "a,none,b,New");
  is("a name from a guard", plain("#guard"), "<b>3</b>");
  one("#busy").focus();
  await fetch("/down");
  await becomes("a handler that changes what it's chosen from", () => one("#busy").className, "changed");
  await new Promise((f) => setTimeout(f, 20));
  is("a choice stays", one("#busy").value, "b");
  is("a fixed value", one("#fixed").value, "a <b>");
  await new Promise((f) => setTimeout(f, Math.max(0, 900 - performance.now())));
  is("the newest answer", plain("#who"), "a browser");
  await becomes("an answer for what it's made of now", () => plain("#three"), "<b>true false false</b>");
  is("an answer to what is asked now", plain("#other"), "<b>person 10</b>");
  is("a tag of one's own", one("feed-item").namespaceURI, one("main").namespaceURI);
  one("#more").click();
  await all(2, [2, 1, 3]);
  is("what is chosen next", chosen(), "1,2,2,2");
  one("#none").click();
  await becomes("no name from a guard", () => plain("#guard"), "<i>other</i>");
  one("#open").click();
  await becomes("closed", () => plain("#closes"), "closed");
  one("#more").click();
  await becomes("closed and changed", () => plain("#one"), "<b>person 3</b>");
  one("#open").click();
  await all(3, [3, 1, 2, 4]);
  is("what is chosen in one that is made again", chosen(), "1,3,2,3");
  await new Promise((f) => setTimeout(f, 60));
  await all(3, [3, 1, 2, 4]);
}
