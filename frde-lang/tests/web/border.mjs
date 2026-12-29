// Whether each number arrives as it was, and one that is too long stops the program instead: border.mjs border.wasm
import { readFileSync } from "node:fs";
let got;
const page = { whole: (n) => (got = n) - 1, length: (n) => got = n >>> 0, part: (n) => (got = n) + 1 };
const it = new WebAssembly.Instance(new WebAssembly.Module(readFileSync(process.argv[2])), { page }).exports;
let bad = 0;
const is = (what, a, b) => { if (!Object.is(a, b)) { bad++; console.log(`${what}: ${a} instead of ${b}`) } };
const stops = (what, f) => { got = "nothing"; try { is(what, f(), "a stop") } catch (e) { is(what, e instanceof WebAssembly.RuntimeError, true) } is(`${what}, in the page`, got, "nothing") };
is("a negative number", it.whole_back(-3), -7); is("it, in the page", got, -6);
is("the lowest", it.whole_back(2 ** 30), 2 ** 31 - 1); is("it, in the page", got, -(2 ** 31));
is("the highest", it.unsigned_back(2 ** 32 - 2) >>> 0, 2 ** 32 - 1);
is("a fraction", it.part_back(0.5), 1.25);
is("a length", it.length_out(65535, 65537) >>> 0, 2 ** 32 - 1);
is("a length for the page", it.length_in(65535, 65537), 2 ** 32 - 1);
stops("a length that is too long", () => it.length_out(65536, 65536));
stops("one for the page", () => it.length_in(65536, 65537));
stops("one that is written down", () => it.constant_in());
is("an address", it.pointer_out(2 ** 32 - 1) >>> 0, 2 ** 32 - 1);
process.exit(bad ? 1 : 0);
