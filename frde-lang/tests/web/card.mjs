const is = (what, a, b) => { if (a !== b) throw new Error(`${what}: ${JSON.stringify(a)} and not ${JSON.stringify(b)}`); };
const settled = () => new Promise((f) => setTimeout(f));

export default async function () {
  const card = document.querySelector(".card");
  const [h2, p, i] = ["h2", "p", "i"].map((n) => card.querySelector(n));
  is("title", h2.textContent, "tags");
  is("count", p.textContent, "3 of 8 tests");
  is("width", i.style.width, "37%");
  const changed = [];
  new MutationObserver((all) => changed.push(...all)).observe(card, { subtree: true, childList: true, characterData: true, attributes: true });
  card.querySelector("button").click();
  await settled();
  is("count after a click", p.textContent, "4 of 8 tests");
  is("width after a click", i.style.width, "50%");
  is("what a click changes", changed.map((c) => c.type).sort().join(), "attributes,characterData");
  const button = card.querySelector("button");
  for (let n = 0; n < 4; n++) button.click();
  await settled();
  is("count at the end", p.textContent, "8 of 8 tests");
  is("button at the end", card.querySelector("button"), null);
  is("last line", card.lastElementChild.outerHTML, "<b>Landed</b>");
}
