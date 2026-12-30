use super::{hash_of, Map};
use std::{
    cell::RefCell,
    collections::HashMap,
    fmt,
    hash::BuildHasherDefault,
    sync::{
        atomic::{AtomicU32, Ordering::*},
        RwLock,
    },
};

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Sym(pub u32);

pub(crate) const SHARDS: usize = 64;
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

pub fn unnamed_field(i: usize) -> Sym {
    if i < 8 { Sym(kw::N0.0 + i as u32) } else { sym(&i.to_string()) }
}
