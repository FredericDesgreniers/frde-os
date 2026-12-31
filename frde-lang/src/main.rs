//! frde-lang: a language in the family of Rust that is quick to compile, checks who owns what, and
//! proves what it can instead of checking it while the program runs.
//!
//! Owns: what a program means, whether it may run, and the instructions that it becomes: for a computer, a program on Linux, or a web page.
//! Never: accepts something unsafe that Rust would refuse, or knows anything about frde_os but how its JSON is derived.
//! Instead: which files the system is made of is in the scripts here, and what programs find ready made is in `std`.
//! Distrusts: every program: what it can't prove, it checks when the program runs, or refuses. And what it kept from the last time, which `front` and `keep` look over.
// The tree of a program says all that was read, also what nobody asks for yet.
#![allow(dead_code, unused_assignments)]
mod ast;
mod build;
mod check;
mod contract;
mod globals;
mod defs;
mod fits;
mod front;
mod infer;
mod js;
mod json_derive;
mod keep;
mod konst;
mod layout;
mod lex;
mod link;
mod noted;
mod lives;
mod lower;
mod mac;
mod marks;
mod mono;
mod own;
mod own_fns;
mod parse;
mod pieces;
mod run;
mod said;
mod tables;
mod tag;
mod tree;
pub mod wasm;
mod whole;
// Those of these that are layers of their own already.
use {frde_base as util, frde_code::{asm, emit}, frde_fast as opt, frde_form::{mir, ty}, frde_ir as ir};
use std::{path::PathBuf, time::Instant};
use noted::Whole;
use util::*;

#[global_allocator]
static HEAP: util::Bump = util::Bump;

/// Where the standard library is: next to the compiler's sources, or where FRDE_STD says.
fn std_root() -> PathBuf {
    std::env::var("FRDE_STD").map_or(concat!(env!("CARGO_MANIFEST_DIR"), "/std/lib.frde").into(), PathBuf::from)
}

struct Clock(Instant, bool);
impl Clock {
    fn lap(&mut self, what: &str) {
        if self.1 {
            eprintln!("{:>8.1} ms  {what}", self.0.elapsed().as_secs_f64() * 1e3);
        }
        self.0 = Instant::now();
    }
}

/// Everything in the program.
fn look(clock: &mut Clock) {
    declarations(([0; 4], 0), (defs::early(), defs::early_impls()));
    clock.lap("declarations");
    let n = check(&|_| true);
    each(&(0..defs::funcs()).filter(|f| !defs::sig(*f).returned_impl_traits.is_empty()).collect::<Vec<_>>(), |f| fits::check_hidden(*f));
    stop_if_failed();
    clock.lap(&format!("check and build {n} functions"));
}
/// What was declared between these: how many functions, constants, types, traits and impls there were.
fn declarations(from: ([u32; 4], u32), to: ([u32; 4], u32)) {
    let all = |k: usize| (from.0[k]..to.0[k]).collect::<Vec<_>>();
    let impls: Vec<u32> = (from.1..to.1).collect();
    // An impl can be in the way of others for the same trait.
    let mut traits = all(3);
    traits.extend(impls.iter().filter_map(|i| Some(defs::impl_trait(*i)?.0)).filter(|t| *t < from.0[3]));
    traits.sort_unstable();
    traits.dedup();
    each(&all(2), |a| fits::check_adt(*a));
    each(&all(0), |f| fits::check_sig(*f));
    each(&impls, |i| fits::check_impl(*i));
    each(&traits, |t| fits::check_trait(*t));
    each(&defs::inherent_names_that_several_impls_have(from.1..to.1), |(h, n)| fits::check_inherent(*h, *n));
    each(&all(1), |c| fits::check_static(*c));
    if !failed() {
        each(&tables::declared(from.0[2]..to.0[2], from.1..to.1), tables::check);
    }
}
/// The bodies of those that `needs` wants, with all that is declared in them.
fn check(needs: &(dyn std::ops::Fn(Whole) -> bool + Sync)) -> usize {
    // Checking can declare more, in blocks that macros make.
    let (mut f, mut k) = (0, 0);
    let nodes = util::Nodes::new();
    let mut bodies = vec![];
    while f < defs::funcs() || k < defs::konsts() {
        let all: Vec<Whole> = (f..defs::funcs()).map(Whole::Fn).chain((k..defs::konsts()).map(Whole::ConstOrStatic)).filter(|w| needs(*w)).collect();
        (f, k) = (defs::funcs(), defs::konsts());
        bodies.extend(all.iter().copied().zip(each(&all, |w| globals::check(*w, &nodes).map(Box::new))).filter_map(|(w, c)| Some((w, c?))));
    }
    declarations((defs::early(), defs::early_impls()), (defs::counts(), defs::impls()));
    let dyns = std::mem::take(&mut *defs::WRITTEN_DYNS.lock().unwrap());
    each(&dyns.into_iter().flat_map(|(t, l)| l.into_iter().map(move |x| (t, x))).collect::<Vec<_>>(), |(t, (binds, at))| fits::check_dyn(*t, binds, *at));
    stop_if_failed();
    let finished = each_given_away(bodies, |(w, c)| globals::finish(w, *c));
    stop_if_failed();
    finished.len()
}

fn run() {
    let mut all: Vec<String> = std::env::args().skip(1).collect();
    let word = all.first().filter(|w| ["build", "check", "run", "test"].contains(&w.as_str())).cloned();
    // What comes after the file belongs to the program, with `run` and `test`.
    let mut its = vec![];
    if let Some(word) = &word {
        all.remove(0);
        if let (Some(at), "run" | "test") = (all.iter().position(|a| is_file(a)), word.as_str()) {
            its = all.split_off(at + 1);
        }
    }
    match all.first().map(|a| a.as_str()) {
        Some("-h" | "--help" | "help") => return println!("{HELP}"),
        Some("-V" | "--version") => return println!("frde {VERSION}"),
        _ => {}
    }
    if all.is_empty() {
        eprintln!("{HELP}");
        std::process::exit(2);
    }
    if all.iter().any(|a| a == "--server") {
        return make_both_sides(all);
    }
    let made = std::env::temp_dir().join(format!("frde-{}", std::process::id())).to_string_lossy().into_owned();
    let mut sources = vec![defs::Source { name: "std", root: std_root(), features: vec![], may_only_name: None }];
    let mut out = None;
    let mut with = vec![];
    let mut sure = false;
    let mut proven = String::new();
    let mut target = link::Target::Linux(0x400000);
    let mut system = "linux";
    let mut script = false;
    let mut rest = all.iter();
    while let Some(a) = rest.next() {
        if a == "-o" {
            out = rest.next().cloned();
        } else if a == "--with" {
            let Some(p) = rest.next() else { return wrong("--with needs a file") };
            match std::fs::read(p).ok().and_then(|b| link::Piece::read(&b)) {
                Some(p) => with.push(p),
                None => error(Span(0), format!("{p} isn't something that can be linked")),
            }
        } else if a == "--proven" {
            let Some(names) = rest.next().and_then(|p| std::fs::read_to_string(p).ok()) else { return wrong("--proven needs a file with names") };
            proven = names;
        } else if a == "--marks" {
            marks::ON.store(true, std::sync::atomic::Ordering::Relaxed);
        } else if a == "--sure" {
            sure = true;
        } else if a == "--at" {
            let Some(at) = rest.next().and_then(|n| u64::from_str_radix(n.trim_start_matches("0x"), 16).ok()) else { return wrong("--at needs an address") };
            target = link::Target::Linux(at);
        } else if a == "--efi" {
            target = link::Target::Efi;
        } else if a == "--web" || a == "--node" {
            target = link::Target::Web(None);
            system = if a == "--web" { "unknown" } else { "node" };
        } else if a == "--js" || a == "--js=server" || a == "--js=from-a-server" {
            let _ = js::FOR.set(match a.as_str() { "--js" => js::For::Page, "--js=server" => js::For::Server, _ => js::For::PageFromAServer });
            (script, target, system) = (true, link::Target::Web(None), "unknown");
            sources.insert(1, defs::Source { name: "web", root: std_root().with_file_name("web.frde"), features: vec![], may_only_name: Some(vec![]) });
        } else if a == "--room" {
            let (Some(room), link::Target::Web(_)) = (rest.next().and_then(|n| n.parse().ok()), target) else { return wrong("--room comes after --web, and needs a number of MB") };
            target = link::Target::Web(Some(room));
        } else if let Some((name, path)) = a.split_once('=') {
            // name=path, name=path:feature,feature or name=path:feature:crate,crate
            let (path, features) = path.split_once(':').unwrap_or((path, ""));
            let (features, uses) = features.split_once(':').map_or((features, None), |(f, u)| (f, Some(u.split(',').map(String::from).collect())));
            if features.split(',').any(|f| f == "test") {
                testing(true);
            }
            sources.push(defs::Source { name: name.to_string().leak(), root: path.into(), features: features.split(',').map(String::from).collect(), may_only_name: uses });
        } else if is_file(a) {
            let name = std::path::Path::new(a).file_stem().unwrap().to_string_lossy().replace('-', "_");
            let test = word.as_deref() == Some("test");
            testing(test);
            if word.as_deref() == Some("build") && out.is_none() {
                out = Some(name.clone());
            }
            sources.push(defs::Source { name: name.leak(), root: a.into(), features: if test { vec!["test".into()] } else { vec![] }, may_only_name: None });
        } else {
            return wrong(&format!("`{a}` isn't a file of frde-lang, or something to choose"));
        }
    }
    let go = matches!(word.as_deref(), Some("run" | "test"));
    if go {
        out = Some(made.clone());
    }
    let mut clock = Clock(Instant::now(), std::env::var("FRDE_TIMES").is_ok());
    let web = matches!(target, link::Target::Web(_));
    let unix: &[&str] = if system == "linux" && !web { &["unix"] } else if js::is_for(js::For::Server) { &["server"] } else { &[] };
    parse::configure(unix, &[("target_os", system), ("target_arch", if script { "js" } else if web { "wasm32" } else { "x86_64" }), ("target_pointer_width", "64"), ("target_endian", "little")]);
    // Which program this is, wherever it's compiled.
    let low = matches!(target, link::Target::Linux(at) if at < 1 << 30) && with.is_empty();
    frde_code::ADDRESSES_FIT_IN_31_BITS.store(low, std::sync::atomic::Ordering::Relaxed);
    let what = format!("{system} {low} {} {:?}", target == link::Target::Efi, sources.iter().map(|s| (s.name, short(&s.root.to_string_lossy()).to_string(), &s.features, &s.may_only_name)).collect::<Vec<_>>());
    // In doubt, when someone wants to see how it goes, and with marks, which only the instructions have, nothing comes from before.
    let anew = cfg!(any(feature = "doubt", feature = "sound")) || ["FRDE_SHOW", "FRDE_STEPS"].iter().any(|n| std::env::var(n).is_ok()) || marks::ON.load(std::sync::atomic::Ordering::Relaxed);
    let folder = std::env::var("FRDE_KEEP").ok().filter(|f| !anew && !f.is_empty()).map(PathBuf::from);
    // There is time for it while the sources are read.
    let before = folder.map(|f| std::thread::spawn(move || keep::Files::read(f, &what)));
    defs::read_all(&sources);
    let mut before = before.and_then(|b| b.join().ok()?);
    clock.lap("read");
    let mut front = before.as_mut().map(front::Front::new);
    if front.as_ref().is_some_and(|f| f.nothing_outside_of_bodies_changed()) {
        clock.lap("what changed");
        let n = check(&|w| front.as_ref().unwrap().needs(w));
        let there = front.as_mut().unwrap().load();
        clock.lap(&format!("check {n} functions"));
        if !there {
            look(&mut clock);
        }
    } else {
        look(&mut clock);
    }
    whole::stop_if_a_check_fails(|w| front.as_ref().is_none_or(|f| f.needs(w)));
    clock.lap("checks while compiling");
    let show = std::env::var("FRDE_SHOW").unwrap_or_default();
    if !show.is_empty() {
        (0..defs::funcs()).filter(|f| defs::fn_name(*f) == show).filter_map(globals::fn_body).for_each(|b| eprintln!("{show}\n{b}"));
    }
    if script {
        return write_script(out, &sources);
    }
    let roots = whole::roots();
    let mut all = roots.clone();
    all.extend(whole::all_prove_fns());
    let all = whole::needed(&all);
    if clock.1 {
        clock.lap(&format!("lower {}", whole::sorts(&all)));
    }
    stop_if_failed();
    let said = whole::known(&all);
    stop_if_failed();
    if clock.1 {
        clock.lap("said");
    }
    if let Some(f) = front {
        f.save(&all);
        clock.lap("keep the first half");
    }
    globals::forget_bodies();
    let kept = keep::Kept::new(before);
    if clock.1 {
        clock.lap("names");
    }
    let left = whole::optimise(&all, &roots, &kept);
    if clock.1 {
        clock.lap(&format!("optimise {}", whole::sorts(&left)));
    }
    let asked = whole::prove_fns_and_listed(&all, &proven);
    let left = whole::narrow_with_facts_of_the_whole_program(&left, &roots, &asked, &said, &kept);
    whole::check_proofs(&asked);
    // What was shown is looked at again when in doubt, and that gets in the way of showing the rest.
    if !proven.is_empty() && !cfg!(feature = "doubt") {
        whole::check_listed_as_if_prove_fns(&asked, &proven);
    }
    if sure {
        whole::tell_which_can_never_fail(&left);
    }
    let all = left;
    if clock.1 {
        clock.lap(&format!("narrow {}", whole::sorts(&all)));
    }
    if !show.is_empty() {
        for g in &all {
            if let globals::Global::Code(i) = globals::get(*g) {
                if mono::inst_name(i).starts_with(&show) {
                    eprintln!("{}\n{}", mono::inst_name(i), whole::made(*g).unwrap());
                }
            }
        }
    }
    // What is wrong with the program is no reason to make all of it again.
    if failed() {
        kept.save();
    }
    stop_if_failed();
    let bytes = out.is_some().then(|| link::link(&roots, target, &with, &kept));
    clock.lap(&format!("link {} kB", bytes.as_ref().map_or(0, |b| b.len()) / 1024));
    let told = if clock.1 { kept.told() } else { String::new() };
    kept.save();
    clock.lap(&format!("keep: {told}"));
    stop_if_failed();
    if let (Some(p), Some(bytes)) = (out, bytes) {
        if let Err(e) = std::fs::write(&p, bytes) {
            return wrong(&format!("{p} can't be written: {e}"));
        }
        #[cfg(unix)]
        std::fs::set_permissions(&p, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        clock.lap("write");
    }
    if go {
        let end = std::process::Command::new(&made).args(its).status();
        let _ = std::fs::remove_file(&made);
        // A program that was stopped has no number of its own.
        std::process::exit(end.map_or(1, |e| e.code().unwrap_or(101)));
    }
}

// WHY: they differ from the first line on, by what `cfg!(server)` says, so they are two programs.
fn make_both_sides(mut all: Vec<String>) {
    all.retain(|a| a != "--server");
    let out = match all.iter().position(|a| a == "-o") {
        Some(i) if i + 1 < all.len() => all.drain(i..i + 2).nth(1).unwrap(),
        _ => std::path::Path::new(all.last().unwrap()).with_extension("js").file_name().unwrap().to_string_lossy().into_owned(),
    };
    let stem = out.trim_end_matches(".js");
    let me = std::env::args().next().unwrap();
    let begin = |how: &str, out: String| std::process::Command::new(&me).arg("build").arg(how).args(&all).arg("-o").arg(out).spawn();
    let both = [begin("--js=server", format!("{stem}.server.js")), begin("--js=from-a-server", format!("{stem}.js"))];
    let are_made = both.map(|c| c.and_then(|mut c| c.wait()).is_ok_and(|s| s.success()));
    if are_made != [true, true] {
        std::process::exit(1);
    }
}
fn write_script(out: Option<String>, sources: &[defs::Source]) {
    let Some(main) = whole::main_fn() else { return wrong("a script needs a `main`") };
    let stem = out.as_ref().map_or("page", |o| o.trim_end_matches(".js"));
    let name = stem.rsplit('/').next().unwrap_or(stem);
    let made = js::make(main, name.trim_end_matches(".server"));
    stop_if_failed();
    if out.is_none() {
        return;
    }
    let css = sources.last().map(|s| s.root.with_extension("css")).and_then(|p| std::fs::read(p).ok());
    let mut all = vec![(format!("{stem}.js"), made.script.clone().into_bytes())];
    if js::is_for(js::For::PageFromAServer) {
        all.push((format!("{stem}.css"), css.unwrap_or_default()));
    } else if js::is_for(js::For::Page) && !made.parts_of_the_page.is_empty() {
        all.push((format!("{stem}.html"), js::page(name, &made).into_bytes()));
        all.push((format!("{stem}.css"), css.unwrap_or_default()));
    }
    for (p, bytes) in all {
        if let Err(e) = std::fs::write(&p, bytes) {
            return wrong(&format!("{p} can't be written: {e}"));
        }
    }
}

/// As in Cargo.toml, which isn't there when the compiler makes itself.
const VERSION: &str = "0.1.0";
const HELP: &str = "frde-lang: Rust's rules, compiled in a blink, with proofs built in.

Usage:
  frde run <file> [arguments]       compile a program and run it
  frde test <file> [names]          run its #[test] functions
  frde check <file>                 look for mistakes and check proofs, without making a program
  frde build <file> [-o <program>]  make a program

Options:
  --web            make WebAssembly for a web page
  --room <MB>      after --web: never let it have more memory than this
  --js             make JavaScript, and a page if the program has tags
  --server         make JavaScript for a page that begins on a server, and for that server
  --node           make WebAssembly for node.mjs, which is next to the compiler's source
  --efi            make a program that starts without an operating system
    --at <address>   put a program for Linux there in memory
  --sure           list which functions can never fail
  --proven <file>  refuse the program unless the functions named in this file can never fail
  --with <file>    link a finished piece of machine code into it
  -h, --help       show this
  -V, --version    show the version

Libraries go in front, as name=path[:feature,feature[:library,library]]. The last part says which others it can name.";

/// Programs that run tests, in which `debug_assert!` counts.
fn testing(on: bool) {
    whole::TESTING.store(on, std::sync::atomic::Ordering::Relaxed);
    mac::DEBUG_ASSERTS_ARE_ON.store(on, std::sync::atomic::Ordering::Relaxed);
}
fn is_file(a: &str) -> bool {
    !a.starts_with('-') && !a.contains('=') && (a.ends_with(".frde") || a.ends_with(".rs"))
}
fn wrong(why: &str) {
    eprintln!("error: {why}\n\n{HELP}");
    std::process::exit(2);
}

fn main() {
    util::start_names();
    let _ = util::LIBRARY.set(std_root());
    let foreign = |g| matches!(globals::get(g), globals::Global::Foreign(_));
    let _ = frde_code::OUTER.set(frde_code::Outer { foreign, panics: marks::panics, data: globals::data });
    let _ = ir::NAME_OF_GLOBAL.set(globals::name);
    let _ = ty::NAMES.set(defs::called);
    let _ = ty::ENDLESS.set(defs::endless);
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| {
        usual(i);
        if let Some(i) = lower::NOW.get() {
            eprintln!("in {}", mono::inst_name(i));
        }
    }));
    on_big_stack(run);
}
