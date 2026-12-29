//! Fir: a language in the family of Rust that is quick to compile, checks who owns what, and
//! proves what it can instead of checking it while the program runs.
mod asm;
mod ast;
mod borrow;
mod build;
mod check;
mod contract;
mod flow;
mod globals;
mod defs;
mod emit;
mod fits;
mod infer;
mod ir;
mod json_derive;
mod konst;
mod layout;
mod lex;
mod link;
mod lives;
mod loops;
mod lower;
mod mac;
mod mir;
mod mono;
mod opt;
mod own;
mod own_fns;
mod parse;
#[cfg(feature = "sound")]
mod placed;
mod promote;
mod prove;
mod regs;
mod run;
mod simple;
mod tree;
mod ty;
mod util;
mod whole;
use std::{path::PathBuf, time::Instant};
use util::*;

#[global_allocator]
static HEAP: util::Bump = util::Bump;

/// Where the standard library is: next to the compiler's sources, or where FIR_STD says.
fn std_root() -> PathBuf {
    std::env::var("FIR_STD").map_or(concat!(env!("CARGO_MANIFEST_DIR"), "/std/lib.fir").into(), PathBuf::from)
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

fn run() {
    let all: Vec<String> = std::env::args().skip(1).collect();
    let mut sources = vec![defs::Source { name: "std", root: std_root(), features: vec![] }];
    let mut out = None;
    let mut with = vec![];
    let mut target = link::Target::Linux;
    let mut rest = all.iter();
    while let Some(a) = rest.next() {
        if a == "-o" {
            out = rest.next();
        } else if a == "--with" {
            let p = rest.next().unwrap();
            match std::fs::read(p).ok().and_then(|b| link::Piece::read(&b)) {
                Some(p) => with.push(p),
                None => error(Span(0), format!("{p} isn't something that can be linked")),
            }
        } else if a == "--efi" {
            target = link::Target::Efi;
        } else if let Some((name, path)) = a.split_once('=') {
            // name=path, or name=path:feature,feature
            let (path, features) = path.split_once(':').unwrap_or((path, ""));
            if features.split(',').any(|f| f == "test") {
                whole::TESTING.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            sources.push(defs::Source { name: name.to_string().leak(), root: path.into(), features: features.split(',').map(String::from).collect() });
        }
    }
    let mut clock = Clock(Instant::now(), std::env::var("FIR_TIMES").is_ok());
    parse::configure(&[], &[("target_os", "linux"), ("target_arch", "x86_64"), ("target_pointer_width", "64"), ("target_endian", "little")]);
    defs::read_all(&sources);
    clock.lap("read");
    // Checking can declare more, in blocks that macros make.
    let bodies = std::sync::Mutex::new(vec![]);
    each(&(0..defs::adts()).collect::<Vec<_>>(), |a| fits::check_adt(*a));
    each(&(0..defs::funcs()).collect::<Vec<_>>(), |f| fits::check_sig(*f));
    each(&(0..defs::impls()).collect::<Vec<_>>(), |i| fits::check_impl(*i));
    each(&(0..defs::traits()).collect::<Vec<_>>(), |t| fits::check_trait(*t));
    each(&defs::all_inherent(), |(h, n)| fits::check_inherent(*h, *n));
    each(&(0..defs::konsts()).collect::<Vec<_>>(), |c| fits::check_static(*c));
    each(&(0..defs::impls()).collect::<Vec<_>>(), |i| if !util::failed() { borrow::check_impl(*i) });
    clock.lap("declarations");
    let (mut f, mut k, mut n) = (0, 0, 0);
    while f < defs::funcs() || k < defs::konsts() {
        let fns: Vec<u32> = (f..defs::funcs()).collect();
        let consts: Vec<u32> = (k..defs::konsts()).collect();
        (f, k) = (defs::funcs(), defs::konsts());
        n += each(&fns, |f| check::check_fn(*f).map(|c| bodies.lock().unwrap().push((Ok(*f), c))).is_some()).into_iter().filter(|b| *b).count();
        each(&consts, |k| check::check_const(*k).map(|c| bodies.lock().unwrap().push((Err(*k), c))).is_some());
    }
    let dyns = std::mem::take(&mut *defs::DYNS.lock().unwrap());
    each(&dyns.into_iter().flat_map(|(t, l)| l.into_iter().map(move |x| (t, x))).collect::<Vec<_>>(), |(t, (binds, at))| fits::check_dyn(*t, binds, *at));
    clock.lap(&format!("check {n} functions"));
    stop_if_failed();
    let all: Vec<_> = std::mem::take(&mut *bodies.lock().unwrap()).into_iter().map(|(f, c)| (f, std::sync::Mutex::new(Some(c)))).collect();
    let show = std::env::var("FIR_SHOW").unwrap_or_default();
    each(&all, |(f, c)| {
        let c = c.lock().unwrap().take().unwrap();
        match *f {
            Ok(f) => {
                globals::put_fn(f, c);
                if !show.is_empty() && defs::fn_name(f) == show {
                    eprintln!("{}\n{}", defs::fn_name(f), globals::fn_body(f).unwrap());
                }
            }
            Err(k) => globals::put_const(k, c),
        }
    });
    each(&(0..defs::funcs()).filter(|f| !defs::sig(*f).opaque.is_empty()).collect::<Vec<_>>(), |f| fits::check_hidden(*f));
    clock.lap("build");
    stop_if_failed();
    let roots = whole::roots();
    let mut all = roots.clone();
    all.extend(whole::to_prove());
    let all = whole::needed(&all);
    if clock.1 {
        clock.lap(&format!("lower {}", whole::sorts(&all)));
    }
    stop_if_failed();
    let left = whole::optimise(&all, &roots);
    whole::check_proofs(&all);
    let all = left;
    if clock.1 {
        clock.lap(&format!("optimise {}", whole::sorts(&all)));
    }
    if !show.is_empty() {
        for g in &all {
            if let globals::Global::Code(i) = globals::get(*g) {
                if mono::inst_name(i).starts_with(&show) {
                    eprintln!("{}\n{}", mono::inst_name(i), whole::optimised(*g).unwrap());
                }
            }
        }
    }
    stop_if_failed();
    if let Some(p) = out {
        let bytes = link::link(&roots, target, &with);
        stop_if_failed();
        clock.lap(&format!("link {} kB", bytes.len() / 1024));
        std::fs::write(p, bytes).unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(p, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        clock.lap("write");
    }
}

fn main() {
    util::start_names();
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| {
        usual(i);
        if let Some(i) = lower::NOW.get() {
            eprintln!("in {}", mono::inst_name(i));
        }
    }));
    on_big_stack(run);
}
