use crate::{number::N, write::special, Error, Map, Number, Result, Value};
use alloc::{
    borrow::{Cow, ToOwned},
    boxed::Box,
    collections::{BTreeMap, BTreeSet, VecDeque},
    format,
    rc::Rc,
    string::String,
    vec::{self, Vec},
};

/// How deep a text may be nested. More could use up the stack.
const MAX_DEPTH: u32 = 127;

/// The powers of ten that an `f64` has exactly, as far as they are needed.
const TENS: [f64; 16] = [1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15];

/// Something that can be read from JSON.
pub trait FromJson: Sized {
    fn read<S: Source>(from: S) -> Result<Self>;
    /// What it is when nothing was given.
    fn missing(name: &str) -> Result<Self> {
        Err(Error::new(format!("missing field `{name}`")))
    }
}

/// Something that is an object, and takes its fields one at a time. So those can
/// be among the fields of something else, without keeping any of them aside.
pub trait FromFields: Sized {
    /// The fields that were there so far.
    type Partial;
    /// Nothing so far, but which kind it is, if there are several.
    fn start<S: Source>(from: &S) -> Result<Self::Partial>;
    /// Read the value of this key, unless it isn't one of the fields.
    fn take<O: Object>(p: &mut Self::Partial, key: &str, from: &mut O) -> Result<bool>;
    fn done(p: Self::Partial) -> Result<Self>;
}

/// One value that is still to be read: from a text, or a [`Value`].
pub trait Source: Sized {
    type Text: AsRef<str> + Into<String>;
    type List: List;
    type Object: Object;
    fn value(self) -> Result<Value>;
    /// `None` if it was null.
    fn or_null(self) -> Result<Option<Self>>;
    fn bool(self) -> Result<bool>;
    /// `wanted` is for the error, as in all of these.
    fn number(self, wanted: &str) -> Result<Number>;
    fn text(self, wanted: &str) -> Result<Self::Text>;
    fn list(self, wanted: &str) -> Result<Self::List>;
    fn object(self, wanted: &str) -> Result<Self::Object>;
    fn is_text(&self) -> bool;
    /// Go past it.
    fn skip(self) -> Result<()>;
    /// The text at this key, without reading anything yet.
    fn tag(&self, key: &str) -> Result<Option<String>>;
}
pub trait List {
    type Item<'x>: Source
    where
        Self: 'x;
    fn next(&mut self) -> Result<Option<Self::Item<'_>>>;
    /// How many are left, if that is known.
    fn left(&self) -> usize;
}
pub trait Object {
    type Key: AsRef<str> + Into<String>;
    type Item<'x>: Source
    where
        Self: 'x;
    fn key(&mut self) -> Result<Option<Self::Key>>;
    /// Has to be read after each key.
    fn value(&mut self) -> Self::Item<'_>;
}

pub fn read_fields<T: FromFields, S: Source>(from: S, wanted: &str) -> Result<T> {
    let mut p = T::start(&from)?;
    let mut o = from.object(wanted)?;
    while let Some(key) = o.key()? {
        if !T::take(&mut p, key.as_ref(), &mut o)? {
            o.value().skip()?;
        }
    }
    T::done(p)
}

/// An error if this isn't the first time that a field is there.
pub fn once(first: bool, name: &str) -> Result<()> {
    if first { Ok(()) } else { Err(Error::new(format!("duplicate field `{name}`"))) }
}

/// Read a field that can only be there once.
pub fn set<T: FromJson, S: Source>(field: &mut Option<T>, name: &str, from: S) -> Result<bool> {
    once(field.is_none(), name)?;
    *field = Some(T::read(from)?);
    Ok(true)
}

/// `{"name": content}` of an enum that has those two next to each other, and maybe
/// nothing else.
pub fn beside(from: impl Source, tag: &str, content: &str, strict: bool) -> Result<Value> {
    let mut all = from.object("a map")?;
    let (mut name, mut inside) = (None, None);
    while let Some(key) = all.key()? {
        match key.as_ref() {
            key if key == tag => set(&mut name, tag, all.value())?,
            key if key == content => set(&mut inside, content, all.value())?,
            key if strict => return Err(unknown_field(key, &[tag, content])),
            _ => all.value().skip().map(|()| true)?,
        };
    }
    match (name.ok_or_else(|| Error::new(format!("missing field `{tag}`")))?, inside) {
        (Value::String(name), Some(v)) => Ok(Value::Object(Map::from_pairs([(name, v)].into()))),
        (Value::String(name), None) => Ok(Value::String(name)),
        (other, _) => wrong(&other, "a string"),
    }
}

/// Names for an error.
fn names(all: &[&str]) -> String {
    match all {
        [] => "there are none".into(),
        [one] => format!("expected `{one}`"),
        [a, b] => format!("expected `{a}` or `{b}`"),
        all => format!("expected one of `{}`", all.join("`, `")),
    }
}
pub fn unknown_field(name: &str, all: &[&str]) -> Error {
    Error::new(format!("unknown field `{name}`, {}", names(all)))
}
pub fn unknown_variant(name: &str, all: &[&str]) -> Error {
    Error::new(format!("unknown variant `{name}`, {}", names(all)))
}

/// `v` is of another kind than what was wanted.
fn wrong<T>(v: &Value, wanted: &str) -> Result<T> {
    let found = match v {
        Value::Null => "null".into(),
        Value::Bool(b) => format!("boolean `{b}`"),
        Value::Number(n) if matches!(n.0, N::Float(_)) => format!("floating point `{n}`"),
        Value::Number(n) => format!("integer `{n}`"),
        Value::String(s) => format!("string {s:?}"),
        Value::Array(_) => "sequence".into(),
        Value::Object(_) => "map".into(),
    };
    Err(Error::new(format!("invalid type: {found}, expected {wanted}")))
}

// Text.

/// A text, and how much of it was read.
#[derive(Clone)]
pub struct Text<'a> {
    all: &'a str,
    at: usize,
    deep: u32,
}

/// What a value in a text is: something with more in it, or all of it.
pub enum Opened<'s, 'a> {
    List(Inside<'s, 'a>),
    Object(Inside<'s, 'a>),
    /// Neither of those.
    Other(Value),
}

/// Read all of a text with `read`, for who has to count what there is before the
/// rest is read. Few bytes can take many times as many as a [`Value`].
pub fn read_str<T>(all: &str, read: impl FnOnce(&mut Text) -> Result<T>) -> Result<T> {
    let mut text = Text { all, at: 0, deep: 0 };
    let out = read(&mut text).and_then(|v| match text.peek() {
        None => Ok(v),
        Some(_) => Err(Error::new("trailing characters")),
    });
    out.map_err(|mut e| {
        let before = &all.as_bytes()[..text.at.min(all.len())];
        let line = before.iter().rposition(|b| *b == b'\n').map_or(0, |n| n + 1);
        e.0.place = Some((1 + before.iter().filter(|b| **b == b'\n').count(), before.len() - line));
        e
    })
}

fn fail<T>(what: &str) -> Result<T> {
    Err(Error::new(what))
}

impl<'a> Text<'a> {
    fn byte(&self) -> Option<u8> {
        self.all.as_bytes().get(self.at).copied()
    }

    /// The next byte that isn't a space.
    fn peek(&mut self) -> Option<u8> {
        loop {
            match self.byte() {
                Some(b' ' | b'\n' | b'\r' | b'\t') => self.at += 1,
                b => return b,
            }
        }
    }

    fn word<T>(&mut self, word: &str, v: T) -> Result<T> {
        if self.all.as_bytes()[self.at..].starts_with(word.as_bytes()) {
            self.at += word.len();
            Ok(v)
        } else {
            fail("expected ident")
        }
    }

    /// Any value but a list or an object.
    #[inline]
    fn simple(&mut self) -> Result<Value> {
        Ok(match self.peek() {
            Some(b'"') => Value::String(self.quoted()?.into()),
            Some(b'-' | b'0'..=b'9') => Value::Number(self.digits()?),
            Some(b't') => self.word("true", Value::Bool(true))?,
            Some(b'f') => self.word("false", Value::Bool(false))?,
            Some(b'n') => self.word("null", Value::Null)?,
            Some(_) => return fail("expected value"),
            None => return fail("EOF while parsing a value"),
        })
    }

    /// Go into the value that is next.
    pub fn open(&mut self) -> Result<Opened<'_, 'a>> {
        let list = match self.peek() {
            Some(b'[') => true,
            Some(b'{') => false,
            _ => return self.simple().map(Opened::Other),
        };
        self.deeper()?;
        let inside = Inside { text: self, first: true };
        Ok(if list { Opened::List(inside) } else { Opened::Object(inside) })
    }

    /// It isn't what was wanted. Say what it is.
    fn wrong<T>(&mut self, wanted: &str) -> Result<T> {
        let v = match self.peek() {
            Some(b'[') => Value::Array(Vec::new()),
            Some(b'{') => Value::Object(Map::new()),
            _ => self.simple()?,
        };
        wrong(&v, wanted)
    }

    /// The number that starts here.
    fn digits(&mut self) -> Result<Number> {
        let start = self.at;
        let minus = self.byte() == Some(b'-');
        self.at += usize::from(minus);
        let first = self.at;
        // Up to 19 digits always fit.
        let mut n = 0u64;
        while let Some(b @ b'0'..=b'9') = self.byte() {
            n = n.wrapping_mul(10).wrapping_add(u64::from(b - b'0'));
            self.at += 1;
        }
        let count = self.at - first;
        if count == 0 || count > 1 && self.all.as_bytes()[first] == b'0' {
            return fail("invalid number");
        }
        let mut float = false;
        if self.byte() == Some(b'.') {
            float = true;
            self.at += 1;
            let start = self.at;
            while let Some(b @ b'0'..=b'9') = self.byte() {
                n = n.wrapping_mul(10).wrapping_add(u64::from(b - b'0'));
                self.at += 1;
            }
            let after = self.at - start;
            if after == 0 {
                return fail("invalid number");
            }
            // Both of these are exact, so what they make is as close as it can be.
            if count + after <= 15 && !matches!(self.byte(), Some(b'e' | b'E')) {
                let n = n as f64 / TENS[after];
                return Ok(Number(N::Float(if minus { -n } else { n })));
            }
        }
        if let Some(b'e' | b'E') = self.byte() {
            float = true;
            self.at += 1;
            self.at += usize::from(matches!(self.byte(), Some(b'+' | b'-')));
            self.some_digits()?;
        }
        let all = &self.all[start..self.at];
        if !float {
            if count > 19 {
                float = match all.parse() {
                    Ok(big) => {
                        n = big;
                        false
                    }
                    Err(_) => true,
                };
            }
            // There is no whole number -0, and none that doesn't fit.
            match (minus, float) {
                (false, false) => return Ok(Number(N::Whole(n))),
                (true, false) if n > 0 && n <= 1 << 63 => return Ok(Number(N::Minus((n as i64).wrapping_neg()))),
                _ => {}
            }
        }
        all.parse().ok().and_then(Number::from_f64).ok_or_else(|| Error::new("number out of range"))
    }

    fn some_digits(&mut self) -> Result<()> {
        let start = self.at;
        while let Some(b'0'..=b'9') = self.byte() {
            self.at += 1;
        }
        if self.at == start { fail("invalid number") } else { Ok(()) }
    }

    /// The text whose first quote is here.
    fn quoted(&mut self) -> Result<Cow<'a, str>> {
        self.at += 1;
        let start = self.at;
        self.at = special(self.all.as_bytes(), start);
        if self.byte() == Some(b'"') {
            self.at += 1;
            return Ok(Cow::Borrowed(&self.all[start..self.at - 1]));
        }
        let mut out = Vec::with_capacity(2 * (self.at - start) + 16);
        out.extend_from_slice(&self.all.as_bytes()[start..self.at]);
        loop {
            match self.byte() {
                Some(b'"') => {
                    self.at += 1;
                    let text = String::from_utf8(out).map_err(|_| Error::new("invalid unicode code point"))?;
                    return Ok(Cow::Owned(text));
                }
                Some(b'\\') => {
                    self.at += 1;
                    self.escaped(&mut out)?;
                }
                Some(_) => return fail("control character (\\u0000-\\u001F) found while parsing a string"),
                None => return fail("EOF while parsing a string"),
            }
            let start = self.at;
            self.at = special(self.all.as_bytes(), start);
            out.extend_from_slice(&self.all.as_bytes()[start..self.at]);
        }
    }

    /// What is after a `\`.
    fn escaped(&mut self, out: &mut Vec<u8>) -> Result<()> {
        let Some(c) = self.byte() else { return fail("EOF while parsing a string") };
        self.at += 1;
        out.push(match c {
            b'"' | b'\\' | b'/' => c,
            b'n' => b'\n',
            b't' => b'\t',
            b'r' => b'\r',
            b'b' => 8,
            b'f' => 12,
            b'u' => {
                let mut n = self.hex()?;
                if (0xd800..0xdc00).contains(&n) {
                    // Half a character. The other half has to follow.
                    if !self.all.as_bytes()[self.at..].starts_with(b"\\u") {
                        return fail("unexpected end of hex escape");
                    }
                    self.at += 2;
                    let low = self.hex()?;
                    if !(0xdc00..0xe000).contains(&low) {
                        return fail("lone leading surrogate in hex escape");
                    }
                    n = 0x10000 + ((n - 0xd800) << 10) + (low - 0xdc00);
                }
                let c = char::from_u32(n).ok_or_else(|| Error::new("lone leading surrogate in hex escape"))?;
                out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                return Ok(());
            }
            _ => return fail("invalid escape"),
        });
        Ok(())
    }
    fn hex(&mut self) -> Result<u32> {
        let mut n = 0;
        for _ in 0..4 {
            let Some(b) = self.byte() else { return fail("EOF while parsing a string") };
            n = n * 16 + (b as char).to_digit(16).ok_or_else(|| Error::new("invalid escape"))?;
            self.at += 1;
        }
        Ok(n)
    }

    /// Go past the quote, bracket or comma that is here, and one deeper.
    fn deeper(&mut self) -> Result<()> {
        self.at += 1;
        self.deep += 1;
        if self.deep > MAX_DEPTH { fail("recursion limit exceeded") } else { Ok(()) }
    }

    /// Whether there is one more in the list or object that ends with `end`.
    fn more(&mut self, first: bool, end: u8) -> Result<bool> {
        match self.peek() {
            Some(b) if b == end => {
                self.at += 1;
                self.deep -= 1;
                Ok(false)
            }
            Some(b',') if !first => {
                self.at += 1;
                if self.peek() == Some(end) { fail("trailing comma") } else { Ok(true) }
            }
            Some(_) if first => Ok(true),
            Some(_) if end == b']' => fail("expected `,` or `]`"),
            Some(_) => fail("expected `,` or `}`"),
            None if end == b']' => fail("EOF while parsing a list"),
            None => fail("EOF while parsing an object"),
        }
    }

    fn more_keys(&mut self, first: bool) -> Result<Option<Cow<'a, str>>> {
        if !self.more(first, b'}')? {
            return Ok(None);
        }
        if self.peek() != Some(b'"') {
            return fail("key must be a string");
        }
        let key = self.quoted()?;
        if self.peek() != Some(b':') {
            return fail("expected `:`");
        }
        self.at += 1;
        Ok(Some(key))
    }

    fn any(&mut self) -> Result<Value> {
        match self.peek() {
            Some(b'[') => {
                self.deeper()?;
                let mut all = Vec::new();
                while self.more(all.is_empty(), b']')? {
                    all.push(self.any()?);
                }
                Ok(Value::Array(all))
            }
            Some(b'{') => {
                self.deeper()?;
                let mut all = Vec::new();
                while let Some(key) = self.more_keys(all.is_empty())? {
                    all.push((key.into(), self.any()?));
                }
                Ok(Value::Object(Map::from_pairs(all)))
            }
            _ => self.simple(),
        }
    }

    fn pass(&mut self) -> Result<()> {
        match self.peek() {
            Some(b'[') => {
                self.deeper()?;
                let mut first = true;
                while self.more(first, b']')? {
                    first = false;
                    self.pass()?;
                }
                Ok(())
            }
            Some(b'{') => {
                self.deeper()?;
                let mut first = true;
                while self.more_keys(first)?.is_some() {
                    first = false;
                    self.pass()?;
                }
                Ok(())
            }
            Some(b'"') => self.quoted().map(drop),
            _ => self.simple().map(drop),
        }
    }
}

/// The inside of a list or an object in a text.
pub struct Inside<'s, 'a> {
    text: &'s mut Text<'a>,
    first: bool,
}

impl<'s, 'a> Source for &'s mut Text<'a> {
    type Text = Cow<'a, str>;
    type List = Inside<'s, 'a>;
    type Object = Inside<'s, 'a>;
    fn value(self) -> Result<Value> {
        self.any()
    }
    fn or_null(self) -> Result<Option<Self>> {
        if self.peek() == Some(b'n') {
            return self.word("null", None);
        }
        Ok(Some(self))
    }
    fn bool(self) -> Result<bool> {
        match self.peek() {
            Some(b't') => self.word("true", true),
            Some(b'f') => self.word("false", false),
            _ => self.wrong("a boolean"),
        }
    }
    fn number(self, wanted: &str) -> Result<Number> {
        match self.peek() {
            Some(b'-' | b'0'..=b'9') => self.digits(),
            _ => self.wrong(wanted),
        }
    }
    fn text(self, wanted: &str) -> Result<Cow<'a, str>> {
        if self.peek() == Some(b'"') { self.quoted() } else { self.wrong(wanted) }
    }
    fn list(self, wanted: &str) -> Result<Inside<'s, 'a>> {
        if self.peek() != Some(b'[') {
            return self.wrong(wanted);
        }
        self.deeper()?;
        Ok(Inside { text: self, first: true })
    }
    fn object(self, wanted: &str) -> Result<Inside<'s, 'a>> {
        if self.peek() != Some(b'{') {
            return self.wrong(wanted);
        }
        self.deeper()?;
        Ok(Inside { text: self, first: true })
    }
    fn is_text(&self) -> bool {
        (**self).clone().peek() == Some(b'"')
    }
    fn skip(self) -> Result<()> {
        self.pass()
    }
    /// Only what comes before it has to be gone past, and it's mostly the first.
    fn tag(&self, key: &str) -> Result<Option<String>> {
        let mut ahead = (**self).clone();
        let mut o = (&mut ahead).object("a map")?;
        while let Some(k) = o.key()? {
            if k == key {
                return o.value().text("a string").map(|t| Some(t.into()));
            }
            o.value().skip()?;
        }
        Ok(None)
    }
}
impl<'a> List for Inside<'_, 'a> {
    type Item<'x>
        = &'x mut Text<'a>
    where
        Self: 'x;
    fn next(&mut self) -> Result<Option<&mut Text<'a>>> {
        let more = self.text.more(self.first, b']')?;
        self.first = false;
        Ok(more.then_some(&mut *self.text))
    }
    fn left(&self) -> usize {
        0
    }
}
impl<'a> Object for Inside<'_, 'a> {
    type Key = Cow<'a, str>;
    type Item<'x>
        = &'x mut Text<'a>
    where
        Self: 'x;
    fn key(&mut self) -> Result<Option<Cow<'a, str>>> {
        let first = core::mem::replace(&mut self.first, false);
        self.text.more_keys(first)
    }
    fn value(&mut self) -> &mut Text<'a> {
        self.text
    }
}

// Values.

/// The rest of an object, and the value that belongs to the last key.
pub struct Pairs(vec::IntoIter<(String, Value)>, Value);

impl Source for Value {
    type Text = String;
    type List = vec::IntoIter<Value>;
    type Object = Pairs;
    fn value(self) -> Result<Value> {
        Ok(self)
    }
    fn or_null(self) -> Result<Option<Self>> {
        Ok((!self.is_null()).then_some(self))
    }
    fn bool(self) -> Result<bool> {
        if let Value::Bool(b) = self { Ok(b) } else { wrong(&self, "a boolean") }
    }
    fn number(self, wanted: &str) -> Result<Number> {
        if let Value::Number(n) = self { Ok(n) } else { wrong(&self, wanted) }
    }
    fn text(self, wanted: &str) -> Result<String> {
        if let Value::String(s) = self { Ok(s) } else { wrong(&self, wanted) }
    }
    fn list(self, wanted: &str) -> Result<Self::List> {
        if let Value::Array(a) = self { Ok(a.into_iter()) } else { wrong(&self, wanted) }
    }
    fn object(self, wanted: &str) -> Result<Pairs> {
        if let Value::Object(o) = self { Ok(Pairs(o.into_iter(), Value::Null)) } else { wrong(&self, wanted) }
    }
    fn is_text(&self) -> bool {
        self.is_string()
    }
    fn skip(self) -> Result<()> {
        Ok(())
    }
    fn tag(&self, key: &str) -> Result<Option<String>> {
        if !self.is_object() {
            return wrong(self, "a map");
        }
        match self.get(key) {
            Some(Value::String(s)) => Ok(Some(s.clone())),
            Some(v) => wrong(v, "a string"),
            None => Ok(None),
        }
    }
}
impl List for vec::IntoIter<Value> {
    type Item<'x> = Value;
    fn next(&mut self) -> Result<Option<Value>> {
        Ok(Iterator::next(self))
    }
    fn left(&self) -> usize {
        self.len()
    }
}
impl Object for Pairs {
    type Key = String;
    type Item<'x> = Value;
    fn key(&mut self) -> Result<Option<String>> {
        Ok(self.0.next().map(|(k, v)| {
            self.1 = v;
            k
        }))
    }
    fn value(&mut self) -> Value {
        self.1.take()
    }
}

// What can be read.

impl FromJson for Value {
    fn read<S: Source>(from: S) -> Result<Value> {
        from.value()
    }
}
impl FromJson for bool {
    fn read<S: Source>(from: S) -> Result<bool> {
        from.bool()
    }
}
impl FromJson for f64 {
    fn read<S: Source>(from: S) -> Result<f64> {
        from.number("f64").map(|n| n.as_f64().unwrap_or(0.0))
    }
}
impl FromJson for Number {
    fn read<S: Source>(from: S) -> Result<Number> {
        from.number("a number")
    }
}
impl FromJson for String {
    fn read<S: Source>(from: S) -> Result<String> {
        from.text("a string").map(Into::into)
    }
}
impl FromJson for Rc<str> {
    fn read<S: Source>(from: S) -> Result<Rc<str>> {
        from.text("a string").map(|s| s.as_ref().into())
    }
}
macro_rules! whole {
    ($($t:ident)*) => {$(
        impl FromJson for $t {
            fn read<S: Source>(from: S) -> Result<$t> {
                from.number(stringify!($t))?.fit(stringify!($t))
            }
        }
        impl FromKey for $t {
            fn from_key(key: String) -> Result<$t> {
                let n = key.parse().ok().filter(|_| !key.starts_with('+'));
                n.ok_or_else(|| Error::new(format!("invalid type: string {key:?}, expected {}", stringify!($t))))
            }
        }
    )*};
}
whole!(u8 u16 u32 u64 usize i8 i16 i32 i64 isize);

impl<T: FromJson> FromJson for Option<T> {
    fn read<S: Source>(from: S) -> Result<Option<T>> {
        from.or_null()?.map(T::read).transpose()
    }
    fn missing(_: &str) -> Result<Option<T>> {
        Ok(None)
    }
}
impl<T: FromJson> FromJson for Box<T> {
    fn read<S: Source>(from: S) -> Result<Box<T>> {
        T::read(from).map(Box::new)
    }
}
impl<T: FromJson> FromJson for Rc<T> {
    fn read<S: Source>(from: S) -> Result<Rc<T>> {
        T::read(from).map(Rc::new)
    }
}
impl<T: FromJson> FromJson for Vec<T> {
    fn read<S: Source>(from: S) -> Result<Vec<T>> {
        let mut l = from.list("a sequence")?;
        let mut all = Vec::with_capacity(l.left());
        while let Some(v) = l.next()? {
            all.push(T::read(v)?);
        }
        Ok(all)
    }
}
impl<T: FromJson> FromJson for VecDeque<T> {
    fn read<S: Source>(from: S) -> Result<VecDeque<T>> {
        Vec::read(from).map(Into::into)
    }
}
impl<T: FromJson + Ord> FromJson for BTreeSet<T> {
    fn read<S: Source>(from: S) -> Result<BTreeSet<T>> {
        Vec::read(from).map(|all| all.into_iter().collect())
    }
}

/// The next one of a list that has `n`.
fn one<T: FromJson, L: List>(l: &mut L, i: usize, n: usize) -> Result<T> {
    match l.next()? {
        Some(v) => T::read(v),
        None => Err(Error::new(format!("invalid length {i}, expected {n}"))),
    }
}
fn end<L: List>(l: &mut L, n: usize) -> Result<()> {
    if l.next()?.is_some() { Err(Error::new(format!("invalid length, expected {n}"))) } else { Ok(()) }
}
impl<T: FromJson, const N: usize> FromJson for [T; N] {
    fn read<S: Source>(from: S) -> Result<[T; N]> {
        let mut l = from.list("an array")?;
        let mut all = Vec::with_capacity(N);
        while all.len() < N {
            all.push(one(&mut l, all.len(), N)?);
        }
        end(&mut l, N)?;
        all.try_into().map_err(|_| Error::new("not an array"))
    }
}
impl FromJson for () {
    fn read<S: Source>(from: S) -> Result<()> {
        from.or_null()?.map_or(Ok(()), |v| wrong(&v.value()?, "unit"))
    }
}
impl FromJson for char {
    fn read<S: Source>(from: S) -> Result<char> {
        let text = from.text("a character")?;
        let mut all = text.as_ref().chars();
        match (all.next(), all.next()) {
            (Some(c), None) => Ok(c),
            _ => Err(Error::new(format!("invalid value: string {:?}, expected a character", text.as_ref()))),
        }
    }
}
impl<T: ToOwned<Owned: FromJson> + ?Sized> FromJson for Cow<'_, T> {
    fn read<S: Source>(from: S) -> Result<Self> {
        T::Owned::read(from).map(Cow::Owned)
    }
}
macro_rules! tuple {
    ($n:literal $($t:ident $i:tt)*) => {
        impl<$($t: FromJson),*> FromJson for ($($t,)*) {
            fn read<S: Source>(from: S) -> Result<Self> {
                let mut l = from.list("a tuple")?;
                let all = ($(one::<$t, _>(&mut l, $i, $n)?,)*);
                end(&mut l, $n)?;
                Ok(all)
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

/// Something that the key of an object can stand for.
pub trait FromKey: Sized {
    fn from_key(key: String) -> Result<Self>;
}
impl FromKey for String {
    fn from_key(key: String) -> Result<String> {
        Ok(key)
    }
}

impl FromFields for Map {
    type Partial = Map;
    fn start<S: Source>(_: &S) -> Result<Map> {
        Ok(Map::new())
    }
    fn take<O: Object>(p: &mut Map, key: &str, from: &mut O) -> Result<bool> {
        p.insert(key.into(), from.value().value()?);
        Ok(true)
    }
    fn done(p: Map) -> Result<Map> {
        Ok(p)
    }
}
impl FromJson for Map {
    fn read<S: Source>(from: S) -> Result<Map> {
        let wanted = "a map";
        match from.value()? {
            Value::Object(o) => Ok(o),
            v => wrong(&v, wanted),
        }
    }
}
impl<K: FromKey + Ord, V: FromJson> FromJson for BTreeMap<K, V> {
    fn read<S: Source>(from: S) -> Result<Self> {
        read_fields(from, "a map")
    }
}
/// Takes every key, so among other fields it has to be the last.
impl<K: FromKey + Ord, V: FromJson> FromFields for BTreeMap<K, V> {
    type Partial = Self;
    fn start<S: Source>(_: &S) -> Result<Self> {
        Ok(BTreeMap::new())
    }
    fn take<O: Object>(p: &mut Self, key: &str, from: &mut O) -> Result<bool> {
        p.insert(K::from_key(key.into())?, V::read(from.value())?);
        Ok(true)
    }
    fn done(p: Self) -> Result<Self> {
        Ok(p)
    }
}
impl<T: FromFields> FromFields for Box<T> {
    type Partial = T::Partial;
    fn start<S: Source>(from: &S) -> Result<T::Partial> {
        T::start(from)
    }
    fn take<O: Object>(p: &mut T::Partial, key: &str, from: &mut O) -> Result<bool> {
        T::take(p, key, from)
    }
    fn done(p: T::Partial) -> Result<Self> {
        T::done(p).map(Box::new)
    }
}
