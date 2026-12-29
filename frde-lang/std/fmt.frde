use crate::{mem, intrinsics as i, string::String};
pub type Result = crate::result::Result<(), Error>;
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, PartialOrd, Ord, Hash)]
pub struct Error;
impl Display for Error { fn fmt(&self, f: &mut Formatter) -> Result { f.write_str("an error occurred when formatting an argument") } }
impl crate::error::Error for Error {}
pub trait Write {
    fn write_str(&mut self, s: &str) -> Result;
    fn write_char(&mut self, c: char) -> Result { self.write_str(c.encode_utf8(&mut [0; 4])) }
    fn write_fmt(&mut self, a: Arguments) -> Result where Self: Sized { write(self, a) }
}
impl<W: Write + ?Sized> Write for &mut W { fn write_str(&mut self, s: &str) -> Result { (**self).write_str(s) } fn write_char(&mut self, c: char) -> Result { (**self).write_char(c) } }
impl dyn Write { pub fn write_fmt(&mut self, a: Arguments) -> Result { write(self, a) } }

/// The text around the values, and the values. The compiler makes these from `format_args!`.
#[lang = "arguments"]
#[derive(Clone, Copy)]
pub struct Arguments { template: &[u8], args: &[Argument] }
impl Arguments {
    pub fn as_str(&self) -> Option<&static str> { if self.template.is_empty() { return Some("") } if self.args.is_empty() && self.template.len() >= 3 && self.template[0] == 0 && self.template.len() == 3 + (self.template[1] as usize | (self.template[2] as usize) << 8) { Some(unsafe { crate::str::from_utf8_unchecked(crate::slice::from_raw_parts(self.template.as_ptr().add(3), self.template.len() - 3)) }) } else { None } }
}
impl Display for Arguments { fn fmt(&self, f: &mut Formatter) -> Result { write(f.out, *self) } }
impl Debug for Arguments { fn fmt(&self, f: &mut Formatter) -> Result { write(f.out, *self) } }
/// Something to show, with the function that shows it. Its type is gone, but the two were put together while it was known.
#[lang = "argument"]
#[derive(Clone, Copy)]
pub struct Argument { v: *const u8, f: fn(*const u8, &mut Formatter) -> Result, of: crate::marker::PhantomData<&u8> }
#[inline]
pub fn argument<T>(v: &T, f: fn(&T, &mut Formatter) -> Result) -> Argument { Argument { v: v as *const T as *const u8, f: unsafe { mem::transmute(f) }, of: crate::marker::PhantomData } }
/// Stands in for how to show a number that is only a width.
pub fn no_format(_: &usize, _: &mut Formatter) -> Result { Ok(()) }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Alignment { Left, Right, Center }
#[derive(Clone, Copy)]
struct Options { plus: bool, alt: bool, zero: bool, hex: u8, align: u8, fill: char, width: Option<usize>, precision: Option<usize> }
const PLAIN: Options = Options { plus: false, alt: false, zero: false, hex: 0, align: 0, fill: ' ', width: None, precision: None };
#[lang = "formatter"]
pub struct Formatter { out: &mut dyn Write, o: Options }

pub fn write(out: &mut dyn Write, a: Arguments) -> Result {
    let (t, mut at) = (a.template, 0);
    // The compiler made the template, so what it says is there is there.
    let number = |at: &mut usize| { let n = t[*at] as usize | (t[*at + 1] as usize) << 8 | (t[*at + 2] as usize) << 16 | (t[*at + 3] as usize) << 24; *at += 4; n };
    while at < t.len() {
        match t[at] {
            0 => { let n = t[at + 1] as usize | (t[at + 2] as usize) << 8; at += 3; out.write_str(unsafe { crate::str::from_utf8_unchecked(&t[at..at + n]) })?; at += n; }
            1 => { let x = &a.args[t[at + 1] as usize]; at += 2; (x.f)(x.v, &mut Formatter { out, o: PLAIN })?; }
            _ => {
                let x = &a.args[t[at + 1] as usize];
                let flags = t[at + 2];
                let align = t[at + 3];
                at += 4;
                let fill = char::from_u32(number(&mut at) as u32).unwrap_or(' ');
                let mut count = |at: &mut usize| { let kind = t[*at]; *at += 1; let n = number(at); match kind { 0 => None, 1 => Some(n), _ => Some(unsafe { *(a.args[n].v as *const usize) }) } };
                let width = count(&mut at);
                let precision = count(&mut at);
                let o = Options { plus: flags & 1 != 0, alt: flags & 2 != 0, zero: flags & 4 != 0, hex: flags >> 4 & 3, align, fill, width, precision };
                (x.f)(x.v, &mut Formatter { out, o })?;
            }
        }
    }
    Ok(())
}
pub fn format(a: Arguments) -> String { if let Some(s) = a.as_str() { return String::from(s) } let mut s = String::with_capacity(a.template.len()); write(&mut s, a).expect("a formatting trait implementation returned an error"); s }

impl<'a> Formatter<'a> {
    #[inline] pub fn write_str(&mut self, s: &str) -> Result { self.out.write_str(s) }
    #[inline] pub fn write_char(&mut self, c: char) -> Result { self.out.write_char(c) }
    pub fn write_fmt(&mut self, a: Arguments) -> Result { write(self.out, a) }
    pub fn alternate(&self) -> bool { self.o.alt }
    pub fn width(&self) -> Option<usize> { self.o.width }
    pub fn precision(&self) -> Option<usize> { self.o.precision }
    pub fn fill(&self) -> char { self.o.fill }
    pub fn sign_plus(&self) -> bool { self.o.plus }
    pub fn sign_aware_zero_pad(&self) -> bool { self.o.zero }
    pub fn align(&self) -> Option<Alignment> { match self.o.align { 1 => Some(Alignment::Left), 2 => Some(Alignment::Right), 3 => Some(Alignment::Center), _ => None } }
    fn padded(&mut self, n: usize, normal: u8, f: impl FnOnce(&mut Self) -> Result) -> Result {
        let room = self.o.width.unwrap_or(0).saturating_sub(n);
        let before = match if self.o.align == 0 { normal } else { self.o.align } { 1 => 0, 2 => room, _ => room / 2 };
        let fill = self.o.fill;
        for _ in 0..before { self.out.write_char(fill)?; }
        f(self)?;
        for _ in before..room { self.out.write_char(fill)?; }
        Ok(())
    }
    /// Text, cut off at the precision and filled up to the width.
    pub fn pad(&mut self, s: &str) -> Result {
        if self.o.width.is_none() && self.o.precision.is_none() { return self.out.write_str(s) }
        let s = match self.o.precision { Some(p) => match s.char_indices().nth(p) { Some((i, _)) => &s[..i], None => s }, None => s };
        self.padded(s.chars().count(), 1, |f| f.out.write_str(s))
    }
    pub fn pad_integral(&mut self, up: bool, prefix: &str, s: &str) -> Result { self.pad_number(up, if self.o.alt { prefix } else { "" }, s) }
    pub(crate) fn pad_number(&mut self, up: bool, prefix: &str, s: &str) -> Result {
        let sign = if !up { "-" } else if self.o.plus { "+" } else { "" };
        if self.o.width.is_none() { if !sign.is_empty() { self.out.write_str(sign)?; } if !prefix.is_empty() { self.out.write_str(prefix)?; } return self.out.write_str(s) }
        let n = sign.len() + prefix.len() + s.len();
        if self.o.zero { self.out.write_str(sign)?; self.out.write_str(prefix)?; for _ in n..self.o.width.unwrap_or(0) { self.out.write_char('0')?; } return self.out.write_str(s) }
        self.padded(n, 2, |f| { f.out.write_str(sign)?; f.out.write_str(prefix)?; f.out.write_str(s) })
    }
    pub fn debug_struct<'b>(&'b mut self, name: &str) -> DebugStruct<'b, 'a> { let ok = self.write_str(name); DebugStruct { f: self, ok, any: false } }
    pub fn debug_tuple<'b>(&'b mut self, name: &str) -> DebugTuple<'b, 'a> { let ok = self.write_str(name); DebugTuple { f: self, ok, n: 0, unnamed: name.is_empty() } }
    pub fn debug_list<'b>(&'b mut self) -> DebugList<'b, 'a> { let ok = self.write_str("["); DebugList { f: self, ok, any: false, end: "]" } }
    pub fn debug_set<'b>(&'b mut self) -> DebugList<'b, 'a> { let ok = self.write_str("{"); DebugList { f: self, ok, any: false, end: "}" } }
    pub fn debug_map<'b>(&'b mut self) -> DebugMap<'b, 'a> { let ok = self.write_str("{"); DebugMap { f: self, ok, any: false } }
}
impl Write for Formatter { fn write_str(&mut self, s: &str) -> Result { self.out.write_str(s) } fn write_char(&mut self, c: char) -> Result { self.out.write_char(c) } }

pub trait Display { fn fmt(&self, f: &mut Formatter) -> Result; }
pub trait Debug { fn fmt(&self, f: &mut Formatter) -> Result; }
pub trait LowerHex { fn fmt(&self, f: &mut Formatter) -> Result; }
pub trait UpperHex { fn fmt(&self, f: &mut Formatter) -> Result; }
pub trait Octal { fn fmt(&self, f: &mut Formatter) -> Result; }
pub trait Binary { fn fmt(&self, f: &mut Formatter) -> Result; }
pub trait LowerExp { fn fmt(&self, f: &mut Formatter) -> Result; }
pub trait UpperExp { fn fmt(&self, f: &mut Formatter) -> Result; }
pub trait Pointer { fn fmt(&self, f: &mut Formatter) -> Result; }
macro_rules! through { ($($t:ident)*) => { $(
    impl<T: $t + ?Sized> $t for &T { #[inline] fn fmt(&self, f: &mut Formatter) -> Result { (**self).fmt(f) } }
    impl<T: $t + ?Sized> $t for &mut T { #[inline] fn fmt(&self, f: &mut Formatter) -> Result { (**self).fmt(f) } }
)* } }
through!(Display Debug LowerHex UpperHex Octal Binary);
impl<T: ?Sized> Pointer for &T { fn fmt(&self, f: &mut Formatter) -> Result { Pointer::fmt(&(*self as *const T), f) } }
impl<T: ?Sized> Pointer for &mut T { fn fmt(&self, f: &mut Formatter) -> Result { Pointer::fmt(&&raw const **self, f) } }

/// Whether it isn't below zero, and how far it is from it, if it's a whole number of at most 64 bits.
#[inline]
pub(crate) fn whole<T: ?Sized>(v: &T) -> Option<(bool, u64)> {
    use crate::intrinsics as i;
    // SAFETY: what is read has the type that was asked about.
    unsafe {
        let id = i::type_id::<T>();
        macro_rules! ask { ($($t:ident)*) => { $(if id == i::type_id::<$t>() { let v = *(v as *const T as *const $t); return Some((v >= 0, v.unsigned_abs() as u64)) })* } }
        if i::is_number::<T>() { ask!(u8 u16 u32 u64 usize i8 i16 i32 i64 isize); }
    }
    None
}
pub(crate) fn decimal(up: bool, n: u64) -> String {
    let mut d = Digits::new();
    let d = d.decimal(n);
    let mut s = String::with_capacity(d.len() + 1);
    if !up { s.push('-'); }
    s.push_str(d);
    s
}
/// Room for the digits of any whole number.
pub struct Digits { b: [u8; 128] }
impl Digits {
    /// SAFETY: only what was written is read.
    #[inline]
    pub fn new() -> Digits { Digits { b: unsafe { crate::intrinsics::uninit() } } }
    pub fn decimal(&mut self, mut v: u64) -> &str {
        let mut at = 128;
        while v >= 100 { let r = (v % 100) as usize * 2; v /= 100; at -= 2; self.b[at] = PAIRS[r]; self.b[at + 1] = PAIRS[r + 1]; }
        if v >= 10 { let r = v as usize * 2; at -= 2; self.b[at] = PAIRS[r]; self.b[at + 1] = PAIRS[r + 1]; } else { at -= 1; self.b[at] = b'0' + v as u8; }
        unsafe { crate::str::from_utf8_unchecked(&self.b[at..]) }
    }
    fn long(&mut self, mut v: u128) -> &str { let mut at = 128; loop { at -= 1; self.b[at] = b'0' + (v % 10) as u8; v /= 10; if v == 0 { break } } unsafe { crate::str::from_utf8_unchecked(&self.b[at..]) } }
    fn bits(&mut self, mut v: u128, by: u32, upper: bool) -> &str { let mut at = 128; let mask = (1u128 << by) - 1; loop { let d = (v & mask) as u8; at -= 1; self.b[at] = if d < 10 { b'0' + d } else if upper { b'A' - 10 + d } else { b'a' - 10 + d }; v >>= by; if v == 0 { break } } unsafe { crate::str::from_utf8_unchecked(&self.b[at..]) } }
}
static PAIRS: [u8; 200] = *b"00010203040506070809101112131415161718192021222324252627282930313233343536373839404142434445464748495051525354555657585960616263646566676869707172737475767778798081828384858687888990919293949596979899";
/// Rust's name for it.
pub struct NumBuffer<T> { d: Digits, of: crate::marker::PhantomData<T> }
impl<T> NumBuffer<T> { pub fn new() -> Self { NumBuffer { d: Digits::new(), of: crate::marker::PhantomData } } }
macro_rules! ints {
    ($($t:ident $u:ident)*) => { $(
        impl Display for $t { fn fmt(&self, f: &mut Formatter) -> Result { let mut d = Digits::new(); f.pad_number(*self >= 0, "", d.decimal(self.unsigned_abs() as u64)) } }
        impl $t { pub fn format_into(self, b: &mut NumBuffer<$t>) -> &str { let n = self.unsigned_abs() as u64; if self >= 0 { return b.d.decimal(n) } let at = 128 - b.d.decimal(n).len() - 1; b.d.b[at] = b'-'; unsafe { crate::str::from_utf8_unchecked(&b.d.b[at..]) } } }
        ints!(@bits $t $u);
    )* };
    (@bits $t:ident $u:ident) => {
        impl Debug for $t { fn fmt(&self, f: &mut Formatter) -> Result { match f.o.hex { 1 => LowerHex::fmt(self, f), 2 => UpperHex::fmt(self, f), _ => Display::fmt(self, f) } } }
        impl LowerHex for $t { fn fmt(&self, f: &mut Formatter) -> Result { let mut d = Digits::new(); f.pad_integral(true, "0x", d.bits(*self as $u as u128, 4, false)) } }
        impl UpperHex for $t { fn fmt(&self, f: &mut Formatter) -> Result { let mut d = Digits::new(); f.pad_integral(true, "0x", d.bits(*self as $u as u128, 4, true)) } }
        impl Octal for $t { fn fmt(&self, f: &mut Formatter) -> Result { let mut d = Digits::new(); f.pad_integral(true, "0o", d.bits(*self as $u as u128, 3, false)) } }
        impl Binary for $t { fn fmt(&self, f: &mut Formatter) -> Result { let mut d = Digits::new(); f.pad_integral(true, "0b", d.bits(*self as $u as u128, 1, false)) } }
    };
}
ints!(u8 u8 u16 u16 u32 u32 u64 u64 usize usize i8 u8 i16 u16 i32 u32 i64 u64 isize usize);
ints!(@bits u128 u128);
ints!(@bits i128 u128);
impl Display for u128 { fn fmt(&self, f: &mut Formatter) -> Result { let mut d = Digits::new(); f.pad_number(true, "", d.long(*self)) } }
impl Display for i128 { fn fmt(&self, f: &mut Formatter) -> Result { let mut d = Digits::new(); f.pad_number(*self >= 0, "", d.long(self.unsigned_abs())) } }
impl Display for f64 { fn fmt(&self, f: &mut Formatter) -> Result { self.show(f, false) } }
impl Debug for f64 { fn fmt(&self, f: &mut Formatter) -> Result { self.show(f, true) } }
impl Display for f32 { fn fmt(&self, f: &mut Formatter) -> Result { self.show(f, false) } }
impl Debug for f32 { fn fmt(&self, f: &mut Formatter) -> Result { self.show(f, true) } }
impl LowerExp for f64 { fn fmt(&self, f: &mut Formatter) -> Result { self.show_exp(f) } }
impl LowerExp for f32 { fn fmt(&self, f: &mut Formatter) -> Result { self.show_exp(f) } }
impl Display for bool { fn fmt(&self, f: &mut Formatter) -> Result { f.pad(if *self { "true" } else { "false" }) } }
impl Debug for bool { fn fmt(&self, f: &mut Formatter) -> Result { f.pad(if *self { "true" } else { "false" }) } }
impl Display for str { #[inline] fn fmt(&self, f: &mut Formatter) -> Result { f.pad(self) } }
impl Display for char { fn fmt(&self, f: &mut Formatter) -> Result { f.pad(self.encode_utf8(&mut [0; 4])) } }
impl Display for ! { fn fmt(&self, _: &mut Formatter) -> Result { *self } }
impl Debug for ! { fn fmt(&self, _: &mut Formatter) -> Result { *self } }
/// A character as it would be written in a program. `quote` is what surrounds it.
pub(crate) fn escape(c: char, quote: char, out: &mut dyn Write) -> Result {
    match c {
        '\0' => out.write_str("\\0"), '\t' => out.write_str("\\t"), '\n' => out.write_str("\\n"), '\r' => out.write_str("\\r"), '\\' => out.write_str("\\\\"),
        '"' if quote == '"' || quote == '\0' => out.write_str("\\\""),
        '\'' if quote == '\'' || quote == '\0' => out.write_str("\\'"),
        ' '..='~' => out.write_char(c),
        _ if crate::unicode::has(&crate::unicode::HIDDEN, c) => write(out, format_args!("\\u{{{:x}}}", c as u32)),
        _ => out.write_char(c),
    }
}
impl Debug for str { fn fmt(&self, f: &mut Formatter) -> Result { f.out.write_char('"')?; for c in self.chars() { escape(c, '"', f.out)?; } f.out.write_char('"') } }
impl Debug for char { fn fmt(&self, f: &mut Formatter) -> Result { f.out.write_char('\'')?; escape(*self, '\'', f.out)?; f.out.write_char('\'') } }
impl Debug for () { fn fmt(&self, f: &mut Formatter) -> Result { f.pad("()") } }
macro_rules! tuple { ($($t:ident $i:tt)*) => { impl<$($t: Debug),*> Debug for ($($t,)*) { fn fmt(&self, f: &mut Formatter) -> Result { f.debug_tuple("")$(.field(&self.$i))*.finish() } } } }
tuple!(A 0);
tuple!(A 0 B 1);
tuple!(A 0 B 1 C 2);
tuple!(A 0 B 1 C 2 D 3);
tuple!(A 0 B 1 C 2 D 3 E 4);
tuple!(A 0 B 1 C 2 D 3 E 4 F 5);
tuple!(A 0 B 1 C 2 D 3 E 4 F 5 G 6);
tuple!(A 0 B 1 C 2 D 3 E 4 F 5 G 6 H 7);

/// Moves every line further in, for `{:#?}`.
struct Indented { out: &mut dyn Write, start: bool }
impl Write for Indented { fn write_str(&mut self, s: &str) -> Result { for l in s.split_inclusive('\n') { if self.start { self.out.write_str("    ")?; } self.start = l.ends_with('\n'); self.out.write_str(l)?; } Ok(()) } }
fn inside(f: &mut Formatter, g: &mut dyn FnMut(&mut Formatter) -> Result) -> Result { let o = f.o; let mut out = Indented { out: &mut *f.out, start: true }; let mut f = Formatter { out: &mut out, o }; g(&mut f)?; f.write_str(",\n") }
pub struct DebugStruct<'a, 'b> { f: &'a mut Formatter<'b>, ok: Result, any: bool }
impl DebugStruct {
    pub fn field(&mut self, name: &str, v: &dyn Debug) -> &mut Self {
        if self.ok.is_ok() { self.ok = if self.f.o.alt { let first = if self.any { Ok(()) } else { self.f.write_str(" {\n") }; first.and_then(|_| inside(self.f, &mut |f| { f.write_str(name)?; f.write_str(": ")?; v.fmt(f) })) } else { self.short(name, v) }; }
        self.any = true;
        self
    }
    fn short(&mut self, name: &str, v: &dyn Debug) -> Result { self.f.write_str(if self.any { ", " } else { " { " })?; self.f.write_str(name)?; self.f.write_str(": ")?; v.fmt(self.f) }
    pub fn finish_non_exhaustive(&mut self) -> Result { self.ok?; self.f.write_str(if self.any { ", .. }" } else { " { .. }" }) }
    pub fn finish(&mut self) -> Result { self.ok?; if self.any { self.f.write_str(if self.f.o.alt { "}" } else { " }" }) } else { Ok(()) } }
}
pub struct DebugTuple<'a, 'b> { f: &'a mut Formatter<'b>, ok: Result, n: usize, unnamed: bool }
impl DebugTuple {
    pub fn field(&mut self, v: &dyn Debug) -> &mut Self { if self.ok.is_ok() { self.ok = self.one(v); } self.n += 1; self }
    fn one(&mut self, v: &dyn Debug) -> Result { if self.f.o.alt { if self.n == 0 { self.f.write_str("(\n")?; } inside(self.f, &mut |f| v.fmt(f)) } else { self.f.write_str(if self.n == 0 { "(" } else { ", " })?; v.fmt(self.f) } }
    pub fn finish(&mut self) -> Result { self.ok?; if self.n > 0 { if self.n == 1 && self.unnamed && !self.f.o.alt { self.f.write_str(",")?; } self.f.write_str(")") } else { Ok(()) } }
}
pub struct DebugList<'a, 'b> { f: &'a mut Formatter<'b>, ok: Result, any: bool, end: &static str }
pub type DebugSet = DebugList;
impl DebugList {
    pub fn entry(&mut self, v: &dyn Debug) -> &mut Self { if self.ok.is_ok() { self.ok = self.one(v); } self.any = true; self }
    fn one(&mut self, v: &dyn Debug) -> Result { if self.f.o.alt { if !self.any { self.f.write_str("\n")?; } inside(self.f, &mut |f| v.fmt(f)) } else { if self.any { self.f.write_str(", ")?; } v.fmt(self.f) } }
    pub fn entries<D: Debug, I: IntoIterator<Item = D>>(&mut self, i: I) -> &mut Self { for v in i { self.entry(&v); } self }
    pub fn finish(&mut self) -> Result { self.ok?; let end = self.end; self.f.write_str(end) }
}
pub struct DebugMap<'a, 'b> { f: &'a mut Formatter<'b>, ok: Result, any: bool }
impl DebugMap {
    pub fn entry(&mut self, k: &dyn Debug, v: &dyn Debug) -> &mut Self { if self.ok.is_ok() { self.ok = self.one(k, v); } self.any = true; self }
    fn one(&mut self, k: &dyn Debug, v: &dyn Debug) -> Result { if self.f.o.alt { if !self.any { self.f.write_str("\n")?; } inside(self.f, &mut |f| { k.fmt(f)?; f.write_str(": ")?; v.fmt(f) }) } else { if self.any { self.f.write_str(", ")?; } k.fmt(self.f)?; self.f.write_str(": ")?; v.fmt(self.f) } }
    pub fn entries<K: Debug, V: Debug, I: IntoIterator<Item = (K, V)>>(&mut self, i: I) -> &mut Self { for (k, v) in i { self.entry(&k, &v); } self }
    pub fn finish(&mut self) -> Result { self.ok?; self.f.write_str("}") }
}
/// Shows something with a closure.
pub struct FromFn<F> { f: F }
pub fn from_fn<F: Fn(&mut Formatter) -> Result>(f: F) -> FromFn<F> { FromFn { f } }
impl<F: Fn(&mut Formatter) -> Result> Display for FromFn<F> { fn fmt(&self, f: &mut Formatter) -> Result { (self.f)(f) } }
impl<F: Fn(&mut Formatter) -> Result> Debug for FromFn<F> { fn fmt(&self, f: &mut Formatter) -> Result { (self.f)(f) } }
