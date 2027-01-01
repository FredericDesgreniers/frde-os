const is = (what, a, b) => { if (a !== b) throw new Error(`${what}: ${JSON.stringify(a)} and not ${JSON.stringify(b)}`); };
const settled = () => new Promise((f) => setTimeout(f));
const one = (s) => document.querySelector(s);
const rows = () => [...document.querySelectorAll(".row")];
const made = (s) => one(s).innerHTML.replace(/<!--[^>]*-->| h="[^"]*"/g, "");
const names = () => rows().map((r) => r.querySelector("span").textContent).join();
async function write(s) {
  one("#new").value = s;
  one("#new").dispatchEvent(new Event("input"));
  await settled();
}
async function click(s) {
  (typeof s === "string" ? one(s) : s).click();
  await settled();
}

// `small.frde` gives short names to what we put on tags, and there are tags that have some of those already.
async function no_tag_has_our_names() {
  const known = /SHORT_ONES_OF_TAGS[^"]*"([^"]*)"/.exec(await (await fetch("/small.frde")).text())[1].split(" ");
  const kinds = Object.getOwnPropertyNames(window).filter((n) => /^(HTML|SVG|MathML).*Element$/.test(n)).map((n) => window[n].prototype);
  for (let kind of [document.createComment(""), document.createTextNode(""), document.createDocumentFragment(), ...kinds]) {
    for (; kind; kind = Object.getPrototypeOf(kind)) for (const n of Object.getOwnPropertyNames(kind)) if (n.length < 4) is(`${n} is in the list of small.frde`, known.includes(n), true);
  }
}

// `names.mjs` looks at the same, but in Node, which doesn't have all that a page has.
async function what_a_page_has_is_known() {
  const known = /OF_THE_BROWSER[^"]*"([^"]*)"/.exec(await (await fetch("/small.frde")).text())[1].split(" ");
  for (const f of ["run", "words", "live", "page", "cross", "names", "over"]) {
    const code = (await (await fetch(`/${f}.js`)).text()).replace(/^\s*\/\/.*$/gm, "").replace(/"(\\.|[^"\\])*"/g, "");
    is(`${f} is one of ours`, code.includes("function "), true);
    for (const [name] of code.matchAll(/(?<![\w$.])[A-Z]\w+/g)) if (name in window) is(`${name} is in the list of small.frde`, known.includes(name), true);
  }
}

export default async function () {
  await no_tag_has_our_names();
  await what_a_page_has_is_known();
  is("a name is text", names(), 'one,<two> & "2"');
  is("a name in an `if`", one("#own").textContent, "a name of the program's own");
  is("an attribute", rows()[1].dataset.id, "2");
  is("a component", one(".box").outerHTML.replace(/<!--[^>]*-->| h="[^"]*"/g, ""), '<div class="box"><h3>A box</h3><em>in</em> it</div>');
  is("a class, and a variable of its style", `${one("#styled").className} ${one("#styled").style.getPropertyValue("--much")}`, "was is 2");
  is("the tag itself", document.activeElement, one("#focused"));
  is("something worked out for a component", one("#shown").textContent, "3");
  is("numbers", one("#numbers").textContent, "1.5 -7 18446744073709551615 é some");

  is("nothing to add yet", one("#add").disabled, true);
  await write("three");
  is("something to add", one("#add").disabled, false);
  const [first, second] = rows();
  first.querySelector("input").value = "stays";
  await click("#add");
  is("added at the start", names(), 'three,one,<two> & "2"');
  is("the field is empty again", one("#new").value, "");
  is("a row stays the same one", rows()[1], first);
  is("so what was written in it is there", rows()[1].querySelector("input").value, "stays");
  is("a component hears of it", one("#shown").textContent, "4");
  await click("#rename");
  is("something in a row changes", names(), 'three,one!,<two> & "2"');
  is("and it stays the same one", rows()[1], first);
  is("nothing went", one("#gone").textContent, "0");
  await click("#rename");
  first.querySelector("span").firstChild.data = first.querySelector("span").firstChild.data.replace("!!", "");
  await click("#turn");
  is("turned around", names(), '<two> & "2",one,three');
  is("still the same ones", rows()[0] === second && rows()[1] === first, true);

  is("nothing chosen", one("#chosen").textContent, "nothing");
  await click(first.querySelector("span"));
  is("chosen", one("#chosen").textContent, "chosen: 1");
  is("only that row says so", rows().map((r) => r.classList.contains("chosen")).join(), "false,true,false");
  await click(rows()[2].querySelector("span"));
  is("another chosen", one("#chosen").textContent, "chosen: 3");
  is("only the other row says so", rows().map((r) => r.classList.contains("chosen")).join(), "false,false,true");

  is("odd", made("#many"), "odd");
  await click(first.querySelector("button"));
  is("gone", names(), '<two> & "2",three');
  is("even", made("#many"), "<i>even</i>");
  await click(rows()[0].querySelector("button"));
  await click(rows()[0].querySelector("button"));
  is("none", made("#many"), "none");
  is("a memo only says what is new", one("#evens").textContent, "5");
  is("and so does an effect", one("#evens-alone").textContent, "5");
  is("each that went said so", one("#gone").textContent, "3");
  is("an effect ran when what it asked for changed", one("#runs").textContent, "8");
  is("what someone looks at stays as it is", one("#lent").textContent, "5 None");
  is("an address is never a program", [...document.querySelectorAll("#links *")].map((a) => a.getAttribute("href") ?? a.getAttribute("action") ?? "-").join(" "), "/a?b=javascript:c - - https://a.example/ - -");
  is("each time around has its own variable", one("#rounds").textContent, "0 10 2 ");

  await write("again");
  one("#new").dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
  await settled();
  is("a key", one("#new").value, "");
}
