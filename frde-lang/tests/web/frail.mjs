const is = (what, a, b) => { if (a !== b) throw new Error(`${what}: ${JSON.stringify(a)} and not ${JSON.stringify(b)}`); };
const text = (s) => document.querySelector(s)?.textContent ?? null;
async function becomes(what, s, wanted) {
  const end = performance.now() + 20000;
  while (text(s) !== wanted && performance.now() < end) await new Promise((f) => setTimeout(f, 1));
  is(what, text(s), wanted);
}

export default async function () {
  await becomes("what is asked and heard", "#asked", "asked heard");
  await becomes("what was changed before it was there, and after", "#early", "3 1");
  // What came from a server is there from the start, so the first one is acted on too.
  await becomes("an effect is given each thing once", "#acts", globalThis.$f ? "n0,n1,n2,n3" : "n1,n2,n3");
  is("what is in a `Cell` is there once, whoever looks", text("#taken"), "5 part - memo's - - - -");
  let rows = "oneone", acts = "act";
  for (let n = 1; n < 5; n++) {
    document.querySelector("#go").click();
    rows += "moremore";
    acts += ",act";
    await becomes("a guess", "#guessed", "guessed!");
    const [many, acted, gone] = text("#said").split(" ");
    // Each value that was ever in the memo still counts, because nobody knows who has it. It can also have been worked out for a change that waits.
    is("how many have it", Number(many) >= 3 + n, true);
    is("what effects were given", acted, acts);
    is("what ran when something went", gone.replaceAll("once", "").replaceAll(",", ""), "");
    is("a memo", text("#memo"), `memo5${n}`);
    is("which one it is", text("#is"), n % 2 ? "0 1" : "1 0");
    is("rows", text("ul"), rows);
    await becomes("what it was before the guess", "#guessed", "guessed");
    is("the same question again", text("#asked"), "asked heard");
  }
}
