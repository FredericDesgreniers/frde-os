//! What every layer uses: memory that is never freed, names as numbers, places in the source, errors, and threads.
//!
//! Owns: how memory is handed out, numbers for names, where those that the language itself uses have the same one each time, files and places in them, the list of mistakes, and how work is shared among threads.
//! Never: knows what a name, a place or a number means, or how a program is written.
//! Instead: that is in the layer that made it.
//! Distrusts: nothing. What is read from files is for `syntax` to look at.
//!
//! A compiler lives for a fraction of a second, so it takes memory in big pieces and gives nothing back.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::{Cell, RefCell},
    collections::HashMap,
    fmt,
    hash::{BuildHasherDefault, Hasher},
    sync::{
        atomic::{AtomicU32, AtomicUsize, Ordering::*},
        Mutex, RwLock,
    },
};

/// Memory for a program that ends soon: cut from large chunks, and what is given back is used again
/// for something as large, by the same thread or one that comes after it.
pub struct Bump;
const CHUNK: usize = 1 << 20;
const LARGE: usize = CHUNK / 4;
const SORTS: usize = 64 + 33;
struct Heap {
    at: Cell<usize>,
    end: Cell<usize>,
    /// Those that were given back, by size, each with the address of the next one in it.
    free: [Cell<usize>; SORTS],
}
thread_local! {
    static HEAP_: Heap = const { Heap::new() };
}
impl Heap {
    const fn new() -> Heap {
        Heap { at: Cell::new(0), end: Cell::new(0), free: [const { Cell::new(0) }; SORTS] }
    }
    fn swap(&self, o: &Heap) {
        let swap = |a: &Cell<usize>, b: &Cell<usize>| a.set(b.replace(a.get()));
        swap(&self.at, &o.at);
        swap(&self.end, &o.end);
        self.free.iter().zip(&o.free).for_each(|(a, b)| swap(a, b));
    }
}
/// What threads that ended had left. Each step of the compiler has new threads, and without this none
/// of them could use what those before gave back.
static LEFT: Mutex<Vec<Heap>> = Mutex::new(vec![]);
/// Whoever helps with some work has one of these meanwhile. It has to be the last thing there that goes.
struct Hand;
impl Hand {
    fn new() -> Hand {
        if let Some(h) = LEFT.lock().unwrap().pop() {
            HEAP_.with(|mine| mine.swap(&h));
        }
        Hand
    }
}
impl Drop for Hand {
    fn drop(&mut self) {
        let mut left = LEFT.lock().unwrap();
        // The list can need more memory itself, so there is a place in it first.
        left.push(Heap::new());
        HEAP_.with(|mine| mine.swap(left.last().unwrap()));
    }
}
/// Which sizes go together, and the largest of them.
#[inline]
fn sort(n: usize) -> (usize, usize) {
    if n <= 1024 {
        let k = n.div_ceil(16).max(1);
        return (k - 1, k * 16);
    }
    // Four steps between one power of two and the next.
    let top = (n - 1).ilog2() as usize;
    let step = 1 << (top - 2);
    let k = (n - 1 - (1 << top)) / step;
    (64 + (top - 10) * 4 + k, (1 << top) + (k + 1) * step)
}
// SAFETY: each thread cuts pieces from chunks of its own, and gives one out again only after it came back.
// A piece is always at least as large as the sort of what is in it.
unsafe impl GlobalAlloc for Bump {
    #[inline]
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if l.size() > LARGE {
            return System.alloc(l);
        }
        let (k, n) = sort(l.size());
        HEAP_.with(|h| {
            let old = h.free[k].get();
            if old != 0 && l.align() <= 16 {
                h.free[k].set(*(old as *const usize));
                return old as *mut u8;
            }
            let align = l.align().max(16);
            let p = (h.at.get() + align - 1) & !(align - 1);
            if p + n <= h.end.get() {
                h.at.set(p + n);
                return p as *mut u8;
            }
            let base = System.alloc(Layout::from_size_align_unchecked(CHUNK, 4096)) as usize;
            if base == 0 {
                return std::ptr::null_mut();
            }
            h.at.set(base + n);
            h.end.set(base + CHUNK);
            base as *mut u8
        })
    }
    #[inline]
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        if l.size() > LARGE {
            return System.dealloc(p, l);
        }
        let (k, _) = sort(l.size());
        // At the end of a thread there may be no list any more.
        let _ = HEAP_.try_with(|h| {
            *(p as *mut usize) = h.free[k].get();
            h.free[k].set(p as usize);
        });
    }
    #[inline]
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        if l.size() > LARGE && new > LARGE {
            return System.realloc(p, l, new);
        }
        if l.size() <= LARGE && new <= LARGE {
            let (n, m) = (sort(l.size()).1, sort(new).1);
            // The last piece can grow where it is.
            let grown = m <= n || HEAP_.with(|h| {
                let fits = p as usize + n == h.at.get() && p as usize + m <= h.end.get();
                if fits {
                    h.at.set(p as usize + m);
                }
                fits
            });
            if grown {
                return p;
            }
        }
        let q = self.alloc(Layout::from_size_align_unchecked(new, l.align()));
        if !q.is_null() {
            std::ptr::copy_nonoverlapping(p, q, l.size().min(new));
            self.dealloc(p, l);
        }
        q
    }
}

#[derive(Default, Clone, Copy)]
pub struct Fx(u64);
impl Hasher for Fx {
    #[inline]
    fn write(&mut self, b: &[u8]) {
        let mut c = b.chunks_exact(8);
        for w in &mut c {
            self.write_u64(u64::from_le_bytes(w.try_into().unwrap()));
        }
        let mut last = [0; 8];
        last[..c.remainder().len()].copy_from_slice(c.remainder());
        self.write_u64(u64::from_le_bytes(last) ^ (b.len() as u64) << 56);
    }
    #[inline]
    fn write_u8(&mut self, v: u8) {
        self.write_u64(v as u64)
    }
    #[inline]
    fn write_u32(&mut self, v: u32) {
        self.write_u64(v as u64)
    }
    #[inline]
    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517cc1b727220a95);
    }
    #[inline]
    fn write_usize(&mut self, v: usize) {
        self.write_u64(v as u64)
    }
    #[inline]
    fn finish(&self) -> u64 {
        self.0 ^ self.0 >> 29
    }
}
pub type Map<K, V> = HashMap<K, V, BuildHasherDefault<Fx>>;
pub type Set<K> = std::collections::HashSet<K, BuildHasherDefault<Fx>>;

pub fn hash_of<T: std::hash::Hash + ?Sized>(t: &T) -> u64 {
    let mut h = Fx::default();
    t.hash(&mut h);
    h.finish()
}

pub fn keep<T>(v: T) -> &'static T {
    Box::leak(Box::new(v))
}
pub fn keep_all<T>(v: Vec<T>) -> &'static [T] {
    if v.is_empty() { &[] } else { v.leak() }
}

// ---- Names ----

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Sym(pub u32);

const SHARDS: usize = 64;
struct Names {
    shards: [RwLock<Map<&'static str, Sym>>; SHARDS],
    next: AtomicU32,
}
static NAMES: Names = Names { shards: [const { RwLock::new(HashMap::with_hasher(BuildHasherDefault::new())) }; SHARDS], next: AtomicU32::new(0) };
const MOST_NAMES: usize = 1 << 21;
static mut TEXTS: [Option<&str>; MOST_NAMES] = [None; MOST_NAMES];

thread_local! {
    static NEAR: RefCell<Map<&'static str, Sym>> = RefCell::default();
}

pub fn sym(s: &str) -> Sym {
    NEAR.with(|near| {
        if let Some(&s) = near.borrow().get(s) {
            return s;
        }
        let shard = &NAMES.shards[(hash_of(s) >> 20) as usize % SHARDS];
        let found = shard.read().unwrap().get_key_value(s).map(|(k, v)| (*k, *v));
        let (text, id) = found.unwrap_or_else(|| {
            let mut w = shard.write().unwrap();
            if let Some((k, v)) = w.get_key_value(s) {
                return (*k, *v);
            }
            let text: &'static str = String::from(s).leak();
            let id = NAMES.next.fetch_add(1, Relaxed);
            assert!((id as usize) < MOST_NAMES, "too many names");
            // SAFETY: this place is only written here, before anyone else knows its number.
            unsafe { TEXTS[id as usize] = Some(text) };
            w.insert(text, Sym(id));
            (text, Sym(id))
        });
        near.borrow_mut().insert(text, id);
        id
    })
}
impl Sym {
    #[inline]
    pub fn str(self) -> &'static str {
        // SAFETY: a `Sym` only exists once its text is written.
        unsafe { TEXTS[self.0 as usize] }.unwrap()
    }
}
impl fmt::Display for Sym {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.str())
    }
}
impl fmt::Debug for Sym {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.str())
    }
}

macro_rules! known {
    ($($name:ident = $text:literal,)*) => {
        #[allow(non_upper_case_globals, dead_code, non_camel_case_types)]
        pub mod kw {
            use super::Sym;
            #[repr(u32)]
            enum Order { $($name),* }
            $(pub const $name: Sym = Sym(Order::$name as u32);)*
            pub const ALL: &[&str] = &[$($text),*];
        }
    };
}
known! {
    Empty = "", as_ = "as", break_ = "break", const_ = "const", continue_ = "continue", crate_ = "crate", else_ = "else", enum_ = "enum",
    extern_ = "extern", false_ = "false", fn_ = "fn", for_ = "for", if_ = "if", impl_ = "impl", in_ = "in", let_ = "let", loop_ = "loop",
    match_ = "match", mod_ = "mod", move_ = "move", mut_ = "mut", pub_ = "pub", ref_ = "ref", return_ = "return", self_ = "self",
    Self_ = "Self", static_ = "static", struct_ = "struct", super_ = "super", trait_ = "trait", true_ = "true", type_ = "type",
    unsafe_ = "unsafe", use_ = "use", where_ = "where", while_ = "while", dyn_ = "dyn", Under = "_",
    LastKeyword = "'last",
    union_ = "union", macro_rules = "macro_rules", raw = "raw", safe = "safe", Dollar = "$crate",
    u8_ = "u8", u16_ = "u16", u32_ = "u32", u64_ = "u64", u128_ = "u128", usize_ = "usize", i8_ = "i8", i16_ = "i16", i32_ = "i32", i64_ = "i64",
    i128_ = "i128", isize_ = "isize", f32_ = "f32", f64_ = "f64", bool_ = "bool", char_ = "char", str_ = "str",
    core = "core", alloc = "alloc", std = "std",
    Sized = "Sized", Copy = "Copy", Clone = "Clone", Drop = "Drop", Fn = "Fn", FnMut = "FnMut", FnOnce = "FnOnce", Output = "Output",
    Iterator = "Iterator", IntoIterator = "IntoIterator", Item = "Item", IntoIter = "IntoIter", Deref = "Deref", DerefMut = "DerefMut", Target = "Target",
    Index = "Index", IndexMut = "IndexMut", Try = "Try", Box_ = "Box", Range = "Range", clone = "clone", drop = "drop",
    derive = "derive", cfg = "cfg", repr = "repr", inline = "inline", test = "test", path = "path", lang = "lang", no_mangle = "no_mangle",
    macro_export = "macro_export", cfg_attr = "cfg_attr", cold = "cold", default = "default", export = "export", link_name = "link_name",
    static_life = "'static", json = "json",
    N0 = "0", N1 = "1", N2 = "2", N3 = "3", N4 = "4", N5 = "5", N6 = "6", N7 = "7",
    start = "start", end = "end", Some_ = "Some", None_ = "None", Ok_ = "Ok", Err_ = "Err", C = "C", efiapi = "efiapi", interrupt = "interrupt",
    main = "main", Default = "Default", next = "next", into_iter = "into_iter", len = "len",
    prove = "prove", requires = "requires", ensures = "ensures", invariant = "invariant", old = "old", assume = "assume",
}
pub fn start_names() {
    for (i, s) in kw::ALL.iter().enumerate() {
        assert_eq!(sym(s).0, i as u32, "{s} is there twice");
    }
}

/// The name of a field without one.
pub fn number(i: usize) -> Sym {
    if i < 8 { Sym(kw::N0.0 + i as u32) } else { sym(&i.to_string()) }
}

// ---- Places in the source ----

/// A place in all of the source. Every file has its own range.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, PartialOrd, Ord)]
pub struct Span(pub u32);

pub struct File {
    pub path: String,
    pub text: &'static str,
    pub start: u32,
    lines: std::sync::OnceLock<Vec<u32>>,
}
static FILES: RwLock<Vec<&'static File>> = RwLock::new(Vec::new());
static NEXT_START: AtomicU32 = AtomicU32::new(1);

pub fn add_file(path: &str, text: String) -> &'static File {
    let start = NEXT_START.fetch_add(text.len() as u32 + 2, Relaxed);
    let f = keep(File { path: path.into(), text: text.leak(), start, lines: Default::default() });
    FILES.write().unwrap().push(f);
    f
}
/// All of them, by where they start.
pub fn files() -> Vec<&'static File> {
    let mut l = FILES.read().unwrap().clone();
    l.sort_by_key(|f| f.start);
    l
}
pub fn file_of(s: Span) -> Option<&'static File> {
    let files = FILES.read().unwrap();
    files.iter().find(|f| f.start <= s.0 && s.0 <= f.start + f.text.len() as u32 + 1).copied()
}
impl Span {
    /// File, line and column, from 1.
    pub fn place(self) -> (&'static str, u32, u32) {
        let Some(f) = file_of(self) else { return ("?", 0, 0) };
        let at = self.0 - f.start;
        let lines = f.lines.get_or_init(|| std::iter::once(0).chain(f.text.bytes().enumerate().filter(|(_, b)| *b == b'\n').map(|(i, _)| i as u32 + 1)).collect());
        let l = lines.partition_point(|s| *s <= at) - 1;
        (&f.path, l as u32 + 1, at - lines[l] + 1)
    }
}
/// Where the standard library is.
pub static LIBRARY: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
/// Whether this is written in the standard library.
pub fn in_library(at: Span) -> bool {
    let all = LIBRARY.get().and_then(|l| l.parent());
    file_of(at).is_some_and(|f| all.is_some_and(|l| std::path::Path::new(&f.path).starts_with(l)))
}
/// What a program says about where it's from: without the folders of this computer, which are nobody's business,
/// and would make the same program another one in another folder.
pub fn short(path: &str) -> &str {
    if let Some((_, rest)) = path.split_once("/registry/src/") {
        return rest.split_once('/').map_or(rest, |r| r.1);
    }
    if let Some(rest) = LIBRARY.get().and_then(|l| l.parent()).and_then(|p| path.strip_prefix(p.parent()?.to_str()?)) {
        return rest.trim_start_matches('/');
    }
    let own = path.trim_start_matches("../");
    if own.starts_with('/') { own.rsplit('/').next().unwrap_or(own) } else { own }
}
impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let (file, line, column) = self.place();
        write!(f, "{file}:{line}:{column}")
    }
}
impl fmt::Debug for Span {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{self}")
    }
}

// ---- Errors ----

static ERRORS: Mutex<Vec<(Span, String)>> = Mutex::new(Vec::new());
pub static ERROR_COUNT: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static QUIET: Cell<bool> = const { Cell::new(false) };
}
/// Try something that may be wrong, without saying so.
pub fn quietly<R>(f: impl FnOnce() -> R) -> R {
    let was = QUIET.replace(true);
    let r = f();
    QUIET.set(was);
    r
}
pub fn error(at: Span, what: impl Into<String>) {
    if QUIET.get() {
        return;
    }
    ERROR_COUNT.fetch_add(1, Relaxed);
    ERRORS.lock().unwrap().push((at, what.into()));
}
/// Say what is wrong and stop at once, because going on would have no end.
pub fn give_up(at: Span, what: String) -> ! {
    QUIET.set(false);
    error(at, what);
    stop_if_failed();
    unreachable!()
}
pub fn failed() -> bool {
    ERROR_COUNT.load(Relaxed) > 0
}
/// Print what is wrong, and stop if anything is.
pub fn stop_if_failed() {
    if !failed() {
        return;
    }
    // Kept locked until the end, so that no other thread says the same again.
    let mut all = ERRORS.lock().unwrap();
    all.sort();
    all.dedup();
    let most = std::env::var("FRDE_ERRORS").ok().and_then(|n| n.parse().ok()).unwrap_or(40);
    for (at, what) in all.iter().take(most) {
        eprintln!("error: {what}\n  --> {at}");
        if let Some(f) = file_of(*at) {
            let (_, line, column) = at.place();
            let text = f.text.lines().nth(line as usize - 1).unwrap_or("");
            eprintln!("  | {text}\n  | {}^", " ".repeat(text[..(column as usize - 1).min(text.len())].chars().count()));
        }
    }
    eprintln!("{} errors", all.len());
    std::process::exit(1);
}

// ---- Threads ----

pub fn threads() -> usize {
    static N: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *N.get_or_init(|| {
        let own = std::env::var("FRDE_THREADS").ok().and_then(|n| n.parse().ok());
        own.unwrap_or_else(|| std::thread::available_parallelism().map_or(4, |n| n.get()).min(16))
    })
}
const STACK: usize = 256 << 20;

pub fn on_big_stack<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> R {
    std::thread::Builder::new().stack_size(STACK).spawn(f).unwrap().join().unwrap_or_else(|_| std::process::exit(101))
}

/// Do something with all of these, on all cores. The results are in order.
pub fn each<T: Sync, R: Send>(all: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let n = threads().min(all.len());
    if n <= 1 {
        return all.iter().map(f).collect();
    }
    let next = AtomicUsize::new(0);
    let step = (all.len() / (n * 16)).max(1);
    let mut parts: Vec<(usize, Vec<R>)> = std::thread::scope(|s| {
        let work = || {
            let _hand = Hand::new();
            let mut out = vec![];
            loop {
                let from = next.fetch_add(step, Relaxed);
                if from >= all.len() {
                    return out;
                }
                out.push((from, all[from..(from + step).min(all.len())].iter().map(&f).collect::<Vec<R>>()));
            }
        };
        let hands: Vec<_> = (0..n).map(|_| std::thread::Builder::new().stack_size(STACK).spawn_scoped(s, work).unwrap()).collect();
        hands.into_iter().flat_map(|h| h.join().unwrap_or_else(|_| std::process::exit(101))).collect()
    });
    parts.sort_by_key(|p| p.0);
    parts.into_iter().flat_map(|p| p.1).collect()
}

/// What was worked out before, for all threads.
pub struct Memo<K: 'static, V: 'static>([RwLock<Map<K, V>>; SHARDS]);
impl<K: std::hash::Hash + Eq, V: Copy> Memo<K, V> {
    pub const fn new() -> Memo<K, V> {
        Memo([const { RwLock::new(HashMap::with_hasher(BuildHasherDefault::new())) }; SHARDS])
    }
    pub fn get(&self, k: &K) -> Option<V> {
        self.0[(hash_of(k) >> 17) as usize % SHARDS].read().unwrap().get(k).copied()
    }
    /// The first one that is put there stays.
    pub fn put(&self, k: K, v: V) -> V {
        *self.0[(hash_of(&k) >> 17) as usize % SHARDS].write().unwrap().entry(k).or_insert(v)
    }
    /// Makes it only if it isn't there, while others that want it wait.
    pub fn or(&self, k: K, f: impl FnOnce() -> V) -> V {
        if let Some(v) = self.get(&k) {
            return v;
        }
        *self.0[(hash_of(&k) >> 17) as usize % SHARDS].write().unwrap().entry(k).or_insert_with(f)
    }
}

/// Do something with each of these, which can lead to more to do, on all cores.
pub fn spread<T: Send>(start: Vec<T>, f: impl Fn(T, &mut Vec<T>) + Sync) {
    struct Work<T> {
        all: Vec<T>,
        busy: usize,
    }
    let work = Mutex::new(Work { all: start, busy: 0 });
    let wake = std::sync::Condvar::new();
    let hand = || {
        let mut mine: Vec<T> = vec![];
        let mut more = vec![];
        let mut busy = false;
        loop {
            if mine.is_empty() {
                let mut w = work.lock().unwrap();
                if busy {
                    w.busy -= 1;
                    busy = false;
                }
                while w.all.is_empty() {
                    if w.busy == 0 {
                        wake.notify_all();
                        return;
                    }
                    w = wake.wait(w).unwrap();
                }
                // Some of it, so that others have something too.
                let n = (w.all.len() / (threads() * 2)).clamp(1, 64);
                let from = w.all.len() - n;
                mine.extend(w.all.drain(from..));
                w.busy += 1;
                busy = true;
            }
            let t = mine.pop().unwrap();
            f(t, &mut more);
            if !more.is_empty() {
                let mut w = work.lock().unwrap();
                w.all.append(&mut more);
                drop(w);
                wake.notify_all();
            }
        }
    };
    if threads() <= 1 {
        return hand();
    }
    std::thread::scope(|s| {
        for _ in 0..threads() {
            let work = || {
                let _hand = Hand::new();
                hand()
            };
            std::thread::Builder::new().stack_size(STACK).spawn_scoped(s, work).unwrap();
        }
    });
}
