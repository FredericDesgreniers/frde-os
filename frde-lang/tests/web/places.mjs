const is = (what, a, b) => { if (a !== b) throw new Error(`${what}: ${JSON.stringify(a)} and not ${JSON.stringify(b)}`); };
const one = (s) => document.querySelector(s);
const plain = (s) => one(s).innerHTML.replace(/<!--[^>]*-->| h="[^"]*"/g, "");
async function becomes(what, look, wanted) {
  const end = performance.now() + 10000;
  while (look() !== wanted && performance.now() < end) await new Promise((f) => setTimeout(f, 1));
  is(what, look(), wanted);
}
const names = (s) => [...document.querySelectorAll(s)].map((e) => e.namespaceURI.split("/").pop()).join();
const row = (...cells) => `<tr>${cells.map((c) => `<td>${c}</td>`).join("")}</tr>`;

export default async function () {
  const all = async (n, order) => {
    const even = n % 2 === 0;
    await becomes("cells", () => plain("#cells"), `<tbody>${row("Tea", n)}${row("a", n, "a", n)}</tbody>`);
    is("rows that are components", plain("#rows"), `<tbody>${row("Tea", n)}${row("Milk", n)}</tbody>`);
    is("rows of all kinds", plain("#group"), `<tbody><tr><th>one</th></tr>${even ? "<tr><th>even</th></tr>" : ""}${order.map((r) => row(r, ".")).join("")}</tbody>`);
    await becomes("rows that wait", () => plain("#late"), `<tbody>${row(`late 9${n}`)}${row("end")}</tbody>`);
    is("rows of several", plain("#pairs"), `${order.map((r) => `<dt>${r}</dt><dd>${n}</dd>`).join("")}<dt>end</dt>`);
    is("what can be chosen", plain("#choose optgroup"), order.map((r) => `<option>${r}</option>`).join(""));
    is("points", names("#points circle"), Array(n).fill("svg").join());
    is("a point can be seen", one("#points circle:last-of-type").getBBox().width, 8);
    is("a chart", names("svg:not([id]) *"), Array(even ? 7 : 5).fill("svg").join());
    is("a page in there", names(".page"), "xhtml");
    is("what is shown", plain("#shown"), even ? `it is <b>even</b>${order.map((r) => `<i>${r}</i>`).join("")}` : "");
    is("twice", plain("#phrase"), `<span>a <b>${n}</b> b|a <b>${n}</b> b</span>`);
    is("a text that is one way of an `if`", plain("#way"), n > 3 ? "<b>many</b>" : `only ${n}`);
    is("elsewhere", [...document.querySelectorAll("body > .else")].map((e) => e.textContent).join(), `x,${n}`);
  };
  await all(1, [1, 2]);
  one("#more").click();
  await all(2, [2, 1, 3]);
  const typed = one("#second");
  one("#more").click();
  await all(3, [3, 1, 2, 4]);
  is("the same way of a match stays", one("#second"), typed);
  one("#more").click();
  await all(4, [4, 2, 1, 3, 5]);
  is("another way", plain("#tabs"), "end");
}
