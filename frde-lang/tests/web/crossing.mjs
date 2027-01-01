// Whether what types nobody thought of hold is the same after it went from a script to a program and back: crossing.mjs frde folder [how many] [from which seed]
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
const [frde, folder, many = "3", from = "1"] = process.argv.slice(2);
let seed;
const random = (n) => { seed = (Math.imul(seed ^ (seed >>> 15), 0x2c1b3c6d) + 0x9e3779b9) | 0; return ((seed ^ (seed >>> 13)) >>> 0) % n; };
const one_of = (l) => l[random(l.length)];
const times = (n, f) => Array.from({ length: n }, (_, i) => f(i));

const whole = (name, ...all) => ({ name, value: () => one_of([...all, "0", "1", "7"]) });
const SIMPLE = [
  whole("u8", "255"), whole("i8", "-128", "127", "-1"), whole("u16", "65535"), whole("i32", "-2147483648", "2147483647", "-1"), whole("u32", "4294967295"),
  whole("u64", "9007199254740991", "9007199254740992", "18446744073709551615"), whole("i64", "-9007199254740991", "-9007199254740992", "-9223372036854775808"),
  whole("u128", "340282366920938463463374607431768211455", "9007199254740993"), whole("i128", "-170141183460469231731687303715884105728", "170141183460469231731687303715884105727", "-9007199254740992"), whole("usize", "18446744073709551615"),
  { name: "f64", value: () => one_of(["0.0", "-0.0", "1.5", "0.1", "-1e300", "5e-324", "1e21", "f64::NAN", "f64::INFINITY", "f64::NEG_INFINITY"]) },
  { name: "f32", value: () => one_of(["0.0", "-0.0", "0.1", "3.4e38", "1e-45", "f32::NAN", "f32::NEG_INFINITY"]) },
  { name: "bool", value: () => one_of(["true", "false"]) },
  { name: "char", value: () => one_of(["'a'", "'\\0'", "'é'", "'😀'", "'\\u{10ffff}'", "'\\u{d7ff}'"]) },
  { name: "String", value: () => `String::from(${one_of(['""', '"a"', '"</script>\\"\\\\"', '"\\u{1}\\n\\t\\u{7f}"', '"é😀\\u{2028}"', '"null"', '"[0]"'])})` },
  { name: "()", value: () => "()" },
];
let declared, named;
const nobody = { name: "Nobody", value: null };
const values = (ts) => ts.every((t) => t.value);
const type = (deep) => {
  if (deep === 0 || random(4) === 0) return one_of(random(5) || !named.length ? SIMPLE : named);
  const t = () => type(deep - 1);
  return one_of([
    () => { const a = t(); return { name: `Vec<${a.name}>`, value: () => (a.value ? `vec![${times(random(4), a.value).join(", ")}]` : "vec![]") }; },
    () => { const a = random(12) ? t() : nobody; return { name: `Option<${a.name}>`, value: () => (a.value && random(4) ? `Some(${a.value()})` : "None") }; },
    () => { const a = t(); return { name: `Box<${a.name}>`, value: a.value && (() => `Box::new(${a.value()})`) }; },
    () => { const a = t(), n = random(4); return { name: `[${a.name}; ${n}]`, value: a.value && (() => `[${times(n, a.value).join(", ")}]`) }; },
    () => { const a = times(1 + random(4), t); return { name: `(${a.map((x) => `${x.name},`).join(" ")})`, value: values(a) ? () => `(${a.map((x) => `${x.value()},`).join(" ")})` : null }; },
    () => { const [a, b] = random(10) ? [t(), t()] : [t(), nobody]; return { name: `Result<${a.name}, ${b.name}>`, value: () => (b.value && (!a.value || random(2)) ? `Err(${b.value()})` : `Ok(${a.value()})`) }; },
  ])();
};
const fields = (deep) => {
  const all = times(random(4), () => (random(15) ? type(deep) : nobody)), has_names = random(2);
  // A part that means something to JavaScript is one like any other.
  const names = ["o", "k", "is", "then", "r#type", "a_", "constructor", "x"].sort(() => random(3) - 1).slice(0, all.length);
  const written = all.map((t, i) => (has_names ? `${names[i]}: ${t.name}` : t.name)).join(", ");
  return {
    all,
    written: all.length === 0 ? "" : has_names ? ` { ${written} }` : `(${written})`,
    is_a_tuple: all.length > 0 && !has_names,
    value: values(all) ? () => (all.length === 0 ? "" : has_names ? ` { ${all.map((t, i) => `${names[i]}: ${t.value()}`).join(", ")} }` : `(${all.map((t) => t.value()).join(", ")})`) : null,
  };
};
const DERIVES = "#[derive(Clone, Debug, Crosses)] #[allow(dead_code)]";
const declare = (n) => {
  const name = `T${n}`;
  let value;
  if (random(6) === 0) {
    declared.push(`${DERIVES} struct ${name} { v: u32, next: Option<Box<${name}>>, more: Vec<${name}> }`);
    value = (deep = 2) => `${name} { v: ${random(9)}, next: ${deep && random(2) ? `Some(Box::new(${value(deep - 1)}))` : "None"}, more: vec![${times(deep ? random(3) : 0, () => value(deep - 1)).join(", ")}] }`;
  } else if (random(5) === 0) {
    const t = type(1);
    declared.push(`${DERIVES} struct ${name}<A, B: Clone> { a: A, b: Option<B> }`);
    named.push({ name: `${name}<${t.name}, u8>`, value: t.value && (() => `${name} { a: ${t.value()}, b: ${one_of(["None", "Some(3)"])} }`) });
    return;
  } else if (random(2)) {
    const f = fields(2);
    declared.push(`${DERIVES} struct ${name}${f.written}${f.written && !f.is_a_tuple ? "" : ";"}`);
    value = f.value && (() => `${name}${f.value()}`);
  } else {
    const all = times(1 + random(4), () => fields(1));
    declared.push(`${DERIVES} enum ${name} { ${all.map((f, i) => `V${i}${f.written}`).join(", ")} }`);
    const can = all.map((f, i) => [f, i]).filter(([f]) => f.value);
    value = can.length ? () => { const [f, i] = one_of(can); return `${name}::V${i}${f.value()}`; } : null;
  }
  named.push({ name, value: value && (() => value()) });
};

const damaged = (s) => {
  const i = random(s.length + 1), rest = s.slice(i + random(3));
  return s.slice(0, i) + one_of(["", "", "0", "1", "-", "[", "]", ",", "null", "\"", "[]", "{", "\\", " ", "9007199254740993", "\"-0\"", "1e999", "\\ud800", "true"]) + rest;
};
fs.mkdirSync(folder, { recursive: true });
let bad = 0;
const wrong = (what) => { bad++; console.log(what); };
for (let i = Number(from); i < Number(from) + Number(many); i++) {
  seed = i * 7919;
  [declared, named] = [[`${DERIVES} enum Nobody {}`], []];
  times(14, declare);
  const used = [...named, ...times(26, () => type(3))].filter((t) => t.value);
  const calls = used.map((t, k) => `#[server] async fn back${k}(v: ${t.name}) -> Result<${t.name}, String> { Ok(v) }
fn all${k}() -> Vec<${t.name}> { vec![${times(4, t.value).join(", ")}] }`);
  const several = used.slice(0, 5);
  const file = path.join(folder, `c${i}.frde`), out = path.join(folder, `c${i}`);
  fs.writeFileSync(file, `use web::Crosses;
${declared.join("\n")}
${calls.join("\n")}
#[server] async fn several(${several.map((t, k) => `v${k}: ${t.name}`).join(", ")}) -> Result<String, String> { Ok(format!("{:?}", (${several.map((_, k) => `v${k}`).join(", ")},))) }
fn is(k: usize, a: String, b: String) { if a != b { println!("{k}: {a}\\n   became {b}"); } }
#[cfg(not(server))]
fn main() { let _ = web::promise(|| {
  ${used.map((_, k) => `for v in all${k}() { let before = format!("{v:?}"); match back${k}(v).await { Ok(v) => is(${k}, before, format!("{v:?}")), Err(e) => println!("${k}: {before}: {e}") } }`).join("\n  ")}
  ${several.map((t, k) => `let v${k} = ${t.value()};`).join(" ")}
  let before = format!("{:?}", (${several.map((_, k) => `v${k}.clone()`).join(", ")},));
  is(1000, format!("{:?}", several(${several.map((_, k) => `v${k}`).join(", ")}).await), format!("{:?}", Ok::<String, String>(before)));
  println!("done");
}); }
#[cfg(server)]
fn main() {
  let at = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
  let port = at.local_addr().unwrap().port();
  println!("{port}");
  web::Server::run(&std::sync::Arc::new(web::Server::new([format!("127.0.0.1:{port}")])), at)
}
`);
  const made = spawnSync(frde, ["build", "--serve", file, "-o", out], { encoding: "utf8", timeout: 60000 });
  if (made.status) { wrong(`${file} doesn't compile:\n${made.stderr.split("\n").slice(0, 9).join("\n")}`); continue; }
  const server = spawn(out, { stdio: ["ignore", "pipe", "pipe"] });
  let complained = "", is_over = false;
  server.stderr.on("data", (b) => (complained += b));
  server.on("exit", () => (is_over = true));
  const port = await new Promise((f) => server.stdout.once("data", (b) => f(Number(b))));
  const here = `http://127.0.0.1:${port}`;
  const script = path.join(`${out}.page`, `c${i}.mjs`);
  fs.copyFileSync(path.join(`${out}.page`, `c${i}.js`), script);
  const sent = [];
  const [log, real_fetch] = [process.stdout.write.bind(process.stdout), globalThis.fetch];
  let said = "";
  globalThis.fetch = (at, how) => { sent.push([at, how.body]); return real_fetch(here + at, how); };
  process.stdout.write = (s) => ((said += typeof s === "string" ? s : Buffer.from(s).toString()), true);
  const write = fs.writeSync;
  fs.writeSync = (fd, b, ...rest) => (fd === 1 ? ((said += Buffer.from(b).toString()), b.length) : write(fd, b, ...rest));
  await import(path.resolve(script));
  for (const until = Date.now() + 20000; !said.includes("done\n") && Date.now() < until; ) await new Promise((f) => setTimeout(f, 5));
  [process.stdout.write, globalThis.fetch, fs.writeSync] = [log, real_fetch, write];
  if (said !== "done\n") wrong(`${file}:\n${said.slice(0, 1500) || "nothing was said"}`);
  // Whatever else comes is refused, or is something that the type can hold: then it's the same again the next time.
  const ask = async (at, body) => { const a = await real_fetch(here + at, { method: "POST", headers: { "content-type": "application/json" }, body }); return [a.status, await a.text()]; };
  const damage = async (n) => {
    for (; n > 0 && !is_over; n--) {
      const [at, body] = one_of(sent), other = damaged(random(2) ? body : damaged(body));
      const [status, first] = await ask(at, other);
      if (status !== 200 && status !== 400) wrong(`${file}: ${at} says ${status} to ${other}`);
      if (status !== 200 || at.endsWith("several")) continue;
      // What is nothing is left out of an answer, and written in a call.
      const v = first.startsWith("[0,") ? first.slice(3, -1) : "0";
      const [again, second] = await ask(at, `[${v}]`);
      if (again !== 200 || first !== second) wrong(`${file}: ${at} makes ${first} of ${other}, and then ${again} ${second}`);
    }
  };
  if (sent.length) await Promise.all(times(6, () => damage(60)));
  if (is_over || complained) wrong(`${file}: the program said ${complained}`);
  server.kill();
}
process.exit(bad ? 1 : 0);
