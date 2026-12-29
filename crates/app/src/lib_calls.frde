//! The language's built-in functions and methods.
use crate::keep::Fields;
use crate::run::{number, Cell, Error, Machine, Res, Text, Value, MAX_LIST, MAX_STR};
use alloc::{collections::BTreeMap, format, rc::Rc, string::String, string::ToString, vec, vec::Vec};
use fos_json::{List as _, Object as _, Opened, Value as Json};

/// What a value takes as [`Json`], what an object takes on top of that, and what each thing in it adds.
/// Fixed, so that the same data fits whichever compiler made us.
pub(crate) const VALUE: usize = 32;
const OBJECT: usize = 128;
const ENTRY: usize = 72;

/// Full names. The part before the dot is the group.
const NATIVES: &[&str] = &[
    "Array", "Boolean", "Date", "Error", "Infinity", "JSON", "Map", "Math", "NaN", "Number", "Object", "Set", "String",
    "atob", "btoa", "console", "decodeURIComponent", "encodeURIComponent", "files", "isFinite", "isNaN", "now", "os", "parseFloat", "parseInt", "print", "read", "structuredClone",
    "Array.from", "Array.isArray", "Array.of", "Date.UTC", "Date.now", "JSON.parse", "JSON.stringify", "Math.abs", "Math.acos",
    "Math.asin", "Math.atan", "Math.atan2", "Math.cbrt", "Math.ceil", "Math.cos", "Math.exp", "Math.floor", "Math.hypot",
    "Math.log", "Math.log10", "Math.log2", "Math.max", "Math.min", "Math.pow", "Math.random", "Math.round", "Math.sign",
    "Math.sin", "Math.sqrt", "Math.tan", "Math.trunc", "Number.isFinite", "Number.isInteger", "Number.isNaN",
    "Number.parseFloat", "Number.parseInt", "Object.assign", "Object.entries", "Object.freeze", "Object.fromEntries",
    "Object.keys", "Object.values", "String.fromCharCode", "console.error", "console.log", "console.warn",
];

/// The methods of each kind of value. One that isn't here can't be called, so
/// the tests can go through all of them.
const METHODS: &[(&str, &[&str])] = &[
    ("list", &[
        "push", "pop", "at", "indexOf", "lastIndexOf", "includes", "shift", "unshift", "splice", "reverse", "fill", "slice",
        "concat", "join", "map", "forEach", "filter", "find", "findIndex", "findLast", "findLastIndex", "some", "every",
        "reduce", "reduceRight", "sort", "toSorted", "toReversed", "flat", "flatMap", "keys", "values", "entries", "toString",
    ]),
    ("text", &[
        "slice", "substring", "substr", "charAt", "at", "charCodeAt", "codePointAt", "indexOf", "lastIndexOf", "includes",
        "startsWith", "endsWith", "localeCompare", "toUpperCase", "toLocaleUpperCase", "toLowerCase", "toLocaleLowerCase",
        "trim", "trimStart", "trimEnd", "concat", "repeat", "padStart", "padEnd", "replace", "replaceAll", "split", "toString",
    ]),
    ("number", &["toFixed", "toString", "toLocaleString"]),
    ("table", &["add", "set", "has", "get", "delete", "clear", "forEach", "keys", "values", "entries", "toString"]),
    ("date", &[
        "getTime", "getFullYear", "getMonth", "getDate", "getDay", "getHours", "getMinutes", "getSeconds", "getMilliseconds",
        "getTimezoneOffset", "getUTCTime", "getUTCFullYear", "getUTCMonth", "getUTCDate", "getUTCDay", "getUTCHours",
        "getUTCMinutes", "getUTCSeconds", "getUTCMilliseconds", "getUTCTimezoneOffset", "toISOString", "toJSON",
        "toLocaleDateString", "toDateString", "toLocaleTimeString", "toTimeString", "toLocaleString", "toString", "valueOf",
    ]),
    ("object", &["hasOwnProperty", "toString"]),
    ("function", &["call", "toString"]),
    ("other", &["toString"]),
];

/// Everything that's built in, for tests: the functions by their full names, and
/// the methods by the kind of value they belong to.
pub fn built_in() -> impl Iterator<Item = (&'static str, &'static str)> {
    let methods = METHODS.iter().flat_map(|(kind, names)| names.iter().map(|n| (*kind, *n)));
    NATIVES.iter().map(|n| ("", *n)).chain(methods)
}

const MAX_PRINTED: usize = 64 << 10;
const CUT: &str = "(more was printed than fits)\n";

pub fn is_native(group: &str, name: &str) -> Option<&'static str> {
    // This is asked very often, and the length already tells most of them apart.
    let start = if group.is_empty() { 0 } else { group.len() + 1 };
    NATIVES.iter().copied().find(|n| {
        n.len() == start + name.len() && n.ends_with(name) && (start == 0 || n.starts_with(group) && n.as_bytes()[start - 1] == b'.')
    })
}

fn unescape(s: &str) -> Option<String> {
    let mut out = Vec::with_capacity(s.len());
    let mut bytes = s.bytes();
    while let Some(b) = bytes.next() {
        out.push(match b {
            b'%' => {
                let mut digit = || (bytes.next()? as char).to_digit(16);
                (digit()? * 16 + digit()?) as u8
            }
            b => b,
        });
    }
    String::from_utf8(out).ok()
}

/// Texts are UTF-8 here, so unlike in a browser, any text can be encoded.
fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - c.len()));
        for i in 0..4 {
            out.push(if i <= c.len() { LETTERS[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

/// Also takes the letters that are used in web addresses, and an end that is missing.
fn unbase64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut n, mut bits) = (0u32, 0);
    for b in s.trim_end_matches('=').bytes().filter(|b| !b.is_ascii_whitespace()) {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        n = n << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((n >> bits) as u8);
        }
    }
    Some(out)
}

/// Year, month from 0, and day, from days since 1970.
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 2 } else { mp - 10 };
    (yoe + era * 400 + (month < 2) as i64, month, doy - (153 * mp + 2) / 5 + 1)
}

fn days(year: i64, month: i64, day: i64) -> i64 {
    let (year, month) = (year + month.div_euclid(12), month.rem_euclid(12) + 1);
    let y = year - (month <= 2) as i64;
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468 + day - 1
}

fn millis(t: f64) -> i64 {
    // Keep dates within what the arithmetic can hold.
    if t.is_nan() { 0 } else { t.clamp(-8.64e15, 8.64e15) as i64 }
}

pub fn iso(t: f64) -> String {
    let t = millis(t);
    let (y, m, d) = civil(t.div_euclid(86_400_000));
    let s = t.rem_euclid(86_400_000);
    format!("{y:04}-{:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z", m + 1, s / 3_600_000, s / 60_000 % 60, s / 1000 % 60, s % 1000)
}

/// Where in a list `v` points: from the end if negative, as `slice` counts.
fn place(v: Option<&Value>, len: usize, default: usize, m: &mut Machine) -> Res<usize> {
    Ok(match v {
        None | Some(Value::Undefined) => default,
        Some(v) => {
            let n = m.num(v)?;
            let n = if n.is_nan() { 0.0 } else { libm::trunc(n) };
            (if n < 0.0 { n + len as f64 } else { n }).clamp(0.0, len as f64) as usize
        }
    })
}

fn found(i: Option<usize>) -> Value {
    Value::Num(i.map_or(-1.0, |i| i as f64))
}

impl Machine<'_> {
    /// Every built-in starts here, so that none is free on long texts, whichever
    /// place they are in. What goes over a list or object pays for that where it
    /// takes it.
    fn weigh(&mut self, of: Option<&Value>, args: &[Value]) -> Res<()> {
        let texts = of.into_iter().chain(args).map(|v| if let Value::Str(s) = v { s.len() / 16 } else { 0 });
        self.work(1 + args.len() + texts.sum::<usize>())
    }

    pub fn native(&mut self, name: &str, args: Vec<Value>) -> Res<Value> {
        let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Undefined);
        let n = |m: &mut Self, i: usize| args.get(i).map_or(Ok(f64::NAN), |v| m.num(v));
        self.weigh(None, &args)?;
        if let Some(f) = name.strip_prefix("Math.") {
            let x = n(self, 0)?;
            let mut all = || args.iter().map(|v| self.num(v)).collect::<Res<Vec<f64>>>();
            return Ok(Value::Num(match f {
                "abs" => libm::fabs(x),
                "acos" => libm::acos(x),
                "asin" => libm::asin(x),
                "atan" => libm::atan(x),
                "atan2" => libm::atan2(x, n(self, 1)?),
                "cbrt" => libm::cbrt(x),
                "ceil" => libm::ceil(x),
                "cos" => libm::cos(x),
                "exp" => libm::exp(x),
                "floor" => libm::floor(x),
                "hypot" => libm::sqrt(all()?.into_iter().map(|v| v * v).sum()),
                "log" => libm::log(x),
                "log10" => libm::log10(x),
                "log2" => libm::log2(x),
                "max" => all()?.into_iter().fold(f64::NEG_INFINITY, |a, b| if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }),
                "min" => all()?.into_iter().fold(f64::INFINITY, |a, b| if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) }),
                "pow" => libm::pow(x, n(self, 1)?),
                "random" => self.chance(),
                "round" => libm::floor(x + 0.5),
                "sign" if x == 0.0 || x.is_nan() => x,
                "sign" => libm::copysign(1.0, x),
                "sin" => libm::sin(x),
                "sqrt" => libm::sqrt(x),
                "tan" => libm::tan(x),
                _ => libm::trunc(x),
            }));
        }
        Ok(match name {
            "os" => {
                let before = self.held();
                let command = self.leaving(&arg(0), crate::GIVEN, None)?;
                self.given += self.held() - before;
                if self.commands.len() >= self.most_commands || self.given > crate::GIVEN.0 {
                    return self.stop("this sends too many commands at once");
                }
                self.commands.push(command);
                Value::Undefined
            }
            "read" => {
                let path = self.text(&arg(0))?;
                match self.host.read(&path) {
                    Some(s) => self.string(&s)?,
                    None => Value::Null,
                }
            }
            "files" => {
                let all = self.host.files();
                self.work(all.len() * 4)?;
                let all = all.iter().map(|f| self.string(f)).collect::<Res<_>>()?;
                self.array(all)?
            }
            // All dates are in UTC here, so this is what `new Date` does with parts.
            "Date.UTC" => match self.construct("Date", args)? {
                Value::Date(t) => Value::Num(t),
                v => v,
            },
            "now" | "Date.now" => Value::Num(self.host.now() as f64),
            "parseInt" | "Number.parseInt" => {
                let s = self.text(&arg(0))?;
                self.work(s.len() / 4)?;
                let radix = n(self, 1)?;
                let radix = if (2.0..=36.0).contains(&radix) { radix as u32 } else { 10 };
                let s = s.trim();
                let (sign, s) = match s.strip_prefix('-') {
                    Some(s) => (-1.0, s),
                    None => (1.0, s.strip_prefix('+').unwrap_or(s)),
                };
                let mut out = f64::NAN;
                for d in s.chars().map_while(|c| c.to_digit(radix)) {
                    out = if out.is_nan() { 0.0 } else { out } * radix as f64 + d as f64;
                }
                Value::Num(sign * out)
            }
            "parseFloat" | "Number.parseFloat" => {
                let s = self.text(&arg(0))?;
                self.work(s.len() / 4)?;
                let s = s.trim();
                let end = s.char_indices().find(|(_, c)| !(c.is_ascii_digit() || "+-.eE".contains(*c))).map_or(s.len(), |(i, _)| i);
                // The longest start that is a number.
                let best = (1..=end.min(40)).rev().find_map(|e| s[..e].parse::<f64>().ok());
                Value::Num(best.unwrap_or(f64::NAN))
            }
            "isNaN" | "Number.isNaN" => Value::Bool(n(self, 0)?.is_nan() && (name == "isNaN" || matches!(arg(0), Value::Num(_)))),
            "isFinite" => Value::Bool(n(self, 0)?.is_finite()),
            "Number.isFinite" => Value::Bool(matches!(arg(0), Value::Num(x) if x.is_finite())),
            "Number.isInteger" => Value::Bool(matches!(arg(0), Value::Num(x) if x.is_finite() && libm::trunc(x) == x)),
            "Number" => Value::Num(if args.is_empty() { 0.0 } else { n(self, 0)? }),
            "String" => {
                if args.is_empty() {
                    return self.string("");
                }
                Value::Str(self.text(&arg(0))?)
            }
            "Boolean" => Value::Bool(Self::truthy(&arg(0))),
            "String.fromCharCode" => {
                let codes = args.iter().map(|v| self.num(v)).collect::<Res<Vec<f64>>>()?;
                let s: String = codes.into_iter().filter_map(|n| char::from_u32(n as u32)).collect();
                self.string(&s)?
            }
            "Array.isArray" => Value::Bool(matches!(arg(0), Value::Array(_))),
            "Array.of" => self.array(args)?,
            "Array" | "Map" | "Set" | "Date" | "Error" => return self.construct(name, args),
            "Array.from" => {
                let items = match arg(0) {
                    Value::Object(i) => {
                        let len = self.prop(i, "length")?.map_or(Ok(0.0), |v| self.num(&v))?;
                        self.blank(len)?
                    }
                    v => self.items(&v)?,
                };
                match args.get(1) {
                    Some(f) => self.map(&items, f)?,
                    None => self.array(items)?,
                }
            }
            "Object.keys" => {
                let k = self.keys(&arg(0))?;
                self.array(k)?
            }
            "Object.values" | "Object.entries" => {
                let mut out = vec![];
                for k in self.keys(&arg(0))? {
                    self.work(2)?;
                    let v = self.get(&arg(0), &k)?;
                    out.push(if name == "Object.values" { v } else { self.array(vec![k, v])? });
                }
                self.array(out)?
            }
            "Object.fromEntries" => {
                let o = self.alloc(Cell::Object(vec![]))?;
                for e in self.items(&arg(0))? {
                    let pair = self.items(&e)?;
                    let k = self.text(pair.first().unwrap_or(&Value::Undefined))?;
                    self.set_prop(o, k, pair.get(1).cloned().unwrap_or(Value::Undefined))?;
                }
                Value::Object(o)
            }
            "Object.assign" => {
                if let Value::Object(to) = arg(0) {
                    for from in args.iter().skip(1) {
                        if let Value::Object(from) = from {
                            for (k, v) in self.copy_props(*from)? {
                                self.set_prop(to, k, v)?;
                            }
                        }
                    }
                }
                arg(0)
            }
            "Object.freeze" => arg(0),
            "structuredClone" => {
                let j = self.json_of(&arg(0), 0, None)?;
                self.value_of(&j)?
            }
            "JSON.parse" => {
                let s = self.text(&arg(0))?;
                // Much quicker for each letter than a step of an app.
                self.work(s.len() / 32)?;
                let mut read = Read { to: self, over: None };
                let made = fos_json::read_str(&s, |text| read.value(text));
                match (read.over, made) {
                    (Some(over), _) => return Err(over),
                    (_, Ok(v)) => v,
                    (_, Err(e)) => return self.throw(&format!("that isn't JSON: {e}")),
                }
            }
            "JSON.stringify" => {
                let indent = match arg(2) {
                    Value::Num(n) => n.clamp(0.0, 8.0) as usize,
                    _ => 0,
                };
                let mut out = Text::default();
                self.stringify(&arg(0), &mut out, indent, 0)?;
                out.done()
            }
            "print" | "console.log" | "console.warn" | "console.error" => {
                let mut line = Text::default();
                for (i, v) in args.iter().enumerate() {
                    line.add(self, if i > 0 { " " } else { "" })?;
                    match v {
                        Value::Object(_) | Value::Array(_) => self.stringify(v, &mut line, 0, 0)?,
                        v => line.write(self, v)?,
                    }
                }
                if self.printed.len() + line.len() < MAX_PRINTED {
                    self.printed += &line;
                    self.printed.push('\n');
                } else if !self.printed.ends_with(CUT) {
                    self.printed += CUT;
                }
                Value::Undefined
            }
            "encodeURIComponent" => {
                let s = self.text(&arg(0))?;
                self.work(s.len() * 4)?;
                let mut out = String::new();
                for b in s.bytes() {
                    match b {
                        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')' => out.push(b as char),
                        _ => out += &format!("%{b:02X}"),
                    }
                }
                self.string(&out)?
            }
            "decodeURIComponent" => {
                let s = self.text(&arg(0))?;
                self.work(s.len())?;
                match unescape(&s) {
                    Some(s) => self.string(&s)?,
                    None => return self.throw("that isn't encoded as it should be"),
                }
            }
            "btoa" => {
                let s = self.text(&arg(0))?;
                self.work(s.len())?;
                self.string(&base64(s.as_bytes()))?
            }
            "atob" => {
                let s = self.text(&arg(0))?;
                self.work(s.len())?;
                match unbase64(&s) {
                    Some(b) => self.string(&String::from_utf8_lossy(&b))?,
                    None => return self.throw("that isn't base64"),
                }
            }
            _ => return self.throw(&format!("{name} isn't a function")),
        })
    }

    fn chance(&mut self) -> f64 {
        self.random = self.random.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.random;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    fn blank(&mut self, len: f64) -> Res<Vec<Value>> {
        if !(0.0..=MAX_LIST as f64).contains(&len) {
            return self.throw("a list can't have that length");
        }
        self.charge(len as usize * 32)?;
        Ok(vec![Value::Undefined; len as usize])
    }

    pub fn construct(&mut self, what: &str, args: Vec<Value>) -> Res<Value> {
        self.weigh(None, &args)?;
        let first = args.first().cloned().unwrap_or(Value::Undefined);
        match what {
            "Array" => {
                let items = match (&first, args.len()) {
                    (Value::Num(n), 1) => self.blank(*n)?,
                    _ => args,
                };
                self.array(items)
            }
            "Set" | "Map" => {
                let t = self.alloc(Cell::Table { set: what == "Set", entries: vec![] })?;
                if !matches!(first, Value::Undefined | Value::Null) {
                    for e in self.items(&first)? {
                        let (k, v) = if what == "Set" {
                            (e, Value::Undefined)
                        } else {
                            let pair = self.items(&e)?;
                            (pair.first().cloned().unwrap_or(Value::Undefined), pair.get(1).cloned().unwrap_or(Value::Undefined))
                        };
                        self.put(t, k, v)?;
                    }
                }
                Ok(Value::Table(t))
            }
            "Error" => {
                let m = if matches!(first, Value::Undefined) { Value::Str("".into()) } else { Value::Str(self.text(&first)?) };
                self.object(vec![("name".into(), Value::Str("Error".into())), ("message".into(), m)])
            }
            "Date" => {
                let given = args.iter().map(|v| self.num(v)).collect::<Res<Vec<f64>>>()?;
                let at = |i: usize, d: f64| given.get(i).copied().unwrap_or(d) as i64;
                Ok(Value::Date(match (&first, args.len()) {
                    (_, 0) => self.host.now() as f64,
                    (Value::Str(s), _) => {
                        self.work(s.len() / 4)?;
                        let mut parts = s.split(|c: char| !c.is_ascii_digit()).filter_map(|p| p.parse::<i64>().ok()).map(|n| n.min(99_999));
                        let mut next = |d: i64| parts.next().unwrap_or(d);
                        let day = days(next(1970), next(1) - 1, next(1));
                        (((day * 24 + next(0)) * 60 + next(0)) * 60_000 + next(0) * 1000) as f64
                    }
                    (_, 1) => given[0],
                    _ => {
                        let at = |i, d| at(i, d).clamp(-1_000_000, 1_000_000);
                        let day = days(at(0, 1970.0), at(1, 0.0), at(2, 1.0));
                        (((day * 24 + at(3, 0.0)) * 60 + at(4, 0.0)) * 60_000 + at(5, 0.0) * 1000 + at(6, 0.0)) as f64
                    }
                }))
            }
            _ => self.throw(&format!("new {what} isn't supported: use plain objects and functions")),
        }
    }

    fn slot(&mut self, t: u32, k: &Value) -> Res<Option<usize>> {
        let len = self.table(t).1.len();
        self.comparing(k, len)?;
        let at = self.table(t).1.iter().position(|(e, _)| Self::same(e, k));
        self.work(at.unwrap_or(len) / 4)?;
        Ok(at)
    }

    fn put(&mut self, t: u32, k: Value, v: Value) -> Res<()> {
        match self.slot(t, &k)? {
            Some(i) => self.table_mut(t)?[i].1 = v,
            None => {
                self.charge(64)?;
                self.table_mut(t)?.push((k, v));
            }
        }
        Ok(())
    }

    fn map(&mut self, items: &[Value], f: &Value) -> Res<Value> {
        let mut out = Vec::with_capacity(items.len());
        for (i, v) in items.iter().enumerate() {
            out.push(self.call(f, vec![v.clone(), Value::Num(i as f64)], None)?);
        }
        self.array(out)
    }

    /// Call a method that isn't one of the object's own functions.
    pub fn method(&mut self, of: &Value, name: &str, args: Vec<Value>) -> Res<Value> {
        self.weigh(Some(of), &args)?;
        let kind = match of {
            Value::Array(_) => "list",
            Value::Str(_) => "text",
            Value::Num(_) => "number",
            Value::Table(_) => "table",
            Value::Date(_) => "date",
            Value::Object(_) => "object",
            Value::Function(_) => "function",
            _ => "other",
        };
        let known = METHODS.iter().any(|(k, names)| *k == kind && names.contains(&name));
        let out = match of {
            Value::Undefined | Value::Null => {
                let what = if matches!(of, Value::Null) { "null" } else { "undefined" };
                return self.throw(&format!("can't call {name} of {what}"));
            }
            _ if !known => None,
            Value::Array(i) => self.list_method(*i, of, name, &args)?,
            Value::Str(s) => self.text_method(&s.clone(), name, &args)?,
            Value::Num(n) => self.number_method(*n, name, &args)?,
            Value::Table(t) => self.table_method(*t, of, name, &args)?,
            Value::Date(t) => date_method(*t, name).map(|r| match r {
                Ok(n) => Value::Num(n),
                Err(s) => Value::Str(s.into()),
            }),
            Value::Object(i) => match name {
                "hasOwnProperty" => {
                    let k = self.text(args.first().unwrap_or(&Value::Undefined))?;
                    Some(Value::Bool(self.prop(*i, &k)?.is_some()))
                }
                _ => None,
            },
            Value::Function(_) if name == "call" => {
                let mut args = args.clone();
                let this = if args.is_empty() { Value::Undefined } else { args.remove(0) };
                return self.call(of, args, Some(this));
            }
            _ => None,
        };
        match (out, name) {
            (Some(v), _) => Ok(v),
            (None, "toString") => Ok(Value::Str(self.text(of)?)),
            _ => {
                let what = match of {
                    Value::Array(_) => "a list",
                    Value::Str(_) => "a text",
                    Value::Num(_) => "a number",
                    _ => "this value",
                };
                self.throw(&format!("{what} has no function {name}"))
            }
        }
    }

    fn list_method(&mut self, i: u32, of: &Value, name: &str, args: &[Value]) -> Res<Option<Value>> {
        let arg = |n: usize| args.get(n).cloned().unwrap_or(Value::Undefined);
        let len = self.list(i).len();
        // These change the list, or need only a part of it.
        match name {
            "push" => {
                self.charge(args.len() * 32)?;
                if len + args.len() > MAX_LIST {
                    return self.stop("that list is too long");
                }
                self.list_mut(i)?.extend_from_slice(args);
                return Ok(Some(Value::Num((len + args.len()) as f64)));
            }
            "pop" => return Ok(Some(self.list_mut(i)?.pop().unwrap_or(Value::Undefined))),
            "at" => {
                let n = self.num(&arg(0))?;
                let n = if n < 0.0 { n + len as f64 } else { n };
                return Ok(Some(if n >= 0.0 { self.list(i).get(n as usize).cloned() } else { None }.unwrap_or(Value::Undefined)));
            }
            "indexOf" | "lastIndexOf" | "includes" => {
                self.work(len / 8)?;
                self.comparing(&arg(0), len)?;
            }
            _ => self.work(len / 8)?,
        }
        match name {
            "shift" => return Ok(Some(if len > 0 { self.list_mut(i)?.remove(0) } else { Value::Undefined })),
            "unshift" => {
                self.charge(args.len() * 32)?;
                if len + args.len() > MAX_LIST {
                    return self.stop("that list is too long");
                }
                self.list_mut(i)?.splice(0..0, args.iter().cloned());
                return Ok(Some(Value::Num((len + args.len()) as f64)));
            }
            "splice" => {
                let start = place(args.first(), len, 0, self)?;
                let count = match args.get(1) {
                    Some(v) => self.num(v)?.clamp(0.0, (len - start) as f64) as usize,
                    None => len - start,
                };
                let new: Vec<Value> = args.iter().skip(2).cloned().collect();
                self.charge(new.len() * 32)?;
                if len + new.len() > MAX_LIST {
                    return self.stop("that list is too long");
                }
                let out = self.list_mut(i)?.splice(start..start + count, new).collect();
                return self.array(out).map(Some);
            }
            "reverse" => {
                self.list_mut(i)?.reverse();
                return Ok(Some(of.clone()));
            }
            "fill" => {
                let (a, b) = (place(args.get(1), len, 0, self)?, place(args.get(2), len, len, self)?);
                if a < b {
                    self.list_mut(i)?[a..b].fill(arg(0));
                }
                return Ok(Some(of.clone()));
            }
            "indexOf" | "includes" => {
                let from = place(args.get(1), len, 0, self)?;
                let at = self.list(i)[from..].iter().position(|v| Self::same(v, &arg(0))).map(|n| n + from);
                return Ok(Some(if name == "includes" { Value::Bool(at.is_some()) } else { found(at) }));
            }
            "lastIndexOf" => {
                let last = match args.get(1) {
                    Some(v) => (place(Some(v), len, len, self)? + 1).min(len),
                    None => len,
                };
                return Ok(Some(found(self.list(i)[..last].iter().rposition(|v| Self::same(v, &arg(0))))));
            }
            _ => {}
        }
        let items = self.copy_list(i)?;
        let f = arg(0);
        let on = |m: &mut Self, n: usize| m.call(&f, vec![items[n].clone(), Value::Num(n as f64), of.clone()], None);
        Ok(Some(match name {
            "slice" => {
                let (a, b) = (place(args.first(), len, 0, self)?, place(args.get(1), len, len, self)?);
                self.array(if a < b { items[a..b].to_vec() } else { vec![] })?
            }
            "concat" => {
                let mut all = items;
                for a in args {
                    match a {
                        Value::Array(_) => all.extend(self.items(a)?),
                        v => all.push(v.clone()),
                    }
                }
                self.array(all)?
            }
            "join" => {
                let sep = if args.is_empty() { ",".into() } else { self.text(&arg(0))? };
                let mut out = Text::default();
                for (n, v) in items.iter().enumerate() {
                    self.work(1)?;
                    if n > 0 {
                        out.add(self, &sep)?;
                    }
                    if !matches!(v, Value::Undefined | Value::Null) {
                        out.write(self, v)?;
                    }
                }
                out.done()
            }
            "map" => self.map(&items, &f)?,
            "forEach" => {
                for n in 0..len {
                    on(self, n)?;
                }
                Value::Undefined
            }
            "filter" => {
                let mut out = vec![];
                for (n, item) in items.iter().enumerate().take(len) {
                    if Self::truthy(&on(self, n)?) {
                        out.push(item.clone());
                    }
                }
                self.array(out)?
            }
            "find" | "findIndex" | "findLast" | "findLastIndex" | "some" | "every" => {
                let last = name.contains("Last");
                let mut hit = None;
                for n in 0..len {
                    let n = if last { len - 1 - n } else { n };
                    if Self::truthy(&on(self, n)?) != (name == "every") {
                        hit = Some(n);
                        break;
                    }
                }
                match name {
                    "some" => Value::Bool(hit.is_some()),
                    "every" => Value::Bool(hit.is_none()),
                    n if n.ends_with("Index") => found(hit),
                    _ => hit.map_or(Value::Undefined, |n| items[n].clone()),
                }
            }
            "reduce" | "reduceRight" => {
                let mut order: Vec<usize> = (0..len).collect();
                if name == "reduceRight" {
                    order.reverse();
                }
                let mut order = order.into_iter();
                let mut sum = match (args.get(1), len) {
                    (Some(v), _) => v.clone(),
                    (None, 0) => return self.throw("can't reduce an empty list without a first value"),
                    _ => items[order.next().unwrap_or(0)].clone(),
                };
                for n in order {
                    sum = self.call(&f, vec![sum, items[n].clone(), Value::Num(n as f64), of.clone()], None)?;
                }
                sum
            }
            "sort" | "toSorted" => {
                let sorted = self.sort(items, &f)?;
                if name == "sort" {
                    *self.list_mut(i)? = sorted;
                    of.clone()
                } else {
                    self.array(sorted)?
                }
            }
            "toReversed" => self.array(items.into_iter().rev().collect())?,
            "flat" | "flatMap" => {
                let items = if name == "flatMap" {
                    let v = self.map(&items, &f)?;
                    self.items(&v)?
                } else {
                    items
                };
                let mut out = vec![];
                for v in items {
                    match v {
                        Value::Array(_) => out.extend(self.items(&v)?),
                        v => out.push(v),
                    }
                    if out.len() > MAX_LIST {
                        return self.stop("that list is too long");
                    }
                }
                self.array(out)?
            }
            "keys" => self.array((0..len).map(|n| Value::Num(n as f64)).collect())?,
            "values" => self.array(items)?,
            "entries" => {
                let all = items.into_iter().enumerate().map(|(n, v)| self.array(vec![Value::Num(n as f64), v]));
                let all = all.collect::<Res<_>>()?;
                self.array(all)?
            }
            _ => return Ok(None),
        }))
    }

    /// Merge sort, since the app's comparison can fail or contradict itself.
    fn sort(&mut self, items: Vec<Value>, f: &Value) -> Res<Vec<Value>> {
        if items.len() < 2 {
            return Ok(items);
        }
        let mut left = items;
        let right = left.split_off(left.len() / 2);
        let (left, right) = (self.sort(left, f)?, self.sort(right, f)?);
        let mut out = Vec::with_capacity(left.len() + right.len());
        let (mut a, mut b) = (left.into_iter().peekable(), right.into_iter().peekable());
        while let (Some(x), Some(y)) = (a.peek(), b.peek()) {
            self.work(1)?;
            let later = if matches!(f, Value::Undefined) {
                let (x, y) = (self.text(x)?, self.text(y)?);
                self.work(x.len().min(y.len()) / 64)?;
                x > y
            } else {
                let order = self.call(f, vec![x.clone(), y.clone()], None)?;
                self.num(&order)? > 0.0
            };
            out.extend(if later { b.next() } else { a.next() });
        }
        out.extend(a);
        out.extend(b);
        Ok(out)
    }

    fn text_method(&mut self, s: &Rc<str>, name: &str, args: &[Value]) -> Res<Option<Value>> {
        let arg = |n: usize| args.get(n).cloned().unwrap_or(Value::Undefined);
        let chars = |s: &str| s.chars().count();
        // Positions count characters. For plain ASCII those are bytes.
        let cut = |s: &str, a: usize, b: usize| -> String {
            if s.is_ascii() { s[a.min(b)..b].into() } else { s.chars().skip(a).take(b.saturating_sub(a)).collect() }
        };
        let position = |b: Option<usize>| found(b.map(|b| chars(&s[..b])));
        let first = if args.is_empty() { "".into() } else { self.text(&arg(0))? };
        let len = chars(s);
        // Each letter is looked up in tables for this.
        if name == "localeCompare" || name.ends_with("Case") {
            self.work((s.len() + first.len()) / 4)?;
        }
        let out: String = match name {
            "slice" => cut(s, place(args.first(), len, 0, self)?, place(args.get(1), len, len, self)?),
            "substring" | "substr" => {
                let mut at = |v: Option<&Value>, d: usize| v.map_or(Ok(d), |v| Ok(self.num(v)?.clamp(0.0, len as f64) as usize));
                let (a, b) = (at(args.first(), 0)?, at(args.get(1), len)?);
                if name == "substr" { cut(s, a, (a + b).min(len)) } else { cut(s, a.min(b), a.max(b)) }
            }
            "charAt" => cut(s, place(args.first(), len, 0, self)?, (place(args.first(), len, 0, self)? + 1).min(len)),
            "at" => {
                let n = place(args.first(), len, 0, self)?;
                return self.get(&Value::Str(s.clone()), &Value::Num(n as f64)).map(Some);
            }
            "charCodeAt" | "codePointAt" => {
                let c = s.chars().nth(place(args.first(), len, 0, self)?);
                return Ok(Some(Value::Num(c.map_or(f64::NAN, |c| c as u32 as f64))));
            }
            "indexOf" | "includes" | "startsWith" | "lastIndexOf" => {
                // Where to begin looking, or for the last one, where it begins at the latest.
                let from = match args.get(1).filter(|v| !matches!(v, Value::Undefined)) {
                    Some(v) => Some((self.num(v)?.max(0.0) as usize).min(len)),
                    None => None,
                };
                let from = from.map(|n| if n == len { s.len() } else { s.char_indices().nth(n).map_or(s.len(), |(b, _)| b) });
                let rest = &s[from.unwrap_or(0)..];
                return Ok(Some(match name {
                    "indexOf" => position(rest.find(&*first).map(|b| b + from.unwrap_or(0))),
                    "includes" => Value::Bool(rest.contains(&*first)),
                    "startsWith" => Value::Bool(rest.starts_with(&*first)),
                    _ => position(s[..s.floor_char_boundary(from.map_or(s.len(), |b| b + first.len()))].rfind(&*first)),
                }));
            }
            "endsWith" => return Ok(Some(Value::Bool(s.ends_with(&*first)))),
            "localeCompare" => return Ok(Some(Value::Num(s.to_lowercase().cmp(&first.to_lowercase()) as i32 as f64))),
            "toUpperCase" | "toLocaleUpperCase" => s.to_uppercase(),
            "toLowerCase" | "toLocaleLowerCase" => s.to_lowercase(),
            "trim" => s.trim().into(),
            "trimStart" => s.trim_start().into(),
            "trimEnd" => s.trim_end().into(),
            "concat" => {
                let mut out = Text::default();
                out.add(self, s)?;
                for a in args {
                    out.write(self, a)?;
                }
                return Ok(Some(out.done()));
            }
            "repeat" => {
                let n = self.num(&arg(0))?.clamp(0.0, MAX_STR as f64 + 1.0) as usize;
                if n * s.len() > MAX_STR {
                    return self.stop("that text is too long");
                }
                self.charge(n * s.len())?;
                s.repeat(n)
            }
            "padStart" | "padEnd" => {
                let want = self.num(&arg(0))?.clamp(0.0, 10_000.0) as usize;
                self.work(want / 16)?;
                let with = if args.len() > 1 { self.text(&arg(1))? } else { " ".into() };
                let pad: String = if with.is_empty() { String::new() } else { with.chars().cycle().take(want.saturating_sub(len)).collect() };
                if name == "padStart" { pad + s } else { s.to_string() + &pad }
            }
            "replace" | "replaceAll" => {
                let with = arg(1);
                let mut out = Text::default();
                let mut rest = &**s;
                while let Some(at) = rest.find(&*first) {
                    self.work(8)?;
                    out.add(self, &rest[..at])?;
                    let new = match &with {
                        Value::Function(_) => self.call(&with, vec![Value::Str(first.clone())], None)?,
                        v => v.clone(),
                    };
                    out.write(self, &new)?;
                    rest = &rest[at + first.len()..];
                    if name == "replace" || first.is_empty() {
                        break;
                    }
                }
                out.add(self, rest)?;
                return Ok(Some(out.done()));
            }
            "split" => {
                // One more than fits in a list says that it doesn't.
                let most = args.get(1).map_or(Ok(usize::MAX), |v| self.num(v).map(|n| n as usize))?.min(MAX_LIST + 1);
                let parts: Vec<&str> = match args.first() {
                    None | Some(Value::Undefined) => [&**s].into_iter().take(most).collect(),
                    _ if first.is_empty() => s.char_indices().map(|(i, c)| &s[i..i + c.len_utf8()]).take(most).collect(),
                    _ => s.split(&*first).take(most).collect(),
                };
                self.work(parts.len())?;
                let parts = parts.into_iter().map(|p| self.string(p)).collect::<Res<_>>()?;
                return self.array(parts).map(Some);
            }
            _ => return Ok(None),
        };
        self.string(&out).map(Some)
    }

    fn number_method(&mut self, n: f64, name: &str, args: &[Value]) -> Res<Option<Value>> {
        let digits = args.first().map_or(Ok(0.0), |v| self.num(v))?;
        let s = match name {
            "toFixed" if n.abs() < 1e21 => {
                let d = digits.clamp(0.0, 20.0) as usize;
                // Round halves away from zero, as people expect of money.
                let scale = libm::pow(10.0, d as f64);
                let nudged = libm::round(n * scale * (1.0 + f64::EPSILON)) / scale;
                format!("{:.d$}", if d < 10 { nudged } else { n })
            }
            "toFixed" => number(n),
            "toString" if (2.0..=36.0).contains(&digits) && digits != 10.0 => {
                let (mut left, mut out) = (libm::trunc(libm::fabs(n)) as u64, vec![]);
                loop {
                    out.push(char::from_digit((left % digits as u64) as u32, digits as u32).unwrap_or('?'));
                    left /= digits as u64;
                    if left == 0 {
                        break;
                    }
                }
                if n < 0.0 {
                    out.push('-');
                }
                out.iter().rev().collect()
            }
            "toLocaleString" => {
                let whole = number(libm::trunc(libm::fabs(n)));
                let part = libm::round((libm::fabs(n) - libm::trunc(libm::fabs(n))) * 1000.0) as u32;
                let mut out = String::from(if n < 0.0 { "-" } else { "" });
                for (i, c) in whole.chars().enumerate() {
                    if i > 0 && (whole.len() - i) % 3 == 0 && whole.is_ascii() && !whole.contains('e') {
                        out.push(',');
                    }
                    out.push(c);
                }
                if part > 0 && part < 1000 {
                    out.push_str(format!(".{part:03}").trim_end_matches('0'));
                }
                out
            }
            _ => return Ok(None),
        };
        self.string(&s).map(Some)
    }

    fn table_method(&mut self, t: u32, of: &Value, name: &str, args: &[Value]) -> Res<Option<Value>> {
        let arg = |n: usize| args.get(n).cloned().unwrap_or(Value::Undefined);
        Ok(Some(match name {
            "add" => {
                self.put(t, arg(0), Value::Undefined)?;
                of.clone()
            }
            "set" => {
                self.put(t, arg(0), arg(1))?;
                of.clone()
            }
            "has" => Value::Bool(self.slot(t, &arg(0))?.is_some()),
            "get" => match self.slot(t, &arg(0))? {
                Some(i) => self.table(t).1[i].1.clone(),
                None => Value::Undefined,
            },
            "delete" => {
                let at = self.slot(t, &arg(0))?;
                if let Some(i) = at {
                    // This moves the ones after it.
                    let len = self.table(t).1.len();
                    self.work((len - i) / 8)?;
                    self.table_mut(t)?.remove(i);
                }
                Value::Bool(at.is_some())
            }
            "clear" => {
                self.table_mut(t)?.clear();
                Value::Undefined
            }
            "forEach" => {
                let (set, entries) = self.copy_table(t)?;
                for (k, v) in entries {
                    let v = if set { k.clone() } else { v };
                    self.call(&arg(0), vec![v, k], None)?;
                }
                Value::Undefined
            }
            "keys" | "values" | "entries" => {
                let (set, entries) = self.copy_table(t)?;
                let out = match name {
                    "entries" => entries.into_iter().map(|(k, v)| self.array(vec![k.clone(), if set { k } else { v }])).collect::<Res<_>>()?,
                    "values" if !set => entries.into_iter().map(|(_, v)| v).collect(),
                    _ => entries.into_iter().map(|(k, _)| k).collect(),
                };
                self.array(out)?
            }
            _ => return Ok(None),
        }))
    }

    // Data in and out.

    pub fn value_of(&mut self, j: &Json) -> Res<Value> {
        self.work(1)?;
        Ok(match j {
            Json::Null => Value::Null,
            Json::Bool(b) => Value::Bool(*b),
            Json::Number(n) => Value::Num(n.as_f64().unwrap_or(f64::NAN)),
            Json::String(s) => self.string(s)?,
            Json::Array(a) => {
                let a = a.iter().map(|v| self.value_of(v)).collect::<Res<_>>()?;
                self.array(a)?
            }
            Json::Object(o) => {
                let mut props = Vec::with_capacity(o.len());
                for (k, v) in o {
                    self.charge(k.len())?;
                    props.push((k.as_str().into(), self.value_of(v)?));
                }
                self.object(props)?
            }
        })
    }

    /// Data for someone outside of the code, and the only way out. It's copied and
    /// written as text a few more times there, so both sizes have a limit.
    pub fn leaving(&mut self, v: &Value, (room, long): crate::Limit, actions: Option<&mut Vec<Value>>) -> Res<Json> {
        let before = self.held();
        let out = self.json_of(v, 0, actions)?;
        let length = crate::length(&out, long);
        // Some letters are written as six, one by one.
        self.work(length.unwrap_or(long) / 64)?;
        if self.held() - before > room || length.is_none() {
            return self.stop("this is too large to give to the system or another app");
        }
        Ok(out)
    }

    /// Plain data. Functions are collected into `actions` if there is such a
    /// list, and are an error if not.
    fn json_of(&mut self, v: &Value, depth: u32, mut actions: Option<&mut Vec<Value>>) -> Res<Json> {
        // What will be shown is gone over a few more times, see `show`.
        self.work(if actions.is_some() { 10 } else { 1 })?;
        if depth > 40 {
            return self.throw("this is nested too deeply, or contains itself");
        }
        Ok(match v {
            Value::Undefined | Value::Null => Json::Null,
            Value::Bool(b) => Json::Bool(*b),
            // Whole numbers without a fraction, so that they fit whole-number fields.
            Value::Num(n) if libm::trunc(*n) == *n && n.abs() < 9e15 => Json::from(*n as i64),
            Value::Num(n) => Json::from(*n),
            Value::Date(t) => Json::String(iso(*t)),
            Value::Str(s) => {
                self.charge(s.len())?;
                Json::String(s.to_string())
            }
            Value::Array(i) => {
                let items = self.copy_list(*i)?;
                self.hold(items.len() * VALUE)?;
                let mut out = Vec::with_capacity(items.len());
                for v in &items {
                    out.push(self.json_of(v, depth + 1, actions.as_deref_mut())?);
                }
                Json::Array(out)
            }
            Value::Object(i) => {
                let props = self.copy_props(*i)?;
                let mut out = Fields::default();
                for (k, v) in &props {
                    if !matches!(v, Value::Undefined) {
                        let v = self.json_of(v, depth + 1, actions.as_deref_mut())?;
                        out.put(self, k, v)?;
                    }
                }
                let mut out = out.done();
                // Its number says nothing about what it does, and is another one's in the next view.
                if out.get("action").is_some_and(|a| a["do"] == crate::CALL) && out.get("key").is_some_and(Json::is_string) {
                    let key = out.remove("key");
                    out.get_or_add("action")["key"] = key.unwrap_or_default();
                }
                Json::Object(out)
            }
            Value::Function(_) | Value::Native(_) => match actions {
                Some(list) => {
                    list.push(v.clone());
                    let mut out = Fields::default();
                    out.put(self, "do", crate::CALL.into())?;
                    out.put(self, "n", (list.len() - 1).into())?;
                    Json::Object(out.done())
                }
                None => return self.throw("only plain data can be used here, not a function"),
            },
            Value::Table(_) => return self.throw("only plain data can be used here, not a Set or Map"),
        })
    }

    fn stringify(&mut self, v: &Value, out: &mut Text, indent: usize, depth: usize) -> Res<()> {
        self.work(2)?;
        if depth > 40 {
            return self.throw("this is nested too deeply, or contains itself");
        }
        let line = |m: &mut Self, out: &mut Text, depth: usize| match indent {
            0 => Ok(()),
            _ => out.add(m, &format!("\n{}", " ".repeat(indent * depth))),
        };
        // Quoting reads every letter.
        let quoted = |m: &mut Self, out: &mut Text, s: &str| {
            m.work(s.len() / 16)?;
            out.add(m, &Json::String(s.to_string()).to_string())
        };
        match v {
            Value::Array(i) => {
                out.add(self, "[")?;
                let items = self.copy_list(*i)?;
                for (n, v) in items.iter().enumerate() {
                    if n > 0 {
                        out.add(self, ",")?;
                    }
                    line(self, out, depth + 1)?;
                    self.stringify(v, out, indent, depth + 1)?;
                }
                if !items.is_empty() {
                    line(self, out, depth)?;
                }
                out.add(self, "]")?;
            }
            Value::Object(i) => {
                out.add(self, "{")?;
                let props = self.copy_props(*i)?;
                let mut any = false;
                for (k, v) in &props {
                    if matches!(v, Value::Undefined | Value::Function(_)) {
                        continue;
                    }
                    if core::mem::replace(&mut any, true) {
                        out.add(self, ",")?;
                    }
                    line(self, out, depth + 1)?;
                    quoted(self, out, k)?;
                    out.add(self, ":")?;
                    if indent > 0 {
                        out.add(self, " ")?;
                    }
                    self.stringify(v, out, indent, depth + 1)?;
                }
                if any {
                    line(self, out, depth)?;
                }
                out.add(self, "}")?;
            }
            Value::Num(n) if n.is_finite() => out.add(self, &number(*n))?,
            Value::Bool(_) => out.write(self, v)?,
            Value::Str(s) => quoted(self, out, s)?,
            Value::Date(t) => out.add(self, &format!("\"{}\"", iso(*t)))?,
            Value::Table(_) => out.add(self, "{}")?,
            _ => out.add(self, "null")?,
        }
        Ok(())
    }
}

fn date_method(t: f64, name: &str) -> Option<Result<f64, String>> {
    let ms = millis(t);
    let (day, s) = (ms.div_euclid(86_400_000), ms.rem_euclid(86_400_000));
    let (y, m, d) = civil(day);
    // Without a time zone, everything is UTC.
    Some(Ok(match name.strip_prefix("getUTC").or(name.strip_prefix("get")) {
        Some("Time") => t,
        Some("FullYear") => y as f64,
        Some("Month") => m as f64,
        Some("Date") => d as f64,
        Some("Day") => (day + 4).rem_euclid(7) as f64,
        Some("Hours") => (s / 3_600_000) as f64,
        Some("Minutes") => (s / 60_000 % 60) as f64,
        Some("Seconds") => (s / 1000 % 60) as f64,
        Some("Milliseconds") => (s % 1000) as f64,
        Some("TimezoneOffset") => 0.0,
        _ => {
            let whole = iso(t);
            return match name {
                "toISOString" | "toJSON" => Some(Err(whole)),
                "toLocaleDateString" | "toDateString" => Some(Err(whole[..whole.len() - 14].into())),
                "toLocaleTimeString" | "toTimeString" => Some(Err(whole[whole.len() - 13..whole.len() - 5].into())),
                "toLocaleString" | "toString" => Some(Err(whole[..whole.len() - 5].replace('T', " "))),
                "valueOf" => Some(Ok(t)),
                _ => None,
            };
        }
    }))
}

/// Reads JSON straight into values of an app, so that each is counted before the next is
/// read. A few bytes of it can take a hundred times as many in memory.
struct Read<'m, 'h> {
    to: &'m mut Machine<'h>,
    /// The limit that was met.
    over: Option<Error>,
}

impl Read<'_, '_> {
    fn within<T>(&mut self, r: Res<T>) -> fos_json::Result<T> {
        r.map_err(|e| {
            self.over = Some(e);
            fos_json::Error::new("too much")
        })
    }

    fn value(&mut self, from: &mut fos_json::Text) -> fos_json::Result<Value> {
        let opened = from.open()?;
        // Each takes a step, however small it is, so there are never more than a run may take.
        let made = match opened {
            Opened::Other(v) => self.to.value_of(&v),
            Opened::List(mut from) => {
                let mut out = Vec::new();
                while let Some(v) = from.next()? {
                    out.push(self.value(v)?);
                }
                self.to.array(out)
            }
            Opened::Object(mut from) => {
                let mut props: Vec<(Rc<str>, Value)> = Vec::new();
                // Of a name that is there twice, the last one counts.
                let mut places = BTreeMap::new();
                while let Some(name) = from.key()? {
                    let counted = self.to.charge(100 + name.len());
                    self.within(counted)?;
                    let v = self.value(from.value())?;
                    let name: Rc<str> = name.as_ref().into();
                    match places.get(&name) {
                        Some(at) => {
                            let at: usize = *at;
                            props[at].1 = v;
                        }
                        None => {
                            places.insert(name.clone(), props.len());
                            props.push((name, v));
                        }
                    }
                }
                self.to.object(props)
            }
        };
        self.within(made)
    }
}

/// What data takes to keep: as text on the disk, or a part of what it takes in memory if
/// that is more. Otherwise many tiny values could fill the memory long before the disk.
pub fn size(data: &Json) -> usize {
    fn memory(v: &Json) -> usize {
        VALUE + match v {
            Json::Array(a) => a.iter().map(memory).sum(),
            Json::Object(o) => OBJECT + o.values().map(|v| ENTRY + memory(v)).sum::<usize>(),
            _ => 0,
        }
    }
    crate::length(data, usize::MAX).unwrap_or(usize::MAX).max(memory(data) / 16)
}
