use crate::{Map, Number, Value};
use alloc::{
    borrow::{Cow, ToOwned},
    boxed::Box,
    collections::{BTreeMap, BTreeSet, VecDeque},
    rc::Rc,
    string::String,
    vec::Vec,
};
use core::fmt;

/// Something that can be written as JSON, which never fails.
pub trait ToJson {
    fn write<S: Sink>(&self, to: S) -> S::Done;
}

/// Something that is an object, so that its fields can also be among others.
pub trait ToFields {
    fn fields<O: ObjectOut>(&self, to: &mut O);
}

/// A place for one value: in a text, or as a [`Value`].
pub trait Sink: Sized {
    type Done;
    type List: ListOut<Done = Self::Done>;
    type Object: ObjectOut<Done = Self::Done>;
    fn null(self) -> Self::Done;
    fn bool(self, b: bool) -> Self::Done;
    fn number(self, n: Number) -> Self::Done;
    fn text(self, s: &str) -> Self::Done;
    fn list(self, len: usize) -> Self::List;
    fn object(self) -> Self::Object;
    fn value(self, v: &Value) -> Self::Done;
}
pub trait ListOut {
    type Done;
    fn add(&mut self, v: &(impl ToJson + ?Sized));
    fn end(self) -> Self::Done;
}
pub trait ObjectOut {
    type Done;
    fn add(&mut self, key: &str, v: &(impl ToJson + ?Sized));
    /// The same for a key that is known when this is built, together with how it's written.
    fn add_known(&mut self, key: &str, written: &str, v: &(impl ToJson + ?Sized)) {
        let _ = written;
        self.add(key, v);
    }
    fn end(self) -> Self::Done;
}

// Text.

impl<'a> Sink for &'a mut String {
    type Done = ();
    type List = Between<'a>;
    type Object = Between<'a>;
    fn null(self) {
        self.push_str("null");
    }
    fn bool(self, b: bool) {
        self.push_str(if b { "true" } else { "false" });
    }
    fn number(self, n: Number) {
        n.write(self);
    }
    fn text(self, s: &str) {
        quote(s, self);
    }
    fn list(self, _: usize) -> Between<'a> {
        self.push('[');
        Between { out: self, first: true, end: ']' }
    }
    fn object(self) -> Between<'a> {
        self.push('{');
        Between { out: self, first: true, end: '}' }
    }
    fn value(self, v: &Value) {
        match v {
            Value::Null => self.null(),
            Value::Bool(b) => self.bool(*b),
            Value::Number(n) => n.write(self),
            Value::String(s) => quote(s, self),
            Value::Array(a) => a.write(self),
            Value::Object(o) => o.write(self),
        }
    }
}

/// Between the brackets of a list or an object.
pub struct Between<'a> {
    out: &'a mut String,
    first: bool,
    end: char,
}
impl Between<'_> {
    fn next(&mut self) {
        if !core::mem::replace(&mut self.first, false) {
            self.out.push(',');
        }
    }
}
impl ListOut for Between<'_> {
    type Done = ();
    fn add(&mut self, v: &(impl ToJson + ?Sized)) {
        self.next();
        v.write(&mut *self.out);
    }
    fn end(self) {
        self.out.push(self.end);
    }
}
impl ObjectOut for Between<'_> {
    type Done = ();
    fn add(&mut self, key: &str, v: &(impl ToJson + ?Sized)) {
        self.next();
        quote(key, self.out);
        self.out.push(':');
        v.write(&mut *self.out);
    }
    fn add_known(&mut self, _: &str, written: &str, v: &(impl ToJson + ?Sized)) {
        self.next();
        self.out.push_str(written);
        v.write(&mut *self.out);
    }
    fn end(self) {
        self.out.push(self.end);
    }
}

/// Which of eight bytes can't be in a JSON string as they are: the highest bit of each.
fn specials(eight: [u8; 8]) -> u64 {
    const fn each(b: u8) -> u64 {
        u64::from_ne_bytes([b; 8])
    }
    let n = u64::from_le_bytes(eight);
    // Adding never goes into the next byte without the highest bits, so each is told apart.
    let low = |n: u64| n & each(0x7f);
    let small = low(n) + each(0x80 - 0x20);
    let quote = low(n ^ each(b'"')) + each(0x7f);
    let slash = low(n ^ each(b'\\')) + each(0x7f);
    !(small & quote & slash | n) & each(0x80)
}
fn is_special(b: u8) -> bool {
    b < 0x20 || b == b'"' || b == b'\\'
}

/// The first byte from `at` that can't be in a JSON string as it is.
pub(crate) fn special(b: &[u8], mut at: usize) -> usize {
    // Most texts are short, but the long ones are most of the work. So look at 8
    // bytes, then at 32 at a time while there is nothing, and then at 8 again.
    let found = |at: usize| b.get(at..).and_then(|b| b.first_chunk()).map(|eight| specials(*eight));
    let first = |found: u64| found.trailing_zeros() as usize / 8;
    match found(at) {
        Some(0) => at += 8,
        Some(some) => return at + first(some),
        None => {}
    }
    while let Some(part) = b.get(at..).and_then(|b| b.first_chunk::<32>()) {
        if part.as_chunks().0.iter().fold(0, |found, eight| found | specials(*eight)) != 0 {
            break;
        }
        at += 32;
    }
    while let Some(some) = found(at) {
        if some != 0 {
            return at + first(some);
        }
        at += 8;
    }
    b[at..].iter().position(|b| is_special(*b)).map_or(b.len(), |n| at + n)
}

/// The last eight bytes as one number. If there are fewer, some are there twice.
pub(crate) fn last_eight(b: &[u8]) -> u64 {
    if let Some(eight) = b.last_chunk() {
        return u64::from_le_bytes(*eight);
    }
    if let (Some(first), Some(last)) = (b.first_chunk(), b.last_chunk()) {
        return u64::from(u32::from_le_bytes(*first)) << 32 | u64::from(u32::from_le_bytes(*last));
    }
    let [first, .., last] = b else { return u64::from(*b.first().unwrap_or(&b' ')) * (u64::MAX / 255) };
    let (first, mid, last) = (*first, b[b.len() / 2], *last);
    u64::from_le_bytes([first, mid, last, first, mid, last, first, first])
}

/// What goes after the `\` for a byte that has a short form, and 0 for the others.
static ESCAPES: [u8; 128] = {
    let mut all = [0; 128];
    let short = *b"\"\"\\\\\nn\rr\tt\x08b\x0cf";
    let mut n = 0;
    while n < short.len() {
        all[short[n] as usize] = short[n + 1];
        n += 2;
    }
    all
};

fn quote(s: &str, out: &mut String) {
    let (eights, rest) = s.as_bytes().as_chunks::<8>();
    out.push('"');
    if eights.iter().all(|eight| specials(*eight) == 0) && specials(last_eight(s.as_bytes()).to_le_bytes()) == 0 {
        out.push_str(s);
        return out.push('"');
    }
    // What is left, and where that starts.
    let (mut left, mut done) = (s, 0);
    let mut escape = |at: usize| {
        let (before, after) = left.split_at(at - done);
        out.push_str(before);
        out.push('\\');
        let c = after.as_bytes()[0];
        match ESCAPES[usize::from(c & 127)] {
            0 => {
                out.push_str(if c < 16 { "u000" } else { "u001" });
                out.push(b"0123456789abcdef"[usize::from(c & 15)] as char);
            }
            short => out.push(short as char),
        }
        (left, done) = (&after[1..], at + 1);
    };
    for (n, eight) in eights.iter().enumerate() {
        let mut found = specials(*eight);
        while found != 0 {
            escape(8 * n + found.trailing_zeros() as usize / 8);
            found &= found - 1;
        }
    }
    for (n, b) in rest.iter().enumerate() {
        if is_special(*b) {
            escape(8 * eights.len() + n);
        }
    }
    out.push_str(left);
    out.push('"');
}

/// The same text as `to_string`, but never much of it at once, so that whoever only counts
/// it or wants its start needs no room for the rest. The last piece is left in `out`.
pub(crate) fn in_pieces(v: &Value, out: &mut String, to: &mut impl fmt::Write) -> fmt::Result {
    const PIECE: usize = 4096;
    let key = |k: &str, out: &mut String, to: &mut dyn fmt::Write| {
        out.push('"');
        let mut left = k;
        while !left.is_empty() {
            let (piece, rest) = left.split_at(left.floor_char_boundary(PIECE));
            let start = out.len();
            quote(piece, out);
            // Without the quotes around this piece.
            out.pop();
            out.remove(start);
            left = rest;
            if out.len() >= PIECE {
                to.write_str(out)?;
                out.clear();
            }
        }
        out.push('"');
        Ok(())
    };
    match v {
        Value::String(s) => return key(s, out, to),
        Value::Array(all) => {
            out.push('[');
            for (n, v) in all.iter().enumerate() {
                if n > 0 {
                    out.push(',');
                }
                in_pieces(v, out, to)?;
            }
            out.push(']');
        }
        Value::Object(all) => {
            out.push('{');
            for (n, (k, v)) in all.iter().enumerate() {
                if n > 0 {
                    out.push(',');
                }
                key(k, out, to)?;
                out.push(':');
                in_pieces(v, out, to)?;
            }
            out.push('}');
        }
        small => small.write(&mut *out),
    }
    if out.len() >= PIECE {
        to.write_str(out)?;
        out.clear();
    }
    Ok(())
}

/// JSON without spaces, with line breaks and two spaces for each level.
pub(crate) fn spread(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    let (mut deep, mut quoted, mut escaped, mut last) = (0, false, false, ' ');
    let line = |out: &mut String, deep| {
        out.push('\n');
        out.extend(core::iter::repeat_n("  ", deep));
    };
    for c in text.chars() {
        if quoted {
            quoted = escaped || c != '"';
            escaped = c == '\\' && !escaped;
        } else {
            if matches!(c, '}' | ']') {
                deep -= 1;
            }
            // An empty list or object stays together.
            let empty = matches!((last, c), ('{', '}') | ('[', ']'));
            if !empty && (matches!(last, '{' | '[' | ',') || matches!(c, '}' | ']')) {
                line(&mut out, deep);
            }
            match c {
                '{' | '[' => deep += 1,
                '"' => quoted = true,
                _ => {}
            }
        }
        out.push(c);
        if c == ':' && !quoted {
            out.push(' ');
        }
        // What is in a text says nothing.
        last = if quoted { '"' } else { c };
    }
    out
}

// Values.

pub(crate) struct Tree;
impl Sink for Tree {
    type Done = Value;
    type List = Vec<Value>;
    type Object = Map;
    fn null(self) -> Value {
        Value::Null
    }
    fn bool(self, b: bool) -> Value {
        Value::Bool(b)
    }
    fn number(self, n: Number) -> Value {
        Value::Number(n)
    }
    fn text(self, s: &str) -> Value {
        Value::String(s.into())
    }
    fn list(self, len: usize) -> Vec<Value> {
        Vec::with_capacity(len)
    }
    fn object(self) -> Map {
        Map::new()
    }
    fn value(self, v: &Value) -> Value {
        v.clone()
    }
}
impl ListOut for Vec<Value> {
    type Done = Value;
    fn add(&mut self, v: &(impl ToJson + ?Sized)) {
        self.push(v.write(Tree));
    }
    fn end(self) -> Value {
        Value::Array(self)
    }
}
impl ObjectOut for Map {
    type Done = Value;
    fn add(&mut self, key: &str, v: &(impl ToJson + ?Sized)) {
        self.insert(key.into(), v.write(Tree));
    }
    fn end(self) -> Value {
        Value::Object(self)
    }
}

// What can be written.

impl ToJson for Value {
    fn write<S: Sink>(&self, to: S) -> S::Done {
        to.value(self)
    }
}
impl ToJson for str {
    fn write<S: Sink>(&self, to: S) -> S::Done {
        to.text(self)
    }
}
impl ToJson for String {
    fn write<S: Sink>(&self, to: S) -> S::Done {
        to.text(self)
    }
}
impl ToJson for char {
    fn write<S: Sink>(&self, to: S) -> S::Done {
        to.text(self.encode_utf8(&mut [0; 4]))
    }
}
impl ToJson for () {
    fn write<S: Sink>(&self, to: S) -> S::Done {
        to.null()
    }
}
impl ToJson for bool {
    fn write<S: Sink>(&self, to: S) -> S::Done {
        to.bool(*self)
    }
}
impl ToJson for Number {
    fn write<S: Sink>(&self, to: S) -> S::Done {
        to.number(*self)
    }
}
/// Null, if JSON has no such number.
impl ToJson for f64 {
    fn write<S: Sink>(&self, to: S) -> S::Done {
        match Number::from_f64(*self) {
            Some(n) => to.number(n),
            None => to.null(),
        }
    }
}
macro_rules! whole {
    ($($t:ty)*) => {$(
        impl ToJson for $t {
            fn write<S: Sink>(&self, to: S) -> S::Done {
                to.number((*self).into())
            }
        }
        impl Key for $t {
            fn with<R>(&self, f: impl FnOnce(&str) -> R) -> R {
                f(&crate::to_string(self))
            }
        }
    )*};
}
whole!(u8 u16 u32 u64 usize i8 i16 i32 i64 isize);

impl<T: ToJson> ToJson for Option<T> {
    fn write<S: Sink>(&self, to: S) -> S::Done {
        match self {
            Some(v) => v.write(to),
            None => to.null(),
        }
    }
}

macro_rules! through {
    ($(($($p:tt)*) $t:ty,)*) => {$(
        impl<$($p)*> ToJson for $t {
            fn write<S: Sink>(&self, to: S) -> S::Done {
                (**self).write(to)
            }
        }
    )*};
}
through! {
    (T: ToJson + ?Sized) &T,
    (T: ToJson + ?Sized) Box<T>,
    (T: ToJson + ?Sized) Rc<T>,
    (T: ToJson + ToOwned + ?Sized) Cow<'_, T>,
}

macro_rules! list {
    ($(($($p:tt)*) $t:ty,)*) => {$(
        impl<$($p)*> ToJson for $t {
            fn write<S: Sink>(&self, to: S) -> S::Done {
                let mut l = to.list(self.len());
                for v in self {
                    l.add(v);
                }
                l.end()
            }
        }
    )*};
}
list! {
    (T: ToJson) [T],
    (T: ToJson) Vec<T>,
    (T: ToJson) VecDeque<T>,
    (T: ToJson) BTreeSet<T>,
    (T: ToJson, const N: usize) [T; N],
}

macro_rules! tuple {
    ($n:literal $($t:ident $i:tt)*) => {
        impl<$($t: ToJson),*> ToJson for ($($t,)*) {
            fn write<S: Sink>(&self, to: S) -> S::Done {
                let mut l = to.list($n);
                $(l.add(&self.$i);)*
                l.end()
            }
        }
    };
}
tuple!(1 A 0);
tuple!(2 A 0 B 1);
tuple!(3 A 0 B 1 C 2);
tuple!(4 A 0 B 1 C 2 D 3);
tuple!(5 A 0 B 1 C 2 D 3 E 4);
tuple!(6 A 0 B 1 C 2 D 3 E 4 F 5);
tuple!(7 A 0 B 1 C 2 D 3 E 4 F 5 G 6);
tuple!(8 A 0 B 1 C 2 D 3 E 4 F 5 G 6 H 7);

/// Something that can be the key of an object, which is always text.
pub trait Key {
    fn with<R>(&self, f: impl FnOnce(&str) -> R) -> R;
}
impl Key for String {
    fn with<R>(&self, f: impl FnOnce(&str) -> R) -> R {
        f(self)
    }
}
impl Key for &str {
    fn with<R>(&self, f: impl FnOnce(&str) -> R) -> R {
        f(self)
    }
}

macro_rules! object {
    ($(($($p:tt)*) $t:ty,)*) => {$(
        impl<$($p)*> ToJson for $t {
            fn write<S: Sink>(&self, to: S) -> S::Done {
                let mut o = to.object();
                self.fields(&mut o);
                o.end()
            }
        }
    )*};
}
object! {
    () Map,
    (K: Key, V: ToJson) BTreeMap<K, V>,
}
impl ToFields for Map {
    fn fields<O: ObjectOut>(&self, to: &mut O) {
        for (k, v) in self {
            to.add(k, v);
        }
    }
}
impl<K: Key, V: ToJson> ToFields for BTreeMap<K, V> {
    fn fields<O: ObjectOut>(&self, to: &mut O) {
        for (k, v) in self {
            k.with(|k| to.add(k, v));
        }
    }
}
impl<T: ToFields + ?Sized> ToFields for Box<T> {
    fn fields<O: ObjectOut>(&self, to: &mut O) {
        (**self).fields(to);
    }
}
impl<T: ToFields + ?Sized> ToFields for &T {
    fn fields<O: ObjectOut>(&self, to: &mut O) {
        (**self).fields(to);
    }
}
