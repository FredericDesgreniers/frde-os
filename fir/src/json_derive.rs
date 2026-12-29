//! Writes the code that reads and writes a type as JSON, for `json`.
//!
//! It knows structs and enums, also generic ones. A struct is an object, one without
//! names is a list, and one with a single thing in it is just that. An enum is `"name"`
//! or `{"name": what is in it}`. `#[json(...)]` can say:
//!
//! - of a type: `rename_all` (as in "snake_case", "camelCase" or "kebab-case"), `default`
//!   (what is missing is as in `Default`), `deny_unknown_fields`, and `first` (a function
//!   that changes the `Value` before it's read, for older and shorter forms)
//! - of an enum: `tag` (the key among its fields that says which one it is), with
//!   `content` (the key of everything else), or `untagged` (the first one that fits)
//! - of a variant: `rename`, `alias` for each other name it can be read by, and `other`
//!   (it stands for all names that aren't known)
//! - of a field: also `default`, on its own or with a function that makes it,
//!   `skip`, `skip_serializing`, `skip_serializing_if` (a function), `flatten` (its fields
//!   are among these), `deserialize_with` (a function that takes any `Source`) and
//!   `serialize_with` (a function that gives what is written instead)
//!
//! Owns: the code that a type gets, and the words in `#[json(...)]`.
//! Never: reads or writes JSON itself, except for the quotes around a name, which can only be one that needs no escapes.
//! Instead: the code calls what is in `json`.
//! Distrusts: nothing. It only ever sees our own source, while that is built.
use crate::{ast::{self, attr, Item}, lex::T, parse::R, util::{error, kw, Span}};
use stream::{Delimiter, TokenStream, TokenTree};
use std::{collections::BTreeMap, fmt::Write, iter::Peekable};

type Tokens = Peekable<std::vec::IntoIter<TokenTree>>;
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
    write_with: Option<String>,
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
    other: bool,
    body: Body,
}

enum Kind {
    Struct(Vec<Field>),
    /// Without names, as in `Body::Tuple`.
    Tuple(usize, String),
    Unit,
    Enum(Vec<Variant>),
}

struct Type {
    ident: String,
    generics: Generics,
    tag: Option<String>,
    content: Option<String>,
    untagged: bool,
    default: bool,
    strict: bool,
    first: Option<String>,
    kind: Kind,
}

/// What is between `<` and `>`, and after `where`.
#[derive(Default)]
struct Generics {
    /// With their bounds, for after `impl`.
    all: String,
    /// Only their names, for after the type.
    names: String,
    /// Only those that are types.
    types: Vec<String>,
    clause: String,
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

/// The types in `(...)`: how many, and all as one.
fn types(s: TokenStream) -> Res<(usize, String)> {
    let mut t = s.into_iter().peekable();
    let mut all = vec![];
    while t.peek().is_some() {
        attrs(&mut t)?.done("a field without a name")?;
        all.push(ty(&mut t));
    }
    Ok((all.len(), if all.len() == 1 { all.remove(0) } else { format!("({})", all.join(",")) }))
}

/// Everything after the name of the type and before what is in it, except `where`.
fn generics(t: &mut Tokens) -> Generics {
    let mut out = Generics::default();
    if t.next_if(|t| t.to_string() == "<").is_none() {
        return out;
    }
    let (mut inside, mut open, mut dash) = (TokenStream::new(), 1, false);
    for token in t.by_ref() {
        let c = if let TokenTree::Punct(p) = &token { p.as_char() } else { ' ' };
        open += i32::from(c == '<') - i32::from(c == '>' && !dash);
        dash = c == '-';
        if open == 0 {
            break;
        }
        inside.extend([token]);
    }
    let mut inside = inside.into_iter().peekable();
    while let Some(first) = inside.peek().map(|t| t.to_string()) {
        let one = ty(&mut inside);
        let one = one.split(" = ").next().unwrap_or("").trim();
        let name = one.trim_start_matches("const ").split(':').next().unwrap_or("").trim();
        if !first.starts_with('\'') && first != "const" {
            out.types.push(name.into());
        }
        write!(out.all, "{one},").unwrap();
        write!(out.names, "{name},").unwrap();
    }
    out
}

/// The words of a name in the way that `rename_all` says.
fn renamed(name: &str, field: bool, how: &str) -> Res<String> {
    let mut words: Vec<String> = vec![];
    for (i, c) in name.char_indices() {
        if i == 0 || field && c == '_' || !field && c.is_uppercase() {
            words.push(String::new());
        }
        if !(field && c == '_') {
            words.last_mut().unwrap().extend(c.to_lowercase());
        }
    }
    let big = |w: &String| w[..1].to_uppercase() + &w[1..];
    let apart = if field { "_" } else { "" };
    Ok(match how {
        "lowercase" => words.join(apart),
        "UPPERCASE" => words.join(apart).to_uppercase(),
        "PascalCase" => words.iter().map(big).collect(),
        "camelCase" => words[0].clone() + &words[1..].iter().map(big).collect::<String>(),
        "snake_case" => words.join("_"),
        "SCREAMING_SNAKE_CASE" => words.join("_").to_uppercase(),
        "kebab-case" => words.join("-"),
        "SCREAMING-KEBAB-CASE" => words.join("-").to_uppercase(),
        other => return Err(format!("rename_all can't be {other}")),
    })
}

fn fields(s: TokenStream, how: Option<&str>) -> Res<Vec<Field>> {
    let mut t = s.into_iter().peekable();
    let mut out: Vec<Field> = vec![];
    loop {
        let mut a = attrs(&mut t)?;
        let Some(ident) = t.next() else { return Ok(out) };
        let ident = ident.to_string();
        t.next(); // the colon
        let plain = ident.trim_start_matches("r#");
        let named = a.0.contains_key("rename");
        let f = Field {
            name: match (a.one("rename"), how) {
                (Some(name), _) => name,
                (None, Some(how)) => renamed(plain, true, how)?,
                (None, None) => plain.into(),
            },
            aliases: a.all("alias"),
            default: a.one("default").map(|f| if f.is_empty() { "::core::default::Default::default".into() } else { f }),
            skip: a.flag("skip"),
            skip_if: a.one("skip_serializing_if"),
            silent: a.flag("skip_serializing"),
            flat: a.flag("flatten"),
            with: a.one("deserialize_with"),
            write_with: a.one("serialize_with"),
            ty: ty(&mut t),
            ident,
        };
        a.done(&format!("the field {}", f.ident))?;
        // All pairs of words of which one leaves nothing for the other to do.
        let (read, written) = (!f.aliases.is_empty() || f.with.is_some(), f.write_with.is_some());
        let useless = match () {
            _ if f.skip => named || read || written || f.skip_if.is_some() || f.silent || f.flat,
            _ if f.flat => named || read || written || f.default.is_some() || f.silent && f.skip_if.is_some(),
            _ => f.silent && (written || f.skip_if.is_some()),
        };
        if useless {
            return Err(format!("the field {} is skipped or flat, so some of what is said of it means nothing", f.ident));
        }
        out.push(f);
    }
}

fn variants(s: TokenStream, how: Option<&str>, untagged: bool) -> Res<Vec<Variant>> {
    let mut t = s.into_iter().peekable();
    let mut out = vec![];
    loop {
        let mut a = attrs(&mut t)?;
        let Some(ident) = t.next() else { return Ok(out) };
        let ident = ident.to_string();
        let mut body = Body::Unit;
        if let Some(TokenTree::Group(g)) = t.peek() {
            body = if g.delimiter() == Delimiter::Brace {
                Body::Fields(fields(g.stream(), None)?)
            } else {
                let (n, all) = types(g.stream())?;
                Body::Tuple(n, all)
            };
            t.next();
        }
        if t.next().is_some_and(|c| c.to_string() != ",") {
            return Err(format!("{ident} can't have a number"));
        }
        if untagged && (how.is_some() || ["rename", "alias", "other"].iter().any(|word| a.0.contains_key(*word))) {
            return Err(format!("the name of {ident} is never there without a tag, so nothing can be said of it"));
        }
        let name = match (a.one("rename"), how) {
            (Some(name), _) => name,
            (None, Some(how)) => renamed(&ident, false, how)?,
            (None, None) => ident.clone(),
        };
        let other = a.flag("other");
        if other && !matches!(body, Body::Unit) {
            return Err(format!("{ident} stands for all others, so nothing can be in it"));
        }
        out.push(Variant { name, aliases: a.all("alias"), other, body, ident: ident.clone() });
        a.done(&format!("the variant {ident}"))?;
    }
}

fn parse(s: TokenStream) -> Res<Type> {
    let mut t = s.into_iter().peekable();
    let mut a = attrs(&mut t)?;
    let what = t.next().map(|w| w.to_string()).unwrap_or_default();
    let ident = t.next().map(|w| w.to_string()).unwrap_or_default();
    let mut generics = generics(&mut t);
    let how = a.one("rename_all");
    let mut tuple = None;
    if let Some(TokenTree::Group(g)) = t.next_if(|t| matches!(t, TokenTree::Group(g) if g.delimiter() == Delimiter::Parenthesis)) {
        tuple = Some(types(g.stream())?);
    }
    let mut body = None;
    for token in t {
        match token {
            TokenTree::Group(g) if g.delimiter() == Delimiter::Brace => body = Some(g.stream()),
            TokenTree::Punct(p) if p.as_char() == ';' => {}
            other if generics.clause.is_empty() && other.to_string() == "where" => generics.clause = " ".into(),
            // Without a space after it, or a lifetime would fall apart.
            TokenTree::Punct(p) => generics.clause.push(p.as_char()),
            other => write!(generics.clause, "{other} ").unwrap(),
        }
    }
    if !generics.clause.trim().is_empty() && !generics.clause.trim().ends_with(',') {
        generics.clause.push(',');
    }
    let kind = match (what.as_str(), body, tuple) {
        ("struct", Some(body), _) => Kind::Struct(fields(body, how.as_deref())?),
        ("struct", None, Some((n, all))) => Kind::Tuple(n, all),
        ("struct", None, None) => Kind::Unit,
        ("enum", Some(body), _) => Kind::Enum(variants(body, how.as_deref(), a.0.contains_key("untagged"))?),
        _ => return Err(format!("{ident} has to be a struct or an enum")),
    };
    if how.is_some() && matches!(kind, Kind::Tuple(..) | Kind::Unit) {
        return Err(format!("{ident} has no names to change"));
    }
    let mut out = Type {
        ident, generics, kind,
        tag: None, content: None, untagged: false, default: false, strict: false,
        first: a.one("first"),
    };
    // Those that mean nothing for this kind stay, and are an error.
    match &out.kind {
        Kind::Enum(_) => {
            (out.tag, out.content, out.untagged) = (a.one("tag"), a.one("content"), a.flag("untagged"));
            out.strict = a.flag("deny_unknown_fields");
            if out.tag.is_some() && out.untagged || out.tag.is_none() && out.content.is_some() {
                return Err(format!("{} needs either `untagged`, or a `tag` that can have `content`", out.ident));
            }
        }
        Kind::Struct(_) => (out.default, out.strict) = (a.flag("default"), a.flag("deny_unknown_fields")),
        _ => {}
    }
    a.done(&out.ident)?;
    let bodies = match &out.kind {
        Kind::Struct(all) => vec![all],
        Kind::Enum(all) => all.iter().filter_map(|v| if let Body::Fields(all) = &v.body { Some(all) } else { None }).collect(),
        _ => vec![],
    };
    if out.strict && bodies.into_iter().flatten().any(|f| f.flat) {
        return Err(format!("{} can't know which fields to deny, because one of them is flat", out.ident));
    }
    Ok(out)
}

// Writing the code. All paths are whole, so that nothing around it matters.

const J: &str = "::fos_json";
const SOME: &str = "::core::option::Option::Some";
const NONE: &str = "::core::option::Option::None";
const OK: &str = "::core::result::Result::Ok";
const ERR: &str = "::core::result::Result::Err";

impl Type {
    /// With its generics.
    fn whole(&self) -> String {
        format!("{}<{}>", self.ident, self.generics.names)
    }

    /// What has to be true for a type to have this trait. `flat` is what a field that is
    /// among others needs, if that isn't known yet.
    fn clause(&self, needs: &str, flat: &str) -> String {
        let Generics { types, clause, .. } = &self.generics;
        let mut out = format!("where {clause}");
        for t in types {
            write!(out, "{t}: {J}::{needs},").unwrap();
        }
        let mut flats: Vec<&str> = vec![];
        let mut bodies = vec![];
        match &self.kind {
            Kind::Struct(all) => bodies.push(all),
            Kind::Enum(all) => {
                for v in all {
                    match &v.body {
                        Body::Fields(all) => bodies.push(all),
                        // Next to a tag, the only thing in a variant is among others too.
                        Body::Tuple(1, ty) if self.tag.is_some() && self.content.is_none() => flats.push(ty),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        flats.extend(bodies.into_iter().flatten().filter(|f| f.flat).map(|f| f.ty.as_str()));
        for ty in flats {
            if ty.split(|c: char| !c.is_alphanumeric() && c != '_').any(|word| types.iter().any(|t| t == word)) {
                write!(out, "{ty}: {J}::{flat},").unwrap();
            }
        }
        out
    }

    fn implement(&self, needs: &str, flat: &str, of: &str, inside: &str) -> String {
        format!("impl<{}> {J}::{of} for {} {} {{ {inside} }}", self.generics.all, self.whole(), self.clause(needs, flat))
    }
    fn from(&self, of: &str, inside: &str) -> String {
        self.implement("FromJson", "FromFields", of, inside)
    }
    fn to(&self, of: &str, inside: &str) -> String {
        self.implement("ToJson", "ToFields", of, inside)
    }
}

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
    for Field { ident, default, .. } in all.iter().filter(|f| f.skip) {
        let value = match default {
            Some(default) => format!("{default}()"),
            None if base => format!("base.{ident}"),
            None => "::core::default::Default::default()".into(),
        };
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
    t.from("FromFields", &format!(
        "type Partial = {partial};
        {START} {{ let _ = from; {OK}({start}) }}
        {TAKE} {{ {OK}({take}) }}
        {DONE} {{ {base} {OK}(Self {{ {done} }}) }}",
        partial = r.partial, start = r.start, take = r.take, done = r.done
    ))
}

/// An enum that has its name among its fields.
fn from_tagged(t: &Type, tag: &str, all: &[Variant]) -> Res<String> {
    let (mut partial, mut start, mut take, mut done) = (String::new(), String::new(), String::new(), String::new());
    // What is in each variant of `Partial`. It's generic over all of them, because it
    // can't know the generics of the type itself.
    let mut inside: Vec<String> = vec![];
    let mut unknown = format!("other => return {ERR}({J}::unknown_variant(other, {})),", names(all));
    for Variant { ident, name, aliases, other, body } in all {
        let named = pattern(name, aliases);
        if *other {
            unknown = format!("_ => Partial::{ident},");
        }
        let n = inside.len();
        match body {
            Body::Unit => {
                write!(partial, "{ident},").unwrap();
                write!(start, "{named} => Partial::{ident},").unwrap();
                write!(take, "Partial::{ident} => false,").unwrap();
                write!(done, "Partial::{ident} => Self::{ident},").unwrap();
            }
            Body::Tuple(1, ty) => {
                let inner = format!("<{ty} as {J}::FromFields>");
                write!(partial, "{ident}(P{n}),").unwrap();
                inside.push(format!("{inner}::Partial"));
                write!(start, "{named} => Partial::{ident}({inner}::start(from)?),").unwrap();
                write!(take, "Partial::{ident}(p) => {inner}::take(p, key, o)?,").unwrap();
                write!(done, "Partial::{ident}(p) => Self::{ident}({inner}::done(p)?),").unwrap();
            }
            Body::Tuple(..) => return Err(format!("{ident} has no names for what is in it, so it can't be next to a tag")),
            Body::Fields(all) => {
                let r = reading(all, false, t.strict);
                write!(partial, "{ident}(P{n}),").unwrap();
                inside.push(r.partial);
                write!(start, "{named} => Partial::{ident}({}),", r.start).unwrap();
                write!(take, "Partial::{ident}(p) => {},", r.take).unwrap();
                write!(done, "Partial::{ident}(p) => Self::{ident} {{ {} }},", r.done).unwrap();
            }
        }
    }
    let of = (0..inside.len()).map(|n| format!("P{n},")).collect::<String>();
    let from = t.from("FromFields", &format!(
        "/// Whether the tag was passed, and the rest.
        type Partial = (bool, Partial<{}>);
        {START} {{
            let {SOME}(tag) = {J}::Source::tag(from, {tag:?})? else {{
                return {ERR}({J}::Error::new({:?}));
            }};
            {OK}((false, match &*tag {{ {start} {unknown} }}))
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
        {DONE} {{ {OK}(match p.1 {{ {done} }}) }}",
        inside.join(","), format!("missing field `{tag}`")
    ));
    Ok(format!(
        "#[allow(clippy::large_enum_variant, reason = \"it is gone as soon as all fields are there\")]
        pub enum Partial<{of}> {{ {partial} }}
        {from}"
    ))
}

/// The code that makes a variant of what is in it, which is `v`.
fn from_body(t: &Type, v: &Variant) -> String {
    let (name, it) = (&v.name, format!("Self::{}", v.ident));
    match &v.body {
        Body::Unit => format!(
            "{{ if {J}::Source::or_null(v)?.is_some() {{ return {ERR}({J}::Error::new({:?})); }} {it} }}",
            format!("`{name}` has nothing in it")
        ),
        Body::Tuple(n, ty) => from_tuple(*n, ty, &it),
        Body::Fields(all) => {
            let r = reading(all, false, t.strict);
            format!(
                "{{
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
                r.partial, r.start, format!("struct variant {}::{}", t.ident, v.ident), r.take, r.done
            )
        }
    }
}

/// The same for what has no names, which is a list, unless it's only one.
fn from_tuple(n: usize, ty: &str, it: &str) -> String {
    let parts = if n == 1 { "v".into() } else { (0..n).map(|i| format!("v.{i}")).collect::<Vec<_>>().join(",") };
    format!("{{ let v = <{ty} as {J}::FromJson>::read(v)?; {it}({parts}) }}")
}

/// An enum that is a name, or a name with what is in it.
fn from_named(t: &Type, all: &[Variant]) -> String {
    let names = names(all);
    let (mut alone, mut with) = (String::new(), String::new());
    let mut unknown = [format!("other => {ERR}({J}::unknown_variant(other, {names})),"), format!("other => return {ERR}({J}::unknown_variant(other, {names})),")];
    for v in all {
        let (named, it) = (pattern(&v.name, &v.aliases), format!("Self::{}", v.ident));
        if let Body::Unit = v.body {
            write!(alone, "{named} => {OK}({it}),").unwrap();
        }
        if v.other {
            unknown = [format!("_ => {OK}({it}),"), format!("_ => {{ {J}::Source::skip(v)?; {it} }}")];
        }
        write!(with, "{named} => {},", from_body(t, v)).unwrap();
    }
    let [unknown_alone, unknown_with] = unknown;
    format!(
        "if {J}::Source::is_text(&from) {{
            let name = {J}::Source::text(from, \"\")?;
            return match ::core::convert::AsRef::as_ref(&name) {{ {alone} {unknown_alone} }};
        }}
        let mut all = {J}::Source::object(from, \"string or map\")?;
        let {SOME}(name) = {J}::Object::key(&mut all)? else {{ return {ERR}({J}::Error::new(\"expected the name of a variant\")) }};
        let v = {J}::Object::value(&mut all);
        let out = match ::core::convert::AsRef::as_ref(&name) {{ {with} {unknown_with} }};
        if {J}::Object::key(&mut all)?.is_some() {{
            return {ERR}({J}::Error::new(\"expected only one variant\"));
        }}
        {OK}(out)"
    )
}

/// An enum that is only what is in it. Each variant is tried.
fn from_untagged(t: &Type, all: &[Variant]) -> String {
    let mut tries = String::new();
    for v in all {
        write!(
            tries,
            "let one = |v: {J}::Value| -> {J}::Result<Self> {{ {OK}({}) }};
            if let {OK}(it) = one(::core::clone::Clone::clone(&all)) {{ return {OK}(it); }}",
            from_body(t, v)
        )
        .unwrap();
    }
    format!("let all = {J}::Source::value(from)?; {tries} {ERR}({J}::Error::new({:?}))", format!("this is none of the variants of {}", t.ident))
}

fn from_json(t: &Type) -> Res<String> {
    let of_fields = format!("{J}::read_fields(from, {:?})", format!("struct {}", t.ident));
    let (fields, read) = match (&t.kind, &t.tag, &t.content) {
        (Kind::Struct(all), ..) => (from_struct(t, all), of_fields),
        (Kind::Tuple(n, ty), ..) => (String::new(), format!("let v = from; {OK}({})", from_tuple(*n, ty, "Self"))),
        (Kind::Unit, ..) => (String::new(), format!("<() as {J}::FromJson>::read(from)?; {OK}(Self)")),
        (Kind::Enum(all), Some(tag), None) => (from_tagged(t, tag, all)?, of_fields),
        (Kind::Enum(all), Some(tag), Some(content)) => {
            (String::new(), format!("let from = {J}::beside(from, {tag:?}, {content:?}, {})?; {}", t.strict, from_named(t, all)))
        }
        (Kind::Enum(all), ..) if t.untagged => (String::new(), from_untagged(t, all)),
        (Kind::Enum(all), ..) => (String::new(), from_named(t, all)),
    };
    let first = t.first.as_ref().map_or(String::new(), |f| format!("let from = {f}({J}::Source::value(from)?);"));
    Ok(fields + &t.from("FromJson", &format!("fn read<S: {J}::Source>(from: S) -> {J}::Result<Self> {{ {first} {read} }}")))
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
        let add = if f.flat { format!("{J}::ToFields::fields({it}, o);") } else { add("o", &f.name, &f.write_with.as_ref().map_or(it.clone(), |with| format!("&{with}({it})"))) };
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

/// The same for what has no names.
fn to_tuple(n: usize, of: &str) -> String {
    if n == 1 { format!("{of}0") } else { format!("&({})", (0..n).map(|i| format!("{of}{i},")).collect::<String>()) }
}

/// An enum of which each variant is one value. `whole` makes that from its name and what is in it.
fn to_named(t: &Type, all: &[Variant], whole: impl Fn(&str, Option<&str>) -> String) -> String {
    let arms = all.iter().map(|Variant { ident, name, body, .. }| match body {
        Body::Unit => format!("Self::{ident} => {},", whole(name, None)),
        Body::Tuple(n, _) => {
            let parts = (0..*n).map(|i| format!("v{i},")).collect::<String>();
            format!("Self::{ident}({parts}) => {},", whole(name, Some(&to_tuple(*n, "v"))))
        }
        Body::Fields(fields) => {
            // What is in it is one value too, so it needs a type of its own.
            let types: String = fields.iter().filter(|f| !f.skip && !f.silent).map(|f| format!("{}: &'json {},", f.ident, f.ty)).collect();
            let some = fields_of(fields);
            let (all, names, clause) = (&t.generics.all, &t.generics.names, t.clause("ToJson", "ToFields"));
            format!(
                "Self::{ident} {{ {some} }} => {{
                    struct Inner<'json, {all}> {clause} {{ {types} of: ::core::marker::PhantomData<&'json {}> }}
                    impl<'json, {all}> {J}::ToJson for Inner<'json, {names}> {clause} {{
                        fn write<S: {J}::Sink>(&self, to: S) -> S::Done {{
                            let mut fields = {J}::Sink::object(to);
                            let o = &mut fields;
                            {}
                            {J}::ObjectOut::end(fields)
                        }}
                    }}
                    {}
                }}",
                t.whole(),
                writing(fields, "self."),
                whole(name, Some(&format!("&Inner::<{names}> {{ {} of: ::core::marker::PhantomData }}", some.trim_end_matches(".."))))
            )
        }
    });
    format!("match self {{ {} }}", arms.collect::<String>())
}

fn to_json(t: &Type) -> Res<String> {
    let write = |code: String| t.to("ToJson", &format!("fn write<S: {J}::Sink>(&self, to: S) -> S::Done {{ {code} }}"));
    let object = |inside: String| format!("{{ let mut all = {J}::Sink::object(to); let o = &mut all; {inside} {J}::ObjectOut::end(all) }}");
    let fields = match (&t.kind, &t.tag, &t.content) {
        (Kind::Struct(all), ..) => writing(all, "&self."),
        (Kind::Tuple(n, _), ..) => return Ok(write(format!("{J}::ToJson::write({}, to)", to_tuple(*n, "&self.")))),
        (Kind::Unit, ..) => return Ok(write(format!("{J}::Sink::null(to)"))),
        (Kind::Enum(all), Some(tag), None) => {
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
        (Kind::Enum(all), Some(tag), Some(content)) => {
            return Ok(write(to_named(t, all, |name, v| {
                object(add("o", tag, &format!("{name:?}")) + &v.map_or(String::new(), |v| add("o", content, v)))
            })));
        }
        (Kind::Enum(all), ..) if t.untagged => {
            return Ok(write(to_named(t, all, |_, v| v.map_or(format!("{J}::Sink::null(to)"), |v| format!("{J}::ToJson::write({v}, to)")))));
        }
        (Kind::Enum(all), ..) => {
            return Ok(write(to_named(t, all, |name, v| v.map_or(format!("{J}::Sink::text(to, {name:?})"), |v| object(add("o", name, v))))));
        }
    };
    let fields = t.to("ToFields", &format!("fn fields<O: {J}::ObjectOut>(&self, o: &mut O) {{ {fields} }}"));
    Ok(fields + &write(object(format!("{J}::ToFields::fields(self, o);"))))
}


pub fn derive_json(from: bool, span: Span, attrs: ast::Attrs) -> R<Vec<Item>> {
    let toks = attr(attrs, kw::Item).map_or(&[][..], |a| a.toks);
    let make = if from { from_json } else { to_json };
    match parse(TokenStream::of(toks)).and_then(|t| make(&t)) {
        Ok(code) => crate::mac::Written { text: format!("const _: () = {{ {code} }};"), nodes: vec![] }.items(span, true),
        Err(why) => {
            error(span, why);
            Err(crate::parse::Fail)
        }
    }
}

/// What `proc_macro` is in Rust, as far as this file needs it.
mod stream {
    use super::T;
    use crate::lex::{Token, P};
    use std::fmt;

    #[derive(Clone, Copy, PartialEq)]
    pub enum Delimiter { Parenthesis, Bracket, Brace }
    #[derive(Clone, Default)]
    pub struct TokenStream(Vec<TokenTree>);
    #[derive(Clone)]
    pub struct Group(Delimiter, TokenStream);
    #[derive(Clone)]
    pub struct Punct(char);
    #[derive(Clone)]
    pub enum TokenTree { Group(Group), Punct(Punct), Ident(String), Literal(String) }
    impl Group {
        pub fn stream(&self) -> TokenStream { self.1.clone() }
        pub fn delimiter(&self) -> Delimiter { self.0 }
    }
    impl Punct {
        pub fn as_char(&self) -> char { self.0 }
    }
    impl IntoIterator for TokenStream {
        type Item = TokenTree;
        type IntoIter = std::vec::IntoIter<TokenTree>;
        fn into_iter(self) -> Self::IntoIter { self.0.into_iter() }
    }
    impl Extend<TokenTree> for TokenStream {
        fn extend<I: IntoIterator<Item = TokenTree>>(&mut self, i: I) { self.0.extend(i) }
    }
    impl fmt::Display for TokenTree {
        fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
            match self {
                TokenTree::Ident(s) | TokenTree::Literal(s) => f.write_str(s),
                TokenTree::Punct(p) => write!(f, "{}", p.0),
                TokenTree::Group(Group(d, s)) => {
                    let (a, b) = match d { Delimiter::Parenthesis => ('(', ')'), Delimiter::Bracket => ('[', ']'), Delimiter::Brace => ('{', '}') };
                    write!(f, "{a}{s}{b}")
                }
            }
        }
    }
    impl fmt::Display for TokenStream {
        fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
            let mut word = false;
            for t in &self.0 {
                let now = matches!(t, TokenTree::Ident(_) | TokenTree::Literal(_));
                if now && word { f.write_str(" ")?; }
                write!(f, "{t}")?;
                word = now;
            }
            Ok(())
        }
    }
    impl TokenStream {
        pub fn new() -> Self { Self::default() }
        pub fn of(toks: &[Token]) -> Self { Self::until(&mut toks.iter()) }
        fn until(toks: &mut std::slice::Iter<Token>) -> Self {
            let mut out = vec![];
            while let Some(t) = toks.next() {
                match t.t {
                    T::P(P::LParen) => out.push(TokenTree::Group(Group(Delimiter::Parenthesis, Self::until(toks)))),
                    T::P(P::LBrack) => out.push(TokenTree::Group(Group(Delimiter::Bracket, Self::until(toks)))),
                    T::P(P::LBrace) => out.push(TokenTree::Group(Group(Delimiter::Brace, Self::until(toks)))),
                    T::P(P::RParen | P::RBrack | P::RBrace) | T::Eof => break,
                    T::P(p) => out.extend(p.text().chars().map(|c| TokenTree::Punct(Punct(c)))),
                    T::Str => out.push(TokenTree::Literal(format!("{:?}", t.sym.str()))),
                    T::Life => out.push(TokenTree::Ident(t.sym.str().into())),
                    _ => out.push(TokenTree::Ident(t.sym.str().into())),
                }
            }
            TokenStream(out)
        }
    }
}
