const is = (what, a, b) => { if (a !== b) throw new Error(`${what}: ${JSON.stringify(a)} and not ${JSON.stringify(b)}`); };
const one = (s) => document.querySelector(s);
const text = (s) => one(s)?.textContent ?? null;
const pause = (ms = 0) => new Promise((f) => setTimeout(f, ms));
async function becomes(what, f, wanted) {
  const end = performance.now() + 20000;
  while (f() !== wanted && performance.now() < end) await pause(1);
  is(what, f(), wanted);
}
const biggest = "18446744073709551615 -170141183460469231731687303715884105728 -0.0 (true, [1, 255])";
const as_they_are = `one </script><b> waits[Some('é'), None] ${biggest}|two 3 of 8[] 1 2 inf (false, [0, 0]) + ${biggest}|three why[] 0 0 1.5 (true, [2, 3])`;
const rows = () => [...document.querySelectorAll("li")].map((e) => e.textContent).join("|");

// Random values that a server takes, next to what Chrome makes of them. They're made of what can end a value, and of how each of those can be hidden.
function styles_stay_apart(script) {
  const is_one_value = new Function(`${/function is_one_value[^]*?\n}\n/.exec(script)[0]}; return is_one_value;`)();
  const pieces = ["url(", "URL(", "xurl(", "-url(", "url (", "u", "url", "(", ")", "[", "]", "[)", "\"", "'", "\"\"", "''", "\\", "/*", "*/", "/", "*", ";position:fixed;", ";", ":", "x:", "a", "1px", " ", "\n", "\t", "\f", "\r", "\u00a0", "\u2003", "\ufeff", "\0", "\x01", "\x7f", "é", ",", "!", "{", "}", "<!--", "-->", "@", "#", "calc(", "var(--b)"];
  const i = document.createElement("i");
  let n = 1, taken = 0;
  const any = (of) => (n = (Math.imul(n, 1664525) + 1013904223) >>> 0, (n >>> 8) % of);
  const wrong = [];
  const look = (v) => {
    if (!is_one_value(v)) return;
    taken++;
    i.setAttribute("style", `background:${v};--own:${v};color:red`);
    if (i.style.color !== "red" || i.style.position) wrong.push(v);
  };
  ["xurl(/*)\"*/);position:fixed;x:\"", "url(\u00a0\");position:fixed;x:\")", "url(a')'';position:fixed;x:''a')", "url([)\0"].forEach(look);
  const ends = ["a\"b);position:fixed;x:\"c)", "a'b);position:fixed;x:'c)", " \"b);position:fixed;x:\"c)", "/*)\"*/);position:fixed;x:\"", "a\"b)"];
  for (let c = 0; c < 0x3100; c++) for (const end of ends) for (const url of ["url(", "a url("]) look(String.fromCharCode(c) + url + end), look(url + String.fromCharCode(c) + end), look(`\"${String.fromCharCode(c)}\"${url}${end}`);
  for (let k = 0; k < 400000; k++) {
    // Most of what is only thrown together is refused, so half of it is closed again.
    let v = "";
    for (let m = 1 + any(8); m > 0; m--) v += pieces[any(pieces.length)];
    if (k % 2) v = ["\"", "'", "url(\"", "url(", "(", "url( '"][any(6)] + v + ["\"", "'", "\")", ")", ")", "')"][any(6)];
    look(v);
  }
  is("styles that become others", wrong.slice(0, 5).join(" | "), "");
  is("enough of them are taken", taken > 20000, true);
}
async function test() {
  // Before anything here runs, as someone sees it who has a slow line.
  const page = await (await fetch("/")).text();
  is("the first part has the answers in it", page.includes("<em>3 of 8</em>"), true);
  is("a text can't end the script that it's in", page.split("</script>").length, page.split("<script").length);
  is("what is ready first comes first", page.indexOf("b came") < page.indexOf("a came"), true);

  const first = one("li"), field = one("#write"), too = one("#write-too"), in_part = one("#write-in-part");
  is("rows", rows(), as_they_are);
  // What someone writes before the script is there.
  field.value = "early";
  one("#early").value = "b";
  await fetch("/go");
  while (!globalThis.$f?.over) await pause(1);
  is("the tags are the ones of the server", one("li") === first && one("#write") === field && one("#write-too") === too && one("#write-in-part") === in_part, true);
  await becomes("what is made from a table and a tree", () => text("#kept"), "5 2 ages came");
  is("and stay as they are", rows(), as_they_are);
  is("what was written stays", field.value, "early");
  await becomes("and is told", () => text("#written"), "early");
  await becomes("and what was chosen", () => `${one("#early").value} ${text("#chosen")}`, "b b");
  is("effects run in the browser, and once", text("#effects"), "1");
  is("elsewhere", one("#dialog").parentNode, document.body);
  const from_the_server = new DOMParser().parseFromString(page, "text/html").querySelectorAll("#styles i");
  is("the styles are there", from_the_server.length, 22);
  for (const i of from_the_server) {
    const names = [...i.style].filter((n) => n !== "--own" && n !== "color" && !n.startsWith("background"));
    is(`a style never becomes another one: ${i.outerHTML}`, names.join(" ") + i.style.color, "red");
  }
  is("what was fixed stays", new DOMParser().parseFromString(page, "text/html").querySelector("#fixed").style.cssText, "color: red; width: 3px;");
  is("the good ones are there", [...from_the_server].filter((i) => i.style.getPropertyValue("--own")).length, 7);
  styles_stay_apart(await (await fetch("/server.js")).text());
  is("what everything inside can use", text("#named"), "inside dark");
  await becomes("something heard", () => text("#ticks"), "7");

  await becomes("a late part", () => text("#b b"), "b came");
  one("#b button").click();
  await becomes("it works", () => text("#b button"), "1");
  await becomes("a failure", () => text("#failed"), "it went wrong");
  await becomes("the last part", () => text("#a b"), "a came");
  one("#a button").click();
  await becomes("it works too", () => text("#a button"), "1");
  is("what waited is gone", one("#wait-a"), null);

  // 4 for the page in this test, and 4 for this page. Taking over asks nothing again.
  one("#count").click();
  await becomes("nothing is asked twice", () => text("#calls"), "10");
  one("#rename").click();
  await becomes("a guess", () => rows().includes("|zwei 3"), true);
  await becomes("an answer", () => text("#action"), "");
  one("#none").click();
  await becomes("what the server refuses", () => text("#action"), "there is no 9");
  one("#stop").click();
  is("what is in a field", [one("#fixed-text").value, one("#its-value").value].join("|"), "fixed <b> & more|a <b>");
  is("a tag of one's own", `${one("#own-tag").localName} ${one("#own-tag").dataset.ofIt} ${text("#own-tag")}`, "my-part 1 my own");
  is("a tag with capitals", one("#gradient").localName, "linearGradient");
  one("#units").click();
  await becomes("many of nothing", () => text("#unit-count"), "3");
  one("#nobody").click();
  await becomes("none of what can't be", () => text("#nobody-said"), "0");
  await becomes("what goes wrong there, without saying how", () => text("#stopped"), "The server couldn't do this");

  const call = (name, body, more) => fetch(`/_call/${name}`, { method: "POST", headers: { "content-type": "application/json" }, body, ...more }).then((a) => a.status);
  const wrong = [
    ["served.rename", "[1]"], ["served.rename", '["1","x"]'], ["served.rename", "[-1,\"x\"]"], ["served.rename", "[1.5,\"x\"]"], ["served.rename", "[4294967296,\"x\"]"],
    ["served.rename", "[1,null]"], ["served.rename", "[1,[]]"], ["served.rename", '[1,"x",2]'], ["served.rename", "{}"], ["served.rename", "null"], ["served.rename", "[1,"],
    ["served.rename", '[1,{"p":1,"len":5}]'], ["served.rename", ""], ["served.late", '["x",1e99]'], ["served.late", '["x",true]'], ["served.rename", `[1,${"[".repeat(1e5)}${"]".repeat(1e5)}]`],
  ];
  // Each part of what `by_many` takes, with something in place of what can't be.
  const fine = ["[]", "[]", "0", "0", "0", "[]", "[]", "3"];
  const by_many = (i, x) => ["served.by_many", `[${fine.map((f, k) => (k === i ? x : f))}]`];
  is("all that can be", await call(...by_many(0, "[]")), 200);
  for (const x of ["0", "null", "[]", "{}", "[0]", '""', "[0,0]", "[5,0]", "5"]) {
    for (const f of ["by_nobody", "by_a_pair", "by_two"]) wrong.push([`served.${f}`, `[${x}]`], [`served.${f}`, x]);
    wrong.push(by_many(0, `[${x}]`), by_many(1, `[[1,${x}]]`), by_many(3, `[${x}]`), by_many(4, `[1,${x}]`), by_many(5, `[${x}]`), by_many(5, `[[5,${x}]]`), by_many(6, `[${x}]`), by_many(7, `[1,${x}]`));
    if (x !== "0") wrong.push(by_many(2, x), by_many(3, x));
  }
  for (const [name, body] of wrong) is(`${name} with ${body.slice(0, 40)}`, await call(name, body), 400);
  // What stops while it has a lock lets go of it, and never makes anyone else wait forever.
  for (const f of ["one_locked", "one_changed", "one_looked_at", "only_once", "twice", "let_go_in_time"]) {
    for (const [i, status] of [[1, 500], [0, 200], [1, f === "only_once" ? 200 : 500], [0, 200]]) is(`${f} with ${i}`, await call(`served.${f}`, `[${i}]`), status);
  }
  const left = async () => (await fetch("/_call/served.left", { method: "POST", headers: { "content-type": "application/json" }, body: "[0]" })).text();
  is("who stops after it began something", await call("served.buy", "[1]"), 500);
  is("and that goes on, with what it has", await left(), '[1,"taken"]');
  await new Promise((f) => setTimeout(f, 60));
  is("until it's done", await left(), "[0,9]");
  is("two at the same time", (await Promise.all([0, 0, 0].map((i) => call("served.let_go_in_time", `[${i}]`)))).join(), "200,200,200");
  is("and the page is still there", (await fetch("/")).status, 200);
  is("too much", await call("served.rename", `[1,"${"x".repeat(2e6)}"]`), 413);
  for (const name of ["first_ones", "served.first_ones", "constructor", "__proto__", "toString", ""]) is(`no such call: ${name}`, await call(name, "[]"), 404);
  is("another kind of body, which any site can send", await call("served.entries", "[]", { headers: { "content-type": "text/plain" } }), 403);
  is("only as a call", (await fetch("/_call/served.entries")).status, 405);
  is("its own script stays with the server", (await fetch("/served.server.js")).status, 404);
  is("nothing changed", rows().startsWith("one </script><b> waits"), true);
  const script = await (await fetch("/served.js")).text();
  is("the browser never gets what only a server does", script.includes("there is no "), false);
}
test.at_once = true;
export default test;
