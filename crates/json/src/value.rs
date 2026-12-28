use crate::{to_string, write::{in_pieces, spread}, Map, Number};
use alloc::{string::String, vec::Vec};
use core::{fmt, ops};

/// Any JSON.
#[derive(Clone, Default, PartialEq, Eq)]
pub enum Value {
    #[default]
    Null,
    Bool(bool),
    Number(Number),
    String(String),
    Array(Vec<Value>),
    Object(Map),
}

impl Value {
    pub fn as_str(&self) -> Option<&str> {
        if let Value::String(s) = self { Some(s) } else { None }
    }
    pub fn as_bool(&self) -> Option<bool> {
        if let Value::Bool(b) = self { Some(*b) } else { None }
    }
    pub fn as_number(&self) -> Option<&Number> {
        if let Value::Number(n) = self { Some(n) } else { None }
    }
    pub fn as_u64(&self) -> Option<u64> {
        self.as_number()?.as_u64()
    }
    pub fn as_i64(&self) -> Option<i64> {
        self.as_number()?.as_i64()
    }
    pub fn as_f64(&self) -> Option<f64> {
        self.as_number()?.as_f64()
    }
    pub fn as_array(&self) -> Option<&Vec<Value>> {
        if let Value::Array(a) = self { Some(a) } else { None }
    }
    pub fn as_array_mut(&mut self) -> Option<&mut Vec<Value>> {
        if let Value::Array(a) = self { Some(a) } else { None }
    }
    pub fn as_object(&self) -> Option<&Map> {
        if let Value::Object(o) = self { Some(o) } else { None }
    }
    pub fn as_object_mut(&mut self) -> Option<&mut Map> {
        if let Value::Object(o) = self { Some(o) } else { None }
    }
    pub fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }
    pub fn is_string(&self) -> bool {
        matches!(self, Value::String(_))
    }
    pub fn is_array(&self) -> bool {
        matches!(self, Value::Array(_))
    }
    pub fn is_object(&self) -> bool {
        matches!(self, Value::Object(_))
    }
    pub fn get(&self, at: impl At) -> Option<&Value> {
        at.of(self)
    }
    pub fn get_mut(&mut self, at: impl At) -> Option<&mut Value> {
        at.of_mut(self)
    }
    /// What it is, leaving nothing.
    pub fn take(&mut self) -> Value {
        core::mem::take(self)
    }
}

/// A key of an object, or a place in a list.
pub trait At {
    fn of(self, v: &Value) -> Option<&Value>;
    fn of_mut(self, v: &mut Value) -> Option<&mut Value>;
    /// The same, but a key is added if it isn't there.
    fn of_new(self, v: &mut Value) -> &mut Value;
}
impl At for &str {
    fn of(self, v: &Value) -> Option<&Value> {
        v.as_object()?.get(self)
    }
    fn of_mut(self, v: &mut Value) -> Option<&mut Value> {
        v.as_object_mut()?.get_mut(self)
    }
    fn of_new(self, v: &mut Value) -> &mut Value {
        if v.is_null() {
            *v = Value::Object(Map::new());
        }
        match v {
            Value::Object(o) => o.get_or_add(self),
            v => panic!("{v} has no keys, such as {self}"),
        }
    }
}
impl At for &String {
    fn of(self, v: &Value) -> Option<&Value> {
        self.as_str().of(v)
    }
    fn of_mut(self, v: &mut Value) -> Option<&mut Value> {
        self.as_str().of_mut(v)
    }
    fn of_new(self, v: &mut Value) -> &mut Value {
        self.as_str().of_new(v)
    }
}
impl At for usize {
    fn of(self, v: &Value) -> Option<&Value> {
        v.as_array()?.get(self)
    }
    fn of_mut(self, v: &mut Value) -> Option<&mut Value> {
        v.as_array_mut()?.get_mut(self)
    }
    fn of_new(self, v: &mut Value) -> &mut Value {
        match v {
            Value::Array(a) => &mut a[self],
            v => panic!("{v} isn't a list, so it has no {self}"),
        }
    }
}

/// What isn't there is null.
impl<A: At> ops::Index<A> for Value {
    type Output = Value;
    fn index(&self, at: A) -> &Value {
        at.of(self).unwrap_or(&Value::Null)
    }
}
impl<A: At> ops::IndexMut<A> for Value {
    fn index_mut(&mut self, at: A) -> &mut Value {
        at.of_new(self)
    }
}

/// As JSON, and with `{:#}` as JSON with line breaks.
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if f.alternate() {
            return f.write_str(&spread(&to_string(self)));
        }
        let mut piece = String::new();
        in_pieces(self, &mut piece, f)?;
        f.write_str(&piece)
    }
}
impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl From<bool> for Value {
    fn from(b: bool) -> Value {
        Value::Bool(b)
    }
}
impl From<&str> for Value {
    fn from(s: &str) -> Value {
        Value::String(s.into())
    }
}
impl From<String> for Value {
    fn from(s: String) -> Value {
        Value::String(s)
    }
}
impl From<Number> for Value {
    fn from(n: Number) -> Value {
        Value::Number(n)
    }
}
/// Null, if JSON has no such number.
impl From<f64> for Value {
    fn from(n: f64) -> Value {
        Number::from_f64(n).map_or(Value::Null, Value::Number)
    }
}
impl From<Map> for Value {
    fn from(o: Map) -> Value {
        Value::Object(o)
    }
}
impl<T: Into<Value>> From<Vec<T>> for Value {
    fn from(a: Vec<T>) -> Value {
        a.into_iter().collect()
    }
}
impl<T: Into<Value>> FromIterator<T> for Value {
    fn from_iter<I: IntoIterator<Item = T>>(all: I) -> Value {
        Value::Array(all.into_iter().map(Into::into).collect())
    }
}

impl PartialEq<str> for Value {
    fn eq(&self, s: &str) -> bool {
        self.as_str() == Some(s)
    }
}
impl PartialEq<&str> for Value {
    fn eq(&self, s: &&str) -> bool {
        self.as_str() == Some(s)
    }
}
impl PartialEq<String> for Value {
    fn eq(&self, s: &String) -> bool {
        self.as_str() == Some(s)
    }
}
impl PartialEq<bool> for Value {
    fn eq(&self, b: &bool) -> bool {
        self.as_bool() == Some(*b)
    }
}
impl PartialEq<f64> for Value {
    fn eq(&self, n: &f64) -> bool {
        self.as_f64() == Some(*n)
    }
}
macro_rules! whole {
    ($($t:ty)*) => {$(
        impl From<$t> for Value {
            fn from(n: $t) -> Value {
                Value::Number(n.into())
            }
        }
        impl PartialEq<$t> for Value {
            fn eq(&self, n: &$t) -> bool {
                self.as_number() == Some(&(*n).into())
            }
        }
    )*};
}
whole!(u8 u16 u32 u64 usize i8 i16 i32 i64 isize);
