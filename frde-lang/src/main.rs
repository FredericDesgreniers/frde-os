//! frde-lang: a language in the family of Rust that is quick to compile, checks who owns what, and
//! proves what it can instead of checking it while the program runs.
//!
//! Owns: what a program means, whether it may run, and the instructions that it becomes: for a computer, a program on Linux, a web page, or the server of one, in JavaScript or as a program.
//! Never: accepts something unsafe that Rust would refuse, or knows anything about frde_os but how its JSON is derived.
//! Instead: which files the system is made of is in the scripts here, and what programs find ready made is in `std`.
//! Distrusts: every program: what it can't prove, it checks when the program runs, or refuses. And what it kept from the last time, which `front` and `keep` look over.
//! And all that a browser sends to a server that it made: which function, with what, and from where. `js/server.js` and `js/cross.js`, or `std/serve.frde` in a program, look at that before it runs, and `serve.mjs` or whoever gives them its requests at the name that they were sent to.
// WHY: the tree of a program says all that was read, also what nobody asks for yet.
#![allow(dead_code, unused_assignments)]
mod ast;
mod build;
mod check;
mod contract;
mod globals;
mod defs;
mod ends;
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
mod macho;
mod marks;
mod mono;
mod own;
mod own_fns;
mod parse;
mod pieces;
mod run;
mod shared;
mod said;
mod tables;
mod style;
mod tag;
mod tree;
mod unused;
pub mod wasm;
mod whole;
use {frde_base as util, frde_code::{arm, asm, emit}, frde_fast as opt, frde_form::{mir, ty}, frde_ir as ir};
use std::{collections::VecDeque, path::PathBuf, time::Instant};
use noted::Whole;
use util::*;

#[global_allocator]
static HEAP: util::Bump = util::Bump;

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

fn check_all_that_has_to_be_right(clock: &mut Clock) {
    declarations(([0; 4], 0), (defs::early(), defs::early_impls()));
    clock.lap("declarations");
    let n = check_bodies_and_what_they_declare(&unused::has_to_be_right_even_if_nothing_uses_it);
    each(&(0..defs::funcs()).filter(|f| !defs::sig(*f).returned_impl_traits.is_empty()).collect::<Vec<_>>(), |f| fits::check_hidden(*f));
    stop_if_failed();
    clock.lap(&format!("check and build {n} functions"));
}
type FnsConstsTypesTraits = [u32; 4];
type HowManyThereWere = (FnsConstsTypesTraits, u32);
fn declarations(from: HowManyThereWere, to: HowManyThereWere) {
    let there_are_new_impls = to.1 > from.1;
    let outside_of_std: Vec<u32> = (0..to.1).filter(|i| !defs::is_in_std(defs::impl_(*i).module)).collect();
    // WHY: `./os check` looks at all that std declares, with `--all`. What it declares needs that some types have a trait, so only an impl that
    // takes one away can make it wrong. But any impl can make two others clash that it doesn't name: if a map is an `Iterator`, std has two
    // `IntoIterator` for it.
    let takes_away = there_are_new_impls && outside_of_std.iter().any(|i| defs::could_take_a_trait_away_from_std(*i));
    let from = if takes_away { ([0; 4], 0) } else { from };
    let std_too = takes_away || unused::ALSO_LOOK_AT_WHAT_NOTHING_USES.load(std::sync::atomic::Ordering::Relaxed);
    let could_clash = there_are_new_impls && (std_too || !outside_of_std.is_empty());
    let is_new = |module: u32| std_too || !defs::is_in_std(module);
    let all = |k: usize, module: fn(u32) -> u32| (from.0[k]..to.0[k]).filter(|n| is_new(module(*n))).collect::<Vec<_>>();
    let impls: Vec<u32> = (from.1..to.1).filter(|i| is_new(defs::impl_(*i).module)).collect();
    let (traits, impls_that_could_clash) = if could_clash { ((0..to.0[3]).collect(), (0..to.1).collect()) } else { (all(3, |t| defs::trait_(t).module), vec![]) };
    let adts = all(2, |a| defs::adt(a).module);
    each(&adts, |a| fits::check_adt(*a));
    each(&all(0, |f| defs::func(f).module), |f| fits::check_sig(*f));
    each(&impls, |i| fits::check_impl(*i));
    each(&traits, |t| fits::check_trait(*t));
    each(&defs::inherent_names_that_several_impls_have(&impls_that_could_clash), |(h, n)| fits::check_inherent(*h, *n));
    each(&all(1, |c| defs::konst(c).module), |c| fits::check_static(*c));
    if !failed() {
        each(&tables::declared(&adts, &impls), tables::check);
    }
}
fn check_bodies_and_what_they_declare(needs: &(dyn std::ops::Fn(Whole) -> bool + Sync)) -> usize {
    let nodes = util::Nodes::new();
    let check = |some: &[Whole]| some.iter().copied().zip(each(some, |w| globals::check(*w, &nodes).map(Box::new))).filter_map(|(w, c)| Some((w, c?))).collect::<Vec<_>>();
    let (mut f, mut k) = (0, 0);
    let mut turns = [const { VecDeque::new() }; unused::TURNS];
    let mut could_declare = vec![];
    let mut were_numbered_by_luck = false;
    let mut answers_changed_before = util::how_often_answers_changed();
    let (mut declaring, mut bodies) = (vec![], vec![]);
    // WHY: checking can declare more, in blocks that macros make, and an impl in there matters to others. So whatever could declare one is
    // checked one after another, and what that makes comes right after it. In more threads, it would be luck who finds an impl.
    loop {
        let all = (f..defs::funcs()).map(Whole::Fn).chain((k..defs::konsts()).map(Whole::ConstOrStatic)).filter(|w| needs(*w));
        let mut new = [const { vec![] }; unused::TURNS];
        all.for_each(|w| new[unused::in_which_turn_it_is_checked(w)].push(w));
        if std::mem::take(&mut were_numbered_by_luck) {
            new[unused::COULD_GO_ON_WITHOUT_AN_END].sort_by_cached_key(|w| noted::words(*w));
        }
        turns.iter_mut().zip(new).for_each(|(t, new)| new.into_iter().rev().for_each(|w| t.push_front(w)));
        (f, k) = (defs::funcs(), defs::konsts());
        let [declares @ .., only_look] = &mut turns;
        if let Some(one) = declares.iter_mut().find_map(|t| t.pop_front()) {
            declaring.extend(check(&[one]));
            could_declare.push(one);
            continue;
        }
        if util::how_often_answers_changed() > answers_changed_before && !could_declare.is_empty() && !util::failed() {
            // WHY: the first of them chose before the last one declared something that may fit better.
            util::answers_can_be_others_from_now_on();
            answers_changed_before = util::how_often_answers_changed();
            declaring = check(&could_declare);
        }
        if only_look.is_empty() {
            break;
        }
        let answers_changed = util::how_often_answers_changed();
        bodies.extend(check(&Vec::from(std::mem::take(only_look))));
        were_numbered_by_luck = true;
        assert!(util::how_often_answers_changed() == answers_changed, "an impl or a trait was declared after others had looked for one");
    }
    declarations((defs::early(), defs::early_impls()), (defs::counts(), defs::impls()));
    check_what_was_put_off();
    stop_if_failed();
    let is_known = |w: &Whole| if let Whole::Fn(f) = w { check::HIDDEN.get(f).is_some() || defs::sig(*f).returned_impl_traits.is_empty() } else { true };
    assert!(declaring.iter().chain(&bodies).all(|b| is_known(&b.0)), "the type behind an `impl Trait` was forgotten");
    let finished = each_given_away(declaring.into_iter().chain(bodies).collect(), |(w, c)| globals::finish(w, *c));
    stop_if_failed();
    finished.len()
}
fn is_anything_put_off() -> bool {
    !defs::WRITTEN_DYNS.lock().unwrap().is_empty() || !konst::read_but_not_checked().is_empty()
}
// WHY: each of these can put off more of both.
fn check_what_was_put_off() {
    while is_anything_put_off() {
        each(&konst::read_but_not_checked(), |c| globals::const_body(*c));
        check_written_dyns();
    }
    unused::refuse_numbers_that_could_declare_something();
}
fn check_written_dyns() {
    let dyns = std::mem::take(&mut *defs::WRITTEN_DYNS.lock().unwrap());
    each(&dyns.into_iter().flat_map(|(t, l)| l.into_iter().map(move |x| (t, x))).collect::<Vec<_>>(), |(t, (binds, at))| fits::check_dyn(*t, binds, *at));
}

fn run() {
    let mut all: Vec<String> = std::env::args().skip(1).collect();
    let word = all.first().filter(|w| ["build", "check", "run", "test"].contains(&w.as_str())).cloned();
    let mut args_of_the_program = vec![];
    if let Some(word) = &word {
        all.remove(0);
        if let (Some(at), "run" | "test") = (all.iter().position(|a| is_file(a)), word.as_str()) {
            args_of_the_program = all.split_off(at + 1);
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
    if all.iter().any(|a| a == "--serve") {
        return make_page_and_program(all);
    }
    let made = std::env::temp_dir().join(format!("frde-{}", std::process::id())).to_string_lossy().into_owned();
    let mut sources = vec![defs::Source { name: "std", root: std_root(), features: vec![], may_only_name: None }];
    let mut out = None;
    let mut with = vec![];
    let mut sure = false;
    let mut list_what_is_used = None;
    let mut proven = String::new();
    let (mut target, mut system) = if cfg!(target_os = "macos") { (link::Target::Mac, "macos") } else { (link::Target::Linux(0x400000), "linux") };
    let mut script = false;
    let (mut is_a_server, mut is_an_app) = (false, false);
    let mut files = wasm::Files::default();
    let mut rest = all.iter();
    while let Some(a) = rest.next() {
        if a == "-o" {
            out = rest.next().cloned();
        } else if a == "--with" {
            let Some(p) = rest.next() else { return wrong("--with needs a file") };
            match std::fs::read(p).ok().and_then(|b| link::MadeByOthers::read_elf_that_can_be_anywhere(&b)) {
                Some(p) => with.push(p),
                None => error(Span(0), format!("{p} isn't something that can be linked")),
            }
        } else if a == "--proven" {
            let Some(names) = rest.next().and_then(|p| std::fs::read_to_string(p).ok()) else { return wrong("--proven needs a file with names") };
            proven = names;
        } else if a == "--marks" {
            marks::ON.store(true, std::sync::atomic::Ordering::Relaxed);
        } else if a == "--all" {
            unused::ALSO_LOOK_AT_WHAT_NOTHING_USES.store(true, std::sync::atomic::Ordering::Relaxed);
        } else if a == "--used" {
            let Some(to) = rest.next() else { return wrong("--used needs a file") };
            list_what_is_used = Some(to.clone());
        } else if a == "--sure" {
            sure = true;
        } else if a == "--at" {
            let Some(at) = rest.next().and_then(|n| u64::from_str_radix(n.trim_start_matches("0x"), 16).ok()) else { return wrong("--at needs an address") };
            (target, system) = (link::Target::Linux(at), "linux");
        } else if a == "--efi" {
            (target, system) = (link::Target::Efi, "linux");
        } else if a == "--mac" || a == "--linux" {
            (target, system) = if a == "--mac" { (link::Target::Mac, "macos") } else { (link::Target::Linux(0x400000), "linux") };
        } else if a == "--mac-app" {
            (is_an_app, target, system) = (true, link::Target::Mac, "macos");
            sources.insert(1, defs::Source { name: "web", root: std_root().with_file_name("web.frde"), features: vec![], may_only_name: Some(vec![]) });
        } else if a == "--web" || a == "--node" {
            target = link::Target::Web(None);
            system = if a == "--web" { "unknown" } else { "node" };
        } else if a == "--js" || a == "--js=asks-a-program" || a == "--js=server" || a == "--js=from-a-server" {
            js::ITS_SERVER_IS_A_PROGRAM.store(a == "--js=asks-a-program", std::sync::atomic::Ordering::Relaxed);
            let _ = js::FOR.set(match a.as_str() { "--js" | "--js=asks-a-program" => js::For::Page, "--js=server" => js::For::Server, _ => js::For::PageFromAServer });
            (script, target, system) = (true, link::Target::Web(None), "unknown");
            sources.insert(1, defs::Source { name: "web", root: std_root().with_file_name("web.frde"), features: vec![], may_only_name: Some(vec![]) });
        } else if a == "--answers" {
            is_a_server = true;
            sources.insert(1, defs::Source { name: "web", root: std_root().with_file_name("serve.frde"), features: vec![], may_only_name: Some(vec![]) });
        } else if a == "--room" {
            let (Some(room), link::Target::Web(_)) = (rest.next().and_then(|n| n.parse().ok()), target) else { return wrong("--room comes after --web, and needs a number of MB") };
            target = link::Target::Web(Some(room));
        } else if a == "--tells" {
            files = wasm::Files::OneThatNotesWhichBlocksRan;
        } else if a == "--first" {
            let Some(names) = rest.next().and_then(|p| std::fs::read_to_string(p).ok()) else { return wrong("--first needs a file with what ran") };
            files = wasm::Files::SplitWithTheseBlocksFirst(names.lines().filter_map(|l| {
                let mut words = l.split(' ');
                Some((words.next()?.parse().ok()?, words.next()?.split(',').filter_map(|b| b.parse().ok()).collect()))
            }).collect());
        } else if let Some((name, path)) = a.split_once('=') {
            let (path, features) = path.split_once(':').unwrap_or((path, ""));
            let (features, uses) = features.split_once(':').map_or((features, None), |(f, u)| (f, Some(u.split(',').map(String::from).collect())));
            if features.split(',').any(|f| f == "test") {
                debug_asserts_and_tests_are_on(true);
            }
            sources.push(defs::Source { name: name.to_string().leak(), root: path.into(), features: features.split(',').map(String::from).collect(), may_only_name: uses });
        } else if is_file(a) {
            let name = std::path::Path::new(a).file_stem().unwrap().to_string_lossy().replace('-', "_");
            let test = word.as_deref() == Some("test");
            debug_asserts_and_tests_are_on(test);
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
    let mac = target == link::Target::Mac;
    let unix: &[&str] = if (system == "linux" || mac) && !web { if is_an_app { &["unix", "page"] } else if is_a_server { &["unix", "server"] } else { &["unix"] } } else if js::is_for(js::For::Server) { &["server"] } else { &[] };
    parse::configure(unix, &[("target_os", system), ("target_arch", if script { "js" } else if web { "wasm32" } else if mac { "aarch64" } else { "x86_64" }), ("target_pointer_width", "64"), ("target_endian", "little")]);
    let low = matches!(target, link::Target::Linux(at) if at < 1 << 30) && with.is_empty();
    frde_code::FOR_ARM.store(mac, std::sync::atomic::Ordering::Relaxed);
    frde_code::ADDRESSES_FIT_IN_31_BITS.store(low, std::sync::atomic::Ordering::Relaxed);
    // WHY: it says which program this is, wherever it's compiled.
    let what = format!("{system} {low} {} {:?}", target == link::Target::Efi, sources.iter().map(|s| (s.name, short(&s.root.to_string_lossy()).to_string(), &s.features, &s.may_only_name)).collect::<Vec<_>>());
    // WHY: in doubt, when someone wants to see how it goes or all of it, and with marks, which only the instructions have, nothing comes from before.
    let anew = is_an_app || cfg!(any(feature = "doubt", feature = "sound")) || ["FRDE_SHOW", "FRDE_STEPS"].iter().any(|n| std::env::var(n).is_ok()) || marks::ON.load(std::sync::atomic::Ordering::Relaxed) || list_what_is_used.is_some() || unused::ALSO_LOOK_AT_WHAT_NOTHING_USES.load(std::sync::atomic::Ordering::Relaxed);
    let folder = std::env::var("FRDE_KEEP").ok().filter(|f| !anew && !f.is_empty()).map(PathBuf::from);
    // WHY: there is time for it while the sources are read.
    let before = folder.map(|f| std::thread::spawn(move || keep::Files::read(f, &what)));
    defs::read_all(&sources);
    let mut before = before.and_then(|b| b.join().ok()?);
    clock.lap("read");
    let mut front = before.as_mut().map(front::Front::new);
    if front.as_ref().is_some_and(|f| f.nothing_outside_of_bodies_changed()) {
        clock.lap("what changed");
        let n = check_bodies_and_what_they_declare(&|w| front.as_ref().unwrap().needs(w));
        let there = front.as_mut().unwrap().load();
        clock.lap(&format!("check {n} functions"));
        if !there {
            check_all_that_has_to_be_right(&mut clock);
        }
    } else {
        check_all_that_has_to_be_right(&mut clock);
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
    check_what_was_put_off();
    stop_if_failed();
    let said = whole::known(&all);
    check_what_was_put_off();
    stop_if_failed();
    if clock.1 {
        clock.lap("said");
    }
    if let Some(f) = front {
        f.save(&all);
        clock.lap("keep the first half");
    }
    let used = list_what_is_used.map(|to| (to, unused::list(&unused::used(&all))));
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
    // WHY: what was shown is looked at again when in doubt, and that gets in the way of showing the rest.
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
    // WHY: what is wrong with the program is no reason to make all of it again.
    if failed() {
        kept.save();
    }
    stop_if_failed();
    let mut rest_of_it = None;
    let bytes = out.is_some().then(|| match target {
        link::Target::Web(room) => {
            let made = wasm::link(&roots, room, &files);
            rest_of_it = made.rest;
            made.first
        }
        _ => link::link(&roots, target, &with, &kept),
    });
    clock.lap(&format!("link {} kB", bytes.as_ref().map_or(0, |b| b.len()) / 1024));
    let told = if clock.1 { kept.how_many_kept_and_new() } else { String::new() };
    kept.save();
    clock.lap(&format!("keep: {told}"));
    stop_if_failed();
    if let Some((to, list)) = used {
        if let Err(e) = std::fs::write(&to, list) {
            return wrong(&format!("{to} can't be written: {e}"));
        }
    }
    let out = match out {
        Some(p) if is_an_app => match folder_of_an_app(&p, &sources) { Ok(p) => Some(p), Err(why) => return wrong(&why) },
        out => out,
    };
    if let (Some(p), Some(bytes)) = (out, bytes) {
        // WHY: a Mac remembers the signature of a file, and ends a program that was written over an older one.
        if mac && std::fs::metadata(&p).is_ok_and(|m| m.is_file()) {
            let _ = std::fs::remove_file(&p);
        }
        if let Err(e) = std::fs::write(&p, bytes) {
            return wrong(&format!("{p} can't be written: {e}"));
        }
        if let Some(bytes) = rest_of_it {
            let p = format!("{p}.rest");
            if let Err(e) = std::fs::write(&p, bytes) {
                return wrong(&format!("{p} can't be written: {e}"));
            }
        }
        #[cfg(unix)]
        std::fs::set_permissions(&p, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        clock.lap("write");
    }
    if go {
        let end = std::process::Command::new(&made).args(args_of_the_program).status();
        let _ = std::fs::remove_file(&made);
        // WHY: a program that was stopped has no number of its own.
        std::process::exit(end.map_or(1, |e| e.code().unwrap_or(101)));
    }
}

// WHY: an app is a folder there, with the program, how its page looks and what the system wants to know of it. It says where the program goes.
fn folder_of_an_app(to: &str, sources: &[defs::Source]) -> Result<String, String> {
    let to = to.trim_end_matches(".app");
    let name = to.rsplit('/').next().unwrap_or(to);
    let inside = format!("{to}.app/Contents");
    let id: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    let of_the_system = name.replace('&', "&amp;").replace('<', "&lt;");
    let about = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict>\n<key>CFBundleName</key><string>{of_the_system}</string>\n<key>CFBundleExecutable</key><string>{of_the_system}</string>\n<key>CFBundleIdentifier</key><string>app.frde.{id}</string>\n<key>CFBundlePackageType</key><string>APPL</string>\n<key>CFBundleShortVersionString</key><string>1.0</string>\n<key>CFBundleVersion</key><string>1</string>\n<key>LSMinimumSystemVersion</key><string>14.4</string>\n<key>NSHighResolutionCapable</key><true/>\n</dict></plist>\n");
    let css = style::of_all(sources)?;
    let write = || {
        for f in ["MacOS", "Resources"] { std::fs::create_dir_all(format!("{inside}/{f}"))?; }
        std::fs::write(format!("{inside}/Info.plist"), about)?;
        std::fs::write(format!("{inside}/Resources/page.css"), css)
    };
    write().map_err(|e| format!("{to}.app can't be written: {e}"))?;
    Ok(format!("{inside}/MacOS/{name}"))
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
        // WHY: whoever only looks whether the files are there would put one side of an older program next to the other.
        [format!("{stem}.server.js"), format!("{stem}.js")].iter().for_each(|f| drop(std::fs::remove_file(f)));
        std::process::exit(1);
    }
}
// WHY: the page is in the program, so it has to be there first.
fn make_page_and_program(mut all: Vec<String>) {
    all.retain(|a| a != "--serve");
    let out = match all.iter().position(|a| a == "-o") {
        Some(i) if i + 1 < all.len() => all.drain(i..i + 2).nth(1).unwrap(),
        _ => std::path::Path::new(all.last().unwrap()).file_stem().unwrap().to_string_lossy().into_owned(),
    };
    let folder = PathBuf::from(format!("{out}.page"));
    if let Err(e) = std::fs::create_dir_all(&folder) {
        return wrong(&format!("{} can't be made: {e}", folder.display()));
    }
    let name = std::path::Path::new(&out).file_name().unwrap().to_string_lossy().into_owned();
    let page = std::env::current_dir().unwrap().join(&folder).join(&name).to_string_lossy().into_owned();
    let me = std::env::args().next().unwrap();
    let make = |how: &str, out: &str| std::process::Command::new(&me).arg("build").arg(how).args(&all).arg("-o").arg(out).env("FRDE_PAGE", &page).env("FRDE_PAGE_NAME", &name).status().is_ok_and(|s| s.success());
    // WHY: one that still runs can't be written into, but it can keep the file while another one gets its name.
    let _ = std::fs::remove_file(&out);
    if !make("--js=asks-a-program", &format!("{page}.js")) || !make("--answers", &out) {
        let _ = std::fs::remove_file(&out);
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
    let css = match style::of_all(sources) { Ok(css) => css, Err(why) => return wrong(&why) };
    let mut all = vec![(format!("{stem}.js"), made.script.clone().into_bytes())];
    if js::is_for(js::For::PageFromAServer) {
        all.push((format!("{stem}.css"), css));
    } else if js::is_for(js::For::Page) && (js::ITS_SERVER_IS_A_PROGRAM.load(std::sync::atomic::Ordering::Relaxed) || !made.parts_of_the_page.is_empty()) {
        all.push((format!("{stem}.html"), js::page(name, &made).into_bytes()));
        all.push((format!("{stem}.css"), css));
    }
    for (p, bytes) in all {
        if let Err(e) = std::fs::write(&p, bytes) {
            return wrong(&format!("{p} can't be written: {e}"));
        }
    }
}

// WHY: `Cargo.toml` says it too, but isn't there when the compiler makes itself.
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
  --serve          make a page, and a program that serves it and does what it asks
  --tells          after --web: note in memory which parts of each function ran (see REFERENCE.md)
  --first <file>   after --web: only put what ran into the program, by lines with the number of a function
                   and those of its parts, and all else into another file next to it, which ends with .rest
  --node           make WebAssembly for node.mjs, which is next to the compiler's source
  --mac            make a program for a Mac with Apple's own processor, as it does on one unless it's told otherwise
  --linux          make a program for Linux on x86-64, as it does there
  --efi            make a program that starts without an operating system
    --at <address>   put a program for Linux there in memory
  --all            look for mistakes also in what nothing uses in the libraries, and in what std declares
  --used <file>    write there which functions are used
  --sure           list which functions can never fail
  --proven <file>  refuse the program unless the functions named in this file can never fail
  --with <file>    link a finished piece of machine code into it
  -h, --help       show this
  -V, --version    show the version

Libraries go in front, as name=path[:feature,feature[:library,library]]. The last part says which others it can name.";

fn debug_asserts_and_tests_are_on(on: bool) {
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
    let _ = frde_code::OUTER.set(frde_code::Outer { is_outside_of_the_program: foreign, tells_the_line_that_it_is_given_last: marks::tells_the_line_that_it_is_given_last, number_for_bytes_that_never_change: globals::data });
    let _ = ir::NAME_OF_GLOBAL.set(globals::name);
    let _ = ty::NAMES.set(defs::called);
    let _ = ty::ENDLESS.set(defs::endless);
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| {
        usual(i);
        if let Some(i) = lower::LOWERED_NOW.get() {
            eprintln!("in {}", mono::inst_name(i));
        }
    }));
    on_big_stack(run);
}
