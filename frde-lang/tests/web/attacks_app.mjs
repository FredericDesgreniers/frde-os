// An app can't go where it may not, whatever its page does: node attacks_app.mjs <compiler> <app made of attacks.frde>
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const [frde, app] = process.argv.slice(2);
const style_of = (app) => app.includes(".app/") ? path.join(path.dirname(app), "../Resources/page.css") : `${app}.css`;
let bad = 0;
const is = (what, yes, saw) => { if (!yes && ++bad) console.error(`${what}: ${saw}`); };
const ends = (what, ...lines) => { const r = spawnSync(app, ["--script", what], { input: ["size 500 400 1", "mistakes", ...lines].join("\n") + "\n", encoding: "utf8", timeout: 30_000 }); return { ...r, all: JSON.stringify([r.status, r.signal, r.stdout, r.stderr.slice(0, 300)]) }; };

const some = ends("deep", "press #some", "wait 200", "says");
is("what goes deep, but not too deep", some.status === 0 && some.stdout.includes("true and 0 wrong"), some.all);
const far = ends("deep", "press #far", "wait 2000", "says");
is("what goes too deep is stopped there", ["SIGSEGV", "SIGBUS"].includes(far.signal) && far.stdout === "", far.all);
const threads = ends("threads", "says");
is("another thread can't touch the page", threads.status === 101 && threads.stderr.includes("another thread can't touch the page"), threads.all);
const left = ends("left", "wait 1500", "press button", "says");
is("a thread still looks at what was left", left.status === 0 && /^says look1111 and 0 wrong of [1-9]/.test(left.stdout), left.all);
const holds = ends("holds", "press #see", "says", "press #answer", "wait 400", "says", "press #see", "says");
is("what is held gets free when its holder stops before the end", holds.status === 0 && /^says seeanswerfree\nsays seeanswerfree 2 3 4 4 7 2\nsays seeanswerfree/.test(holds.stdout), holds.all);
const sorts = ends("sorts", "says", "press #answer", "wait 300", "press #look", "says");
is("a list of which the sorting stopped has all of it, once", sorts.status === 0 && /^says lookanswer50 of 50\nsays lookanswer50 of 50name 0name 0$/m.test(sorts.stdout), sorts.all);
const changes = ends("changes", "says", "press button", "says");
is("lists and maps are as they were when what they ask stops", changes.status === 0 && /^says true true true true 200 200; look; 200 200\nsays true true true true 200 200; look; 200 200$/m.test(changes.stdout), changes.all);
const lent = ends("lends", "says", "press button", "says");
is("what is lent by who never returns", lent.status === 0 && lent.stdout.match(/all of this stays true$/gm)?.length === 2, lent.all);
fs.writeFileSync(`${app}.allocates.frde`, `use std::{alloc::{GlobalAlloc, Layout, System}, cell::RefCell, sync::Mutex};
struct Counts(Mutex<usize>);
unsafe impl GlobalAlloc for Counts {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 { let mut n = self.0.lock().unwrap(); *n += 1; System.alloc(l) }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { let _n = self.0.lock().unwrap(); System.dealloc(p, l) }
}
#[global_allocator] static ALL: Counts = Counts(Mutex::new(0));
fn main() { web::start(|| { let c: Vec<RefCell<u32>> = (0..100).map(RefCell::new).collect(); fn sum(c: &[RefCell<u32>]) -> u32 { let Some((a, rest)) = c.split_first() else { return 0 }; let a = a.borrow(); *a + sum(rest) } <p>{sum(&c)}</p> }); }
`);
const made = spawnSync(frde, ["build", "--app", `${app}.allocates.frde`, "-o", `${app}-allocates`], { encoding: "utf8" });
const allocates = fs.existsSync(`${app}-allocates`) ? `${app}-allocates` : `${app}-allocates.app/Contents/MacOS/${path.basename(app)}-allocates`;
fs.copyFileSync(style_of(app), style_of(allocates));
const counted = spawnSync(allocates, ["--script"], { input: "size 500 400 1\nmistakes\nsays\n", encoding: "utf8", timeout: 20_000 });
is("an allocator with a lock", made.status === 0 && counted.stdout === "says 4950\n", JSON.stringify([made.stderr, counted]));
const drops = ends("drops", "says");
is("a drop that stops ends the app, and nobody sees the half of it", drops.status === 101 && drops.stderr.includes("a `drop` can't stop before its end"), drops.all);
const over = ends("ends", "says");
is("a thread that borrows and locks at its very end", over.status === 0 && over.stdout === "says 10 handed over\n", over.all);
const links = ends("links", "html", ...[0, 1, 2, 3, 4, 5, 6].map((i) => `press #a${i}`), "press #later", "press button", "press #later");
is("only a page elsewhere or a letter goes to the system", links.status === 0 && !/javascript/i.test(links.stdout) && links.stdout.match(/^opens .*$/gm)?.length === 2 && links.stdout.includes("opens mailto:a@b"), links.all);
const gone = ends("gone", "press input", "key End", "key Enter", "key Backspace", "key ArrowLeft", "key Delete", "write x", "key Home", "key ArrowRight", "key Backspace", "says");
is("a text that the page changes under who writes in it", gone.status === 0, gone.all);

for (const [what, source, says] of [
  ["what only the framework may touch", "fn main() { let n = web::native::tree::of(0x10 as *const ()); web::start(|| <p>{n.tag.len()}</p>); }", "`native` is private"],
  ...[
    ["in a cell", "KEPT.with(|k| k.set(Some(c.borrow())));"], ["in a box for good", "let _: &'static _ = Box::leak(Box::new(c.borrow_mut()));"],
    ["in a list", "let mut all = vec![]; all.push(m.lock().unwrap());"], ["and forgotten", "std::mem::forget(c.borrow());"], ["where it's never dropped", "let g = std::mem::ManuallyDrop::new(c.borrow()); let _: &'static u32 = &**g;"],
    ["for a function that forgets it", "Some(m.lock().unwrap()).map(std::mem::forget);"], ["where it may not be yet", "let _ = std::mem::MaybeUninit::new(c.borrow_mut());"],
    ["for when it's gone", "let g = m.lock().unwrap(); web::on_gone(move || drop(g));"],
  ].map(([what, does]) => [`what is borrowed, put away ${what}`, `use std::cell::*; thread_local! { static KEPT: Cell<Option<Ref<'static, u32>>> = const { Cell::new(None) }; }
fn main() { let c: &'static RefCell<u32> = Box::leak(Box::new(RefCell::new(1))); let m: &'static std::sync::Mutex<u32> = Box::leak(Box::new(std::sync::Mutex::new(1)));
  web::start(move || { ${does} <p>"a"</p> }); let _ = (c, m, &KEPT); }`, "an app can't put away what it has borrowed or locked"]),
  ["a change that reads a file, which the server has another one of", `#[web::shared] struct All { n: u64 } #[web::change] fn f(all: &mut All) { all.n = std::fs::read("a").map_or(0, |b| b.len() as u64); }
#[cfg(server)] fn main() {} #[cfg(not(server))] fn main() { web::start(|| <b on:click={|| f()}>"a"</b>) }`, "the server has another computer around it"],
  ["a change that reads what the app tells its server", `#[web::shared] struct All { n: u64 } #[web::change] fn f(all: &mut All) { let mut s = String::new(); let _ = std::io::stdin().read_line(&mut s); all.n = s.len() as u64; }
#[cfg(server)] fn main() {} #[cfg(not(server))] fn main() { web::start(|| <b on:click={|| f()}>"a"</b>) }`, "and runs in another program"],
  ["a signal for another thread", "fn main() { let (n, set) = web::signal(1); std::thread::spawn(move || n.get()); web::start(|| <p>{n}</p>); }", "Send"],
]) {
  fs.writeFileSync(`${app}.wrong.frde`, `#![forbid(unsafe_code)]\n${source}\n`);
  const r = spawnSync(frde, ["build", "--app", `${app}.wrong.frde`, "-o", `${app}.wrong`], { encoding: "utf8" });
  is(`${what} is refused`, r.status === 1 && r.stderr.includes(says), r.stderr.slice(0, 400));
}
if (!bad) console.log("attacks: an app stays where it may be");
process.exit(bad ? 1 : 0);
