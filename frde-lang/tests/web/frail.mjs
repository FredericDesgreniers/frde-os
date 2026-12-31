const is = (what, a, b) => { if (a !== b) throw new Error(`${what}: ${JSON.stringify(a)} and not ${JSON.stringify(b)}`); };
const text = (s) => document.querySelector(s)?.textContent ?? null;
async function becomes(what, s, wanted) {
  const end = performance.now() + 20000;
  while (text(s) !== wanted && performance.now() < end) await new Promise((f) => setTimeout(f, 1));
  is(what, text(s), wanted);
}

export default async function () {
  await becomes("what is asked and heard", "#asked", "asked heard");
  let rows = "oneone", acts = "act", gone = "";
  for (let n = 1; n < 5; n++) {
    document.querySelector("#go").click();
    rows += "moremore";
    acts += ",act";
    gone += n > 1 ? ",once" : "once";
    await becomes("a guess", "#guessed", "guessed!");
    // Each value that was ever in the memo still counts, because nobody knows who has it.
    is("how many have it, what effects were given, and what ran when something went", text("#said"), `${3 + n} ${acts} ${gone}`);
    is("a memo", text("#memo"), `memo5${n}`);
    is("which one it is", text("#is"), n % 2 ? "0 1" : "1 0");
    is("rows", text("ul"), rows);
    await becomes("what it was before the guess", "#guessed", "guessed");
    is("the same question again", text("#asked"), "asked heard");
  }
}
