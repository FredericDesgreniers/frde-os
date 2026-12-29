//! JSON: text to values and types, and back. Everything on the disk, everything
//! a model says and most of what a web server answers goes through here.
//!
//! A type says once how it's read and written, with `#[derive(FromJson, ToJson)]`,
//! and that works for text as well as for a [`Value`], without going through the
//! other. The derive is in `json-derive`, which lists what `#[json(...)]` can say.
//!
//! Owns: the form of JSON that is on every disk: the order of keys, how numbers are written, what is an error.
//! Never: knows what any of it means, or guesses at text that isn't quite JSON.
//! Instead: the types are in the layer that they belong to, with their old forms.
//! Distrusts: all text that it reads: how deep, how long, how repetitive and how broken it is.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod float;
mod map;
mod number;
mod read;
mod value;
mod write;

use alloc::{boxed::Box, string::String, vec::Vec};
use core::fmt;

/// Words in `#[json(...)]` that mean nothing where they are, don't compile:
///
/// ```
/// #[derive(fos_json::FromJson)]
/// #[json(rename_all = "lowercase")]
/// struct A { #[json(flatten)] a: fos_json::Map }
/// ```
/// ```compile_fail
/// #[derive(fos_json::FromJson)]
/// #[json(rename_all = "lowercase")]
/// struct A(fos_json::Map);
/// ```
/// ```compile_fail
/// #[derive(fos_json::FromJson)]
/// #[json(rename_all = "lowercase")]
/// struct A { #[json(flatten, rename = "b")] a: fos_json::Map }
/// ```
/// ```compile_fail
/// #[derive(fos_json::FromJson)]
/// #[json(rename_all = "lowercase", tag = "b")]
/// struct A { #[json(flatten)] a: fos_json::Map }
/// ```
/// ```compile_fail
/// #[derive(fos_json::FromJson)]
/// #[json(rename_all = "lowercase", deny_unknown_fields)]
/// struct A { #[json(flatten)] a: fos_json::Map }
/// ```
/// ```compile_fail
/// #[derive(fos_json::FromJson)]
/// #[json(rename_all = "lowercase")]
/// struct A { #[json(skip, rename = "b")] a: fos_json::Map }
/// ```
/// ```compile_fail
/// #[derive(fos_json::ToJson)]
/// #[json(rename_all = "lowercase")]
/// struct A { #[json(skip_serializing, skip_serializing_if = "fos_json::Map::is_empty")] a: fos_json::Map }
/// ```
/// ```compile_fail
/// #[derive(fos_json::FromJson)]
/// #[json(rename_all = "lowercase", untagged)]
/// enum A { B(fos_json::Map) }
/// ```
pub use fos_json_derive::{FromJson, ToJson};
pub use map::Map;
pub use number::Number;
pub use read::{
    beside, once, read_fields, read_str, set, unknown_field, unknown_variant, FromFields, FromJson, Inside, List, Object, Opened, Source, Text,
};
pub use value::Value;
pub use write::{ListOut, ObjectOut, Sink, ToFields, ToJson};

#[doc(hidden)]
pub use alloc::vec;

/// Why something couldn't be read, in words that a model can act on.
#[derive(Clone, PartialEq, Eq)]
pub struct Error(Box<Why>); // Small, because it's a part of every result.

#[derive(Clone, PartialEq, Eq)]
struct Why {
    what: String,
    /// The line and column in the text, from 1.
    place: Option<(usize, usize)>,
}

impl Error {
    #[cold]
    pub fn new(what: impl Into<String>) -> Error {
        Error(Box::new(Why { what: what.into(), place: None }))
    }
    /// The line and column in the text, from 1. For who can't repeat the rest, because it
    /// quotes the text.
    pub fn place(&self) -> Option<(usize, usize)> {
        self.0.place
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0.what)?;
        self.0.place.map_or(Ok(()), |(line, column)| write!(f, " at line {line} column {column}"))
    }
}
impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Error({self})")
    }
}
impl core::error::Error for Error {}

pub type Result<T> = core::result::Result<T, Error>;

pub fn from_str<T: FromJson>(text: &str) -> Result<T> {
    read_str(text, |text| T::read(text))
}

pub fn from_slice<T: FromJson>(text: &[u8]) -> Result<T> {
    from_str(core::str::from_utf8(text).map_err(|_| Error::new("invalid unicode code point"))?)
}

pub fn from_value<T: FromJson>(v: Value) -> Result<T> {
    T::read(v)
}

pub fn to_string(v: &(impl ToJson + ?Sized)) -> String {
    let mut out = String::with_capacity(128);
    v.write(&mut out);
    out
}

pub fn to_vec(v: &(impl ToJson + ?Sized)) -> Vec<u8> {
    to_string(v).into_bytes()
}

/// With line breaks, for people.
pub fn to_string_pretty(v: &(impl ToJson + ?Sized)) -> String {
    write::spread(&to_string(v))
}

pub fn to_value(v: impl ToJson) -> Value {
    v.write(write::Tree)
}

/// A [`Value`] from something that looks like JSON, with expressions in it.
#[macro_export]
macro_rules! json {
    // The items of a list that are done, and then what is left.
    (@list [$($v:expr,)*]) => { $crate::vec![$($v),*] };
    (@list [$($v:expr,)*] null $(, $($t:tt)*)?) => { $crate::json!(@list [$($v,)* $crate::Value::Null,] $($($t)*)?) };
    (@list [$($v:expr,)*] [$($i:tt)*] $(, $($t:tt)*)?) => { $crate::json!(@list [$($v,)* $crate::json!([$($i)*]),] $($($t)*)?) };
    (@list [$($v:expr,)*] {$($i:tt)*} $(, $($t:tt)*)?) => { $crate::json!(@list [$($v,)* $crate::json!({$($i)*}),] $($($t)*)?) };
    (@list [$($v:expr,)*] $i:expr $(, $($t:tt)*)?) => { $crate::json!(@list [$($v,)* $crate::to_value(&$i),] $($($t)*)?) };
    (@object $o:ident) => {};
    (@object $o:ident $k:tt : null $(, $($t:tt)*)?) => { $o.insert($k.into(), $crate::Value::Null); $crate::json!(@object $o $($($t)*)?) };
    (@object $o:ident $k:tt : [$($i:tt)*] $(, $($t:tt)*)?) => { $o.insert($k.into(), $crate::json!([$($i)*])); $crate::json!(@object $o $($($t)*)?) };
    (@object $o:ident $k:tt : {$($i:tt)*} $(, $($t:tt)*)?) => { $o.insert($k.into(), $crate::json!({$($i)*})); $crate::json!(@object $o $($($t)*)?) };
    (@object $o:ident $k:tt : $i:expr $(, $($t:tt)*)?) => { $o.insert($k.into(), $crate::to_value(&$i)); $crate::json!(@object $o $($($t)*)?) };
    (null) => { $crate::Value::Null };
    ([$($t:tt)*]) => { $crate::Value::Array($crate::json!(@list [] $($t)*)) };
    ({}) => { $crate::Value::Object($crate::Map::new()) };
    ({$($t:tt)*}) => {{
        let mut object = $crate::Map::new();
        $crate::json!(@object object $($t)*);
        $crate::Value::Object(object)
    }};
    ($i:expr) => { $crate::to_value(&$i) };
}
