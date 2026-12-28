//! Writes the code that reads and writes a type as JSON, for `json`.
//!
//! It knows structs with named fields, and enums. An enum is `"name"` or
//! `{"name": what is in it}`, unless it has a `tag`. `#[json(...)]` can say:
//!
//! - of a type: `rename_all` ("lowercase" or "snake_case"), `tag` (the key among an
//!   enum's fields that says which one it is), `default` (what is missing is as in
//!   `Default`), `deny_unknown_fields`, and `first` (a function that changes the
//!   `Value` before it's read, for older and shorter forms)
//! - of a variant: `rename`, and `alias` for each other name it can be read by
//! - of a field: also `default`, on its own or with a function that makes it,
//!   `skip`, `skip_serializing_if` (a function), `deserialize_with` (a function that
//!   takes any `Source`), `flatten` (its fields are among these) and `skip_serializing`
//!
//! Owns: the code that a type gets, and the words in `#[json(...)]`.
//! Never: reads or writes JSON itself, except for the quotes around a name, which can only be one that needs no escapes.
//! Instead: the code calls what is in `json`.
//! Distrusts: nothing. It only ever sees our own source, while that is built.
use proc_macro::{Delimiter, TokenStream, TokenTree};
use std::{collections::BTreeMap, fmt::Write, iter::Peekable};

type Tokens = Peekable<proc_macro::token_stream::IntoIter>;
type Res<T> = Result<T, String>;

/// What `#[json(...)]` says, with every word that was used so far taken out.
#[derive(Default)]
struct Attrs(BTreeMap<String, Vec<String>>);
impl Attrs {
    fn flag(&mut self, word: &str) -> bool {
        self.0.remove(word).is_some()
    }
    fn all(&mut self, word: &str) -> Vec<String> {
        self.0.remove(word).unwrap_or_default()
    }
    fn one(&mut self, word: &str) -> Option<String> {
        self.all(word).pop()
    }
    fn done(self, of: &str) -> Res<()> {
        match self.0.keys().next() {
            Some(word) => Err(format!("`{word}` means nothing for {of}")),
            None => Ok(()),
        }
    }
}

struct Field {
    ident: String,
    ty: String,
    name: String,
    aliases: Vec<String>,
    /// What makes it if it's missing.
    default: Option<String>,
    skip: bool,
    skip_if: Option<String>,
    silent: bool,
    flat: bool,
    with: Option<String>,
}

enum Body {
    Unit,
    /// How many are in it, and the type of the first.
    Tuple(usize, String),
    Fields(Vec<Field>),
}

struct Variant {
    ident: String,
    name: String,
    aliases: Vec<String>,
    body: Body,
}

enum Kind {
    Struct(Vec<Field>),
    Enum(Vec<Variant>),
}

struct Type {
    ident: String,
    tag: Option<String>,
    default: bool,
    strict: bool,
    first: Option<String>,
    kind: Kind,
}

// Reading the type.

fn unquote(s: &str) -> Res<String> {
    let inside = s.strip_prefix('"').and_then(|s| s.strip_suffix('"')).filter(|inside| format!("{inside:?}") == s);
    inside.map(String::from).ok_or(format!("{s} should be a text that needs no escapes"))
}

/// Everything before the next item: attributes and visibility.
fn attrs(t: &mut Tokens) -> Res<Attrs> {
    let mut out = Attrs::default();
    loop {
        match t.peek() {
            Some(TokenTree::Punct(p)) if p.as_char() == '#' => {
                t.next();
                let Some(TokenTree::Group(g)) = t.next() else { return Err("an attribute has no brackets".into()) };
                let mut inside = g.stream().into_iter();
                if inside.next().is_none_or(|i| i.to_string() != "json") {
                    continue;
                }
                let Some(TokenTree::Group(g)) = inside.next() else { return Err("write #[json(...)]".into()) };
                let mut words = g.stream().into_iter().peekable();
                while let Some(word) = words.next() {
                    let mut value = String::new();
                    match words.next() {
                        Some(TokenTree::Punct(p)) if p.as_char() == '=' => {
                            value = unquote(&words.next().map(|v| v.to_string()).unwrap_or_default())?;
                            words.next();
                        }
                        Some(TokenTree::Punct(p)) if p.as_char() == ',' => {}
                        None => {}
                        Some(other) => return Err(format!("{other} makes no sense after {word}")),
                    }
                    out.0.entry(word.to_string()).or_default().push(value);
                }
            }
            Some(TokenTree::Ident(i)) if i.to_string() == "pub" => {
                t.next();
                if let Some(TokenTree::Group(g)) = t.peek() {
                    if g.delimiter() == Delimiter::Parenthesis {
                        t.next();
                    }
                }
            }
            _ => return Ok(out),
        }
    }
}

/// A type, up to the comma after it.
fn ty(t: &mut Tokens) -> String {
    let mut out = TokenStream::new();
    let (mut open, mut dash) = (0, false);
    for token in t.by_ref() {
        if let TokenTree::Punct(p) = &token {
            match p.as_char() {
                ',' if open == 0 => break,
                '<' => open += 1,
                '>' if !dash => open -= 1,
                _ => {}
            }
            dash = p.as_char() == '-';
        }
        out.extend([token]);
    }
    out.to_string()
}

fn fields(s: TokenStream) -> Res<Vec<Field>> {
    let mut t = s.into_iter().peekable();
    let mut out: Vec<Field> = vec![];
    loop {
        let mut a = attrs(&mut t)?;
        let Some(ident) = t.next() else { return Ok(out) };
        let ident = ident.to_string();
        t.next(); // the colon
        let f = Field {
            name: a.one("rename").unwrap_or(ident.trim_start_matches("r#").into()),
            aliases: a.all("alias"),
            default: a.one("default").map(|f| if f.is_empty() { "::core::default::Default::default".into() } else { f }),
            skip: a.flag("skip"),
            skip_if: a.one("skip_serializing_if"),
            silent: a.flag("skip_serializing"),
            flat: a.flag("flatten"),
            with: a.one("deserialize_with"),
            ty: ty(&mut t),
            ident,
        };
        a.done(&format!("the field {}", f.ident))?;
        out.push(f);
    }
}

fn variants(s: TokenStream, rename: impl Fn(&str) -> String) -> Res<Vec<Variant>> {
    let mut t = s.into_iter().peekable();
    let mut out = vec![];
    loop {
        let mut a = attrs(&mut t)?;
        let Some(ident) = t.next() else { return Ok(out) };
        let ident = ident.to_string();
        let mut body = Body::Unit;
        if let Some(TokenTree::Group(g)) = t.peek() {
            body = if g.delimiter() == Delimiter::Brace {
                Body::Fields(fields(g.stream())?)
            } else {
                let mut types = g.stream().into_iter().peekable();
                let mut all = vec![];
                while types.peek().is_some() {
                    attrs(&mut types)?;
                    all.push(ty(&mut types));
                }
                Body::Tuple(all.len(), if all.len() == 1 { all.remove(0) } else { format!("({})", all.join(",")) })
            };
            t.next();
        }
        if t.next().is_some_and(|c| c.to_string() != ",") {
            return Err(format!("{ident} can't have a number"));
        }
        out.push(Variant { name: a.one("rename").unwrap_or_else(|| rename(&ident)), aliases: a.all("alias"), body, ident: ident.clone() });
        a.done(&format!("the variant {ident}"))?;
    }
}

fn parse(s: TokenStream) -> Res<Type> {
    let mut t = s.into_iter().peekable();
    let mut a = attrs(&mut t)?;
    let what = t.next().map(|w| w.to_string()).unwrap_or_default();
    let ident = t.next().map(|w| w.to_string()).unwrap_or_default();
    let body = match t.next() {
        Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Brace => g.stream(),
        _ => return Err(format!("{ident} has to be a struct with named fields, or an enum, and without generics")),
    };
    let rename: fn(&str) -> String = match a.one("rename_all").as_deref() {
        None => |s| s.into(),
        Some("lowercase") => str::to_lowercase,
        Some("snake_case") => |s| {
            let words = s.char_indices().flat_map(|(i, c)| (i > 0 && c.is_uppercase()).then_some('_').into_iter().chain([c.to_ascii_lowercase()]));
            words.collect()
        },
        Some(other) => return Err(format!("rename_all can't be {other}")),
    };
    let kind = if what == "struct" { Kind::Struct(fields(body)?) } else { Kind::Enum(variants(body, rename)?) };
    let out = Type { tag: a.one("tag"), default: a.flag("default"), strict: a.flag("deny_unknown_fields"), first: a.one("first"), ident, kind };
    a.done(&out.ident)?;
    Ok(out)
}

// Writing the code. All paths are whole, so that nothing around it matters.

const J: &str = "::fos_json";
const SOME: &str = "::core::option::Option::Some";
const NONE: &str = "::core::option::Option::None";
const OK: &str = "::core::result::Result::Ok";
const ERR: &str = "::core::result::Result::Err";

/// How a list of names looks as a pattern.
fn pattern(name: &str, aliases: &[String]) -> String {
    [name].into_iter().chain(aliases.iter().map(String::as_str)).map(|n| format!("{n:?}")).collect::<Vec<_>>().join(" | ")
}

/// The code to read some fields, which are kept in a tuple until they are all there.
struct Reading {
    /// The type of that tuple.
    partial: String,
    /// It, with nothing in it. Needs `from`.
    start: String,
    /// Whether the value of `key` in `o` was put into `p`.
    take: String,
    /// `p` as fields of a struct.
    done: String,
}

fn reading(all: &[Field], base: bool, strict: bool) -> Reading {
    let (mut partial, mut start, mut take, mut done, mut flat) = (String::new(), String::new(), String::new(), String::new(), String::new());
    let mut names = vec![];
    for (n, f) in all.iter().filter(|f| !f.skip).enumerate() {
        let Field { ident, ty, name, .. } = f;
        if f.flat {
            let as_fields = format!("<{ty} as {J}::FromFields>");
            write!(partial, "{as_fields}::Partial,").unwrap();
            write!(start, "{as_fields}::start(from)?,").unwrap();
            write!(flat, "{as_fields}::take(&mut p.{n}, key, o)? || ").unwrap();
            write!(done, "{ident}: {as_fields}::done(p.{n})?,").unwrap();
            continue;
        }
        names.push(name.as_str());
        write!(partial, "::core::option::Option<{ty}>,").unwrap();
        write!(start, "{NONE},").unwrap();
        let read = match &f.with {
            Some(with) => format!("{{ {J}::once(p.{n}.is_none(), {name:?})?; p.{n} = {SOME}({with}({J}::Object::value(o))?); true }}"),
            None => format!("{J}::set(&mut p.{n}, {name:?}, {J}::Object::value(o))?"),
        };
        write!(take, "{} => {read},", pattern(name, &f.aliases)).unwrap();
        let missing = match &f.default {
            Some(default) => format!("{default}()"),
            None if base => format!("base.{ident}"),
            None => format!("<{ty} as {J}::FromJson>::missing({name:?})?"),
        };
        write!(done, "{ident}: match p.{n} {{ {SOME}(v) => v, {NONE} => {missing} }},").unwrap();
    }
    for Field { ident, .. } in all.iter().filter(|f| f.skip) {
        let value = if base { format!("base.{ident}") } else { "::core::default::Default::default()".into() };
        write!(done, "{ident}: {value},").unwrap();
    }
    let other = if strict { format!("return {ERR}({J}::unknown_field(key, &{names:?}))") } else { format!("{flat}false") };
    Reading { partial: format!("({partial})"), start: format!("({start})"), take: format!("match key {{ {take} _ => {other} }}"), done }
}

/// The names of the variants, for an error.
fn names(all: &[Variant]) -> String {
    format!("&{:?}", all.iter().map(|v| v.name.as_str()).collect::<Vec<_>>())
}

const TAKE: &str = "fn take<O: ::fos_json::Object>(p: &mut Self::Partial, key: &str, o: &mut O) -> ::fos_json::Result<bool>";
const START: &str = "fn start<S: ::fos_json::Source>(from: &S) -> ::fos_json::Result<Self::Partial>";
const DONE: &str = "fn done(p: Self::Partial) -> ::fos_json::Result<Self>";

fn from_struct(t: &Type, all: &[Field]) -> String {
    let r = reading(all, t.default, t.strict);
    let base = if t.default { "let base: Self = ::core::default::Default::default();" } else { "" };
    format!(
        "impl {J}::FromFields for {name} {{
            type Partial = {partial};
            {START} {{ let _ = from; {OK}({start}) }}
            {TAKE} {{ {OK}({take}) }}
            {DONE} {{ {base} {OK}({name} {{ {done} }}) }}
        }}",
        name = t.ident, partial = r.partial, start = r.start, take = r.take, done = r.done
    )
}

/// An enum that has its name among its fields.
fn from_tagged(t: &Type, tag: &str, all: &[Variant]) -> Res<String> {
    let (mut partial, mut start, mut take, mut done) = (String::new(), String::new(), String::new(), String::new());
    for Variant { ident, name, aliases, body } in all {
        let named = pattern(name, aliases);
        match body {
            Body::Unit => {
                write!(partial, "{ident},").unwrap();
                write!(start, "{named} => Partial::{ident},").unwrap();
                write!(take, "Partial::{ident} => false,").unwrap();
                write!(done, "Partial::{ident} => {}::{ident},", t.ident).unwrap();
            }
            Body::Tuple(1, ty) => {
                let inner = format!("<{ty} as {J}::FromFields>");
                write!(partial, "{ident}({inner}::Partial),").unwrap();
                write!(start, "{named} => Partial::{ident}({inner}::start(from)?),").unwrap();
                write!(take, "Partial::{ident}(p) => {inner}::take(p, key, o)?,").unwrap();
                write!(done, "Partial::{ident}(p) => {}::{ident}({inner}::done(p)?),", t.ident).unwrap();
            }
            Body::Tuple(..) => return Err(format!("{ident} has no names for what is in it, so it can't be next to a tag")),
            Body::Fields(all) => {
                let r = reading(all, false, t.strict);
                write!(partial, "{ident}({}),", r.partial).unwrap();
                write!(start, "{named} => Partial::{ident}({}),", r.start).unwrap();
                write!(take, "Partial::{ident}(p) => {},", r.take).unwrap();
                write!(done, "Partial::{ident}(p) => {}::{ident} {{ {} }},", t.ident, r.done).unwrap();
            }
        }
    }
    Ok(format!(
        "#[allow(clippy::large_enum_variant, private_interfaces, reason = \"it is gone as soon as all fields are there\")]
        pub enum Partial {{ {partial} }}
        impl {J}::FromFields for {name} {{
            /// Whether the tag was passed, and the rest.
            type Partial = (bool, Partial);
            {START} {{
                let {SOME}(tag) = {J}::Source::tag(from, {tag:?})? else {{
                    return {ERR}({J}::Error::new({:?}));
                }};
                {OK}((false, match &*tag {{ {start} other => return {ERR}({J}::unknown_variant(other, {names})) }}))
            }}
            {TAKE} {{
                if key == {tag:?} {{
                    {J}::once(!p.0, key)?;
                    p.0 = true;
                    {J}::Source::skip({J}::Object::value(o))?;
                    return {OK}(true);
                }}
                {OK}(match &mut p.1 {{ {take} }})
            }}
            {DONE} {{ {OK}(match p.1 {{ {done} }}) }}
        }}",
        format!("missing field `{tag}`"), name = t.ident, names = names(all)
    ))
}

/// An enum that is a name, or a name with what is in it.
fn from_named(t: &Type, all: &[Variant]) -> String {
    let (mut alone, mut with) = (String::new(), String::new());
    for Variant { ident, name, aliases, body } in all {
        let (named, it) = (pattern(name, aliases), format!("{}::{ident}", t.ident));
        match body {
            Body::Unit => {
                write!(alone, "{named} => {OK}({it}),").unwrap();
                write!(with, "{named} => {{ if {J}::Source::or_null(v)?.is_some() {{ return {ERR}({J}::Error::new({:?})); }} {it} }}", format!("`{name}` has nothing in it")).unwrap();
            }
            Body::Tuple(n, ty) => {
                let parts = if *n == 1 { "v".into() } else { (0..*n).map(|i| format!("v.{i}")).collect::<Vec<_>>().join(",") };
                write!(with, "{named} => {{ let v = <{ty} as {J}::FromJson>::read(v)?; {it}({parts}) }}").unwrap();
            }
            Body::Fields(all) => {
                let r = reading(all, false, t.strict);
                write!(
                    with,
                    "{named} => {{
                        let from = &v;
                        let _ = from;
                        let mut p: {} = {};
                        let mut fields = {J}::Source::object(v, {:?})?;
                        let o = &mut fields;
                        while let {SOME}(key) = {J}::Object::key(o)? {{
                            let key: &str = ::core::convert::AsRef::as_ref(&key);
                            if !{{ {} }} {{ {J}::Source::skip({J}::Object::value(o))?; }}
                        }}
                        {it} {{ {} }}
                    }}",
                    r.partial, r.start, format!("struct variant {it}"), r.take, r.done
                )
                .unwrap();
            }
        }
    }
    let names = names(all);
    format!(
        "if {J}::Source::is_text(&from) {{
            let name = {J}::Source::text(from, \"\")?;
            return match ::core::convert::AsRef::as_ref(&name) {{
                {alone}
                other => {ERR}({J}::unknown_variant(other, {names})),
            }};
        }}
        let mut all = {J}::Source::object(from, \"string or map\")?;
        let {SOME}(name) = {J}::Object::key(&mut all)? else {{ return {ERR}({J}::Error::new(\"expected the name of a variant\")) }};
        let v = {J}::Object::value(&mut all);
        let out = match ::core::convert::AsRef::as_ref(&name) {{
            {with}
            other => return {ERR}({J}::unknown_variant(other, {names})),
        }};
        if {J}::Object::key(&mut all)?.is_some() {{
            return {ERR}({J}::Error::new(\"expected only one variant\"));
        }}
        {OK}(out)"
    )
}

fn from_json(t: &Type) -> Res<String> {
    let (fields, read) = match (&t.kind, &t.tag) {
        (Kind::Struct(all), _) => (from_struct(t, all), None),
        (Kind::Enum(all), Some(tag)) => (from_tagged(t, tag, all)?, None),
        (Kind::Enum(all), None) => (String::new(), Some(from_named(t, all))),
    };
    let read = read.unwrap_or(format!("{J}::read_fields(from, {:?})", format!("struct {}", t.ident)));
    let first = t.first.as_ref().map_or(String::new(), |f| format!("let from = {f}({J}::Source::value(from)?);"));
    Ok(format!(
        "{fields}
        impl {J}::FromJson for {} {{
            fn read<S: {J}::Source>(from: S) -> {J}::Result<Self> {{ {first} {read} }}
        }}",
        t.ident
    ))
}

/// Code that adds one to `o`. A name has no quotes in it, so how it's written is known.
fn add(o: &str, name: &str, value: &str) -> String {
    format!("{J}::ObjectOut::add_known({o}, {name:?}, {:?}, {value});", format!("{name:?}:"))
}

/// Code that adds each field to `o`. `of` goes before its name to get at it.
fn writing(all: &[Field], of: &str) -> String {
    let mut out = String::new();
    for f in all.iter().filter(|f| !f.skip && !f.silent) {
        let it = format!("{of}{}", f.ident);
        let add = if f.flat { format!("{J}::ToFields::fields({it}, o);") } else { add("o", &f.name, &it) };
        match &f.skip_if {
            Some(skip) => write!(out, "if !{skip}({it}) {{ {add} }}").unwrap(),
            None => out += &add,
        }
    }
    out
}

/// A pattern for the fields that `writing` needs.
fn fields_of(all: &[Field]) -> String {
    all.iter().filter(|f| !f.skip && !f.silent).map(|f| format!("{},", f.ident)).collect::<String>() + ".."
}

fn to_json(t: &Type) -> Res<String> {
    let fields = match (&t.kind, &t.tag) {
        (Kind::Struct(all), _) => writing(all, "&self."),
        (Kind::Enum(all), Some(tag)) => {
            let arms = all.iter().map(|Variant { ident, name, body, .. }| {
                let tag = add("o", tag, &format!("{name:?}"));
                match body {
                    Body::Fields(all) => format!("Self::{ident} {{ {} }} => {{ {tag} {} }}", fields_of(all), writing(all, "")),
                    Body::Tuple(..) => format!("Self::{ident}(v) => {{ {tag} {J}::ToFields::fields(v, o); }}"),
                    Body::Unit => format!("Self::{ident} => {{ {tag} }}"),
                }
            });
            format!("match self {{ {} }}", arms.collect::<String>())
        }
        (Kind::Enum(all), None) => {
            let arms = all.iter().map(|Variant { ident, name, body, .. }| {
                let outer = |add: String| format!("{{ let mut all = {J}::Sink::object(to); {add} {J}::ObjectOut::end(all) }}");
                match body {
                    Body::Unit => format!("Self::{ident} => {J}::Sink::text(to, {name:?}),"),
                    Body::Tuple(n, _) => {
                        let parts = (0..*n).map(|i| format!("v{i},")).collect::<String>();
                        let v = if *n == 1 { "v0".into() } else { format!("&({parts})") };
                        format!("Self::{ident}({parts}) => {}", outer(add("&mut all", name, &v)))
                    }
                    Body::Fields(fields) => {
                        // What is in it is one value too, so it needs a type of its own.
                        let types: String = fields.iter().filter(|f| !f.skip && !f.silent).map(|f| format!("{}: &'a {},", f.ident, f.ty)).collect();
                        let some = fields_of(fields);
                        format!(
                            "Self::{ident} {{ {some} }} => {{
                                struct Inner<'a> {{ {types} }}
                                impl {J}::ToJson for Inner<'_> {{
                                    fn write<S: {J}::Sink>(&self, to: S) -> S::Done {{
                                        let mut fields = {J}::Sink::object(to);
                                        let o = &mut fields;
                                        {}
                                        {J}::ObjectOut::end(fields)
                                    }}
                                }}
                                {}
                            }}",
                            writing(fields, "self."),
                            outer(add("&mut all", name, &format!("&Inner {{ {} }}", some.trim_end_matches(".."))))
                        )
                    }
                }
            });
            return Ok(format!(
                "impl {J}::ToJson for {} {{
                    fn write<S: {J}::Sink>(&self, to: S) -> S::Done {{ match self {{ {} }} }}
                }}",
                t.ident,
                arms.collect::<String>()
            ));
        }
    };
    Ok(format!(
        "impl {J}::ToFields for {name} {{
            fn fields<O: {J}::ObjectOut>(&self, o: &mut O) {{ {fields} }}
        }}
        impl {J}::ToJson for {name} {{
            fn write<S: {J}::Sink>(&self, to: S) -> S::Done {{
                let mut o = {J}::Sink::object(to);
                {J}::ToFields::fields(self, &mut o);
                {J}::ObjectOut::end(o)
            }}
        }}",
        name = t.ident
    ))
}

fn derive(s: TokenStream, make: fn(&Type) -> Res<String>) -> TokenStream {
    let code = match parse(s).and_then(|t| make(&t)) {
        Ok(code) => format!("const _: () = {{ {code} }};"),
        Err(why) => format!("::core::compile_error!({why:?});"),
    };
    code.parse().unwrap_or_else(|e| panic!("{e}: {code}"))
}

#[proc_macro_derive(FromJson, attributes(json))]
pub fn derive_from(s: TokenStream) -> TokenStream {
    derive(s, from_json)
}
#[proc_macro_derive(ToJson, attributes(json))]
pub fn derive_to(s: TokenStream) -> TokenStream {
    derive(s, to_json)
}

#[test]
fn a_name_needs_no_escapes() {
    assert_eq!(unquote("\"at once é\"").unwrap(), "at once é");
    for bad in ["plain", r#""a\"b""#, r#""a\\b""#, r#""a\nb""#, "\"a\u{1}b\"", "\"a\nb\""] {
        assert!(unquote(bad).is_err(), "{bad}");
    }
}
