// The record shop of `examples/web/crate.frde`, used the way a person would.
const is = (what, a, b) => { if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} and not ${JSON.stringify(b)}`); };
const one = (s) => document.querySelector(s);
const all = (s) => [...document.querySelectorAll(s)];
const wait = (ms) => new Promise((f) => setTimeout(f, ms));
async function until(what, f) {
  for (let i = 0; i < 300; i++) {
    if (f()) return;
    await wait(20);
  }
  throw new Error(`never happened: ${what}`);
}
const card = (title) => all(".card").find((c) => c.querySelector("h3").textContent === title);
const take = (title) => card(title).querySelector(".buy button");
const crate = () => one(".mine p").textContent;
function write(s) {
  const field = one("input[type=search]");
  field.value = s;
  field.dispatchEvent(new Event("input", { bubbles: true }));
}

export default async function () {
  await until("all of it came", () => all(".songs li").length === 6 && one(".notes, .stuck"));
  is("all records", all(".card").length, 20);
  is("the sleeve", one(".sleeve h2").textContent, "Night Bus to Oran");
  if (one(".stuck")) {
    one(".stuck button").click();
    await until("the sleeve came loose", () => one(".notes"));
  }

  const fruit = card("Fruit Market");
  take("Fruit Market").click();
  await wait(0);
  is("taken at once", crate(), "1 record, 27 €");
  is("and it says so", take("Fruit Market").textContent, "In your crate");
  take("Copper Birds").click();
  await wait(0);
  is("guessed that this works too", crate(), "2 records, 74 €");
  await until("the shop refused", () => one(".wrong").textContent.includes("Copper Birds is gone"));
  is("so it went back", crate(), "1 record, 27 €");

  all(".orders button")[1].click();
  await wait(0);
  is("pressed at once", one(".orders .on").textContent, "Year");
  is("while the old order stays", all(".card h3")[0].textContent, "Blue Hour Radio");
  await until("in order of the year", () => all(".card h3")[0].textContent === "Low Ceiling");
  is("the same card has moved", card("Fruit Market"), fruit);

  write("moon");
  await until("found", () => all(".card").length === 1);
  write("nobody");
  await until("nothing found", () => one(".none"));
  is("it says for what", one(".none").textContent, "Nothing with \"nobody\" in the bins.");
  write("");
  await until("all are back", () => all(".card").length === 20);

  card("Salt").querySelector(".look").click();
  await wait(0);
  is("chosen at once", card("Salt").className, "card open");
  await until("another sleeve", () => one(".sleeve h2").textContent === "Salt");
  is("its songs are on the way", all(".songs").length, 0);
  await until("they came", () => all(".songs li").length === 6 && one(".notes, .stuck"));

  one(".mine li button").click();
  await wait(0);
  is("put back at once", crate(), "Empty so far. Take something home.");
}
