use super::{Delimiter, TokenStream, TokenTree, Tokens};
use std::{collections::BTreeMap, fmt::Write};

type Res<T> = Result<T, String>;

#[derive(Default)]
struct UnreadWords(BTreeMap<String, Vec<String>>);
impl UnreadWords {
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
    make_missing: Option<String>,
    skip: bool,
    skip_if: Option<String>,
    silent: bool,
    flat: bool,
    with: Option<String>,
    write_with: Option<String>,
}

enum Body {
    Unit,
    Tuple(TupleTypes),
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
    Tuple(TupleTypes),
    Unit,
    Enum(Vec<Variant>),
}

pub struct Type {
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

#[derive(Default)]
struct Generics {
    with_bounds: String,
    names: String,
    type_names: Vec<String>,
    clause: String,
}

fn unquote(s: &str) -> Res<String> {
    let inside = s.strip_prefix('"').and_then(|s| s.strip_suffix('"')).filter(|inside| format!("{inside:?}") == s);
    inside.map(String::from).ok_or(format!("{s} should be a text that needs no escapes"))
}

fn attributes_and_visibility(t: &mut Tokens) -> Res<UnreadWords> {
    let mut out = UnreadWords::default();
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

fn type_and_its_comma(t: &mut Tokens) -> String {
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

struct TupleTypes {
    len: usize,
    joined: String,
}

fn tuple_types(s: TokenStream) -> Res<TupleTypes> {
    let mut t = s.into_iter().peekable();
    let mut all = vec![];
    while t.peek().is_some() {
        attributes_and_visibility(&mut t)?.done("a field without a name")?;
        all.push(type_and_its_comma(&mut t));
    }
    Ok(TupleTypes { len: all.len(), joined: if all.len() == 1 { all.remove(0) } else { format!("({})", all.join(",")) } })
}

fn generics_without_where(t: &mut Tokens) -> Generics {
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
        let one = type_and_its_comma(&mut inside);
        let one = one.split(" = ").next().unwrap_or("").trim();
        let name = one.trim_start_matches("const ").split(':').next().unwrap_or("").trim();
        if !first.starts_with('\'') && first != "const" {
            out.type_names.push(name.into());
        }
        write!(out.with_bounds, "{one},").unwrap();
        write!(out.names, "{name},").unwrap();
    }
    out
}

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
        let mut a = attributes_and_visibility(&mut t)?;
        let Some(ident) = t.next() else { return Ok(out) };
        let ident = ident.to_string();
        let _colon = t.next();
        let plain = ident.trim_start_matches("r#");
        let named = a.0.contains_key("rename");
        let f = Field {
            name: match (a.one("rename"), how) {
                (Some(name), _) => name,
                (None, Some(how)) => renamed(plain, true, how)?,
                (None, None) => plain.into(),
            },
            aliases: a.all("alias"),
            make_missing: a.one("default").map(|f| if f.is_empty() { "::core::default::Default::default".into() } else { f }),
            skip: a.flag("skip"),
            skip_if: a.one("skip_serializing_if"),
            silent: a.flag("skip_serializing"),
            flat: a.flag("flatten"),
            with: a.one("deserialize_with"),
            write_with: a.one("serialize_with"),
            ty: type_and_its_comma(&mut t),
            ident,
        };
        a.done(&format!("the field {}", f.ident))?;
        let (read, written) = (!f.aliases.is_empty() || f.with.is_some(), f.write_with.is_some());
        let one_word_leaves_another_nothing_to_do = match () {
            _ if f.skip => named || read || written || f.skip_if.is_some() || f.silent || f.flat,
            _ if f.flat => named || read || written || f.make_missing.is_some() || f.silent && f.skip_if.is_some(),
            _ => f.silent && (written || f.skip_if.is_some()),
        };
        if one_word_leaves_another_nothing_to_do {
            return Err(format!("the field {} is skipped or flat, so some of what is said of it means nothing", f.ident));
        }
        out.push(f);
    }
}

fn variants(s: TokenStream, how: Option<&str>, untagged: bool) -> Res<Vec<Variant>> {
    let mut t = s.into_iter().peekable();
    let mut out = vec![];
    loop {
        let mut a = attributes_and_visibility(&mut t)?;
        let Some(ident) = t.next() else { return Ok(out) };
        let ident = ident.to_string();
        let mut body = Body::Unit;
        if let Some(TokenTree::Group(g)) = t.peek() {
            body = if g.delimiter() == Delimiter::Brace {
                Body::Fields(fields(g.stream(), None)?)
            } else {
                Body::Tuple(tuple_types(g.stream())?)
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

pub fn parse(s: TokenStream) -> Res<Type> {
    let mut t = s.into_iter().peekable();
    let mut a = attributes_and_visibility(&mut t)?;
    let what = t.next().map(|w| w.to_string()).unwrap_or_default();
    let ident = t.next().map(|w| w.to_string()).unwrap_or_default();
    let mut generics = generics_without_where(&mut t);
    let how = a.one("rename_all");
    let mut tuple = None;
    if let Some(TokenTree::Group(g)) = t.next_if(|t| matches!(t, TokenTree::Group(g) if g.delimiter() == Delimiter::Parenthesis)) {
        tuple = Some(tuple_types(g.stream())?);
    }
    let mut body = None;
    for token in t {
        match token {
            TokenTree::Group(g) if g.delimiter() == Delimiter::Brace => body = Some(g.stream()),
            TokenTree::Punct(p) if p.as_char() == ';' => {}
            other if generics.clause.is_empty() && other.to_string() == "where" => generics.clause = " ".into(),
            TokenTree::Punct(p) => {
                let maybe_the_start_of_a_lifetime = p.as_char();
                generics.clause.push(maybe_the_start_of_a_lifetime);
            }
            other => write!(generics.clause, "{other} ").unwrap(),
        }
    }
    if !generics.clause.trim().is_empty() && !generics.clause.trim().ends_with(',') {
        generics.clause.push(',');
    }
    let kind = match (what.as_str(), body, tuple) {
        ("struct", Some(body), _) => Kind::Struct(fields(body, how.as_deref())?),
        ("struct", None, Some(types)) => Kind::Tuple(types),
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

const J: &str = "::fos_json";
const SOME: &str = "::core::option::Option::Some";
const NONE: &str = "::core::option::Option::None";
const OK: &str = "::core::result::Result::Ok";
const ERR: &str = "::core::result::Result::Err";

impl Type {
    fn with_generics(&self) -> String {
        format!("{}<{}>", self.ident, self.generics.names)
    }

    fn clause(&self, trait_of_each: &str, trait_of_flat: &str) -> String {
        let Generics { type_names, clause, .. } = &self.generics;
        let mut out = format!("where {clause}");
        for t in type_names {
            write!(out, "{t}: {J}::{trait_of_each},").unwrap();
        }
        let mut flats: Vec<&str> = vec![];
        let mut bodies = vec![];
        match &self.kind {
            Kind::Struct(all) => bodies.push(all),
            Kind::Enum(all) => {
                for v in all {
                    match &v.body {
                        Body::Fields(all) => bodies.push(all),
                        Body::Tuple(types) if types.len == 1 && self.is_among_the_fields_of_its_tag() => flats.push(&types.joined),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        flats.extend(bodies.into_iter().flatten().filter(|f| f.flat).map(|f| f.ty.as_str()));
        for ty in flats {
            if ty.split(|c: char| !c.is_alphanumeric() && c != '_').any(|word| type_names.iter().any(|t| t == word)) {
                write!(out, "{ty}: {J}::{trait_of_flat},").unwrap();
            }
        }
        out
    }

    fn is_among_the_fields_of_its_tag(&self) -> bool {
        self.tag.is_some() && self.content.is_none()
    }

    fn implement(&self, trait_of_each: &str, trait_of_flat: &str, of: &str, inside: &str) -> String {
        format!("impl<{}> {J}::{of} for {} {} {{ {inside} }}", self.generics.with_bounds, self.with_generics(), self.clause(trait_of_each, trait_of_flat))
    }
    fn from(&self, of: &str, inside: &str) -> String {
        self.implement("FromJson", "FromFields", of, inside)
    }
    fn to(&self, of: &str, inside: &str) -> String {
        self.implement("ToJson", "ToFields", of, inside)
    }
}

fn pattern_of_names(name: &str, aliases: &[String]) -> String {
    [name].into_iter().chain(aliases.iter().map(String::as_str)).map(|n| format!("{n:?}")).collect::<Vec<_>>().join(" | ")
}

struct CodeToReadFields {
    type_of_p: String,
    p_with_nothing_read: String,
    whether_p_took_key_from_o: String,
    fields_from_p: String,
}

fn code_to_read(all: &[Field], base: bool, strict: bool) -> CodeToReadFields {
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
            Some(with) => format!("{{ {J}::once(p.{n}.is_none(), {name:?})?; p.{n} = {SOME}({with}({J}::Object::value_of_last_key(o))?); true }}"),
            None => format!("{J}::set(&mut p.{n}, {name:?}, {J}::Object::value_of_last_key(o))?"),
        };
        write!(take, "{} => {read},", pattern_of_names(name, &f.aliases)).unwrap();
        let missing = match &f.make_missing {
            Some(make) => format!("{make}()"),
            None if base => format!("base.{ident}"),
            None => format!("<{ty} as {J}::FromJson>::missing({name:?})?"),
        };
        write!(done, "{ident}: match p.{n} {{ {SOME}(v) => v, {NONE} => {missing} }},").unwrap();
    }
    for Field { ident, make_missing, .. } in all.iter().filter(|f| f.skip) {
        let value = match make_missing {
            Some(make) => format!("{make}()"),
            None if base => format!("base.{ident}"),
            None => "::core::default::Default::default()".into(),
        };
        write!(done, "{ident}: {value},").unwrap();
    }
    let other = if strict { format!("return {ERR}({J}::unknown_field(key, &{names:?}))") } else { format!("{flat}false") };
    CodeToReadFields {
        type_of_p: format!("({partial})"),
        p_with_nothing_read: format!("({start})"),
        whether_p_took_key_from_o: format!("match key {{ {take} _ => {other} }}"),
        fields_from_p: done,
    }
}

fn names(all: &[Variant]) -> String {
    format!("&{:?}", all.iter().map(|v| v.name.as_str()).collect::<Vec<_>>())
}

const TAKE: &str = "fn take<O: ::fos_json::Object>(p: &mut Self::Partial, key: &str, o: &mut O) -> ::fos_json::Result<bool>";
const START: &str = "fn start<S: ::fos_json::Source>(from: &S) -> ::fos_json::Result<Self::Partial>";
const DONE: &str = "fn done(p: Self::Partial) -> ::fos_json::Result<Self>";

fn from_struct(t: &Type, all: &[Field]) -> String {
    let r = code_to_read(all, t.default, t.strict);
    let base = if t.default { "let base: Self = ::core::default::Default::default();" } else { "" };
    t.from("FromFields", &format!(
        "type Partial = {partial};
        {START} {{ let _ = from; {OK}({start}) }}
        {TAKE} {{ {OK}({take}) }}
        {DONE} {{ {base} {OK}(Self {{ {done} }}) }}",
        partial = r.type_of_p, start = r.p_with_nothing_read, take = r.whether_p_took_key_from_o, done = r.fields_from_p
    ))
}

fn from_tagged(t: &Type, tag: &str, all: &[Variant]) -> Res<String> {
    let (mut partial, mut start, mut take, mut done) = (String::new(), String::new(), String::new(), String::new());
    let mut types_for_partial: Vec<String> = vec![];
    let mut unknown = format!("other => return {ERR}({J}::unknown_variant(other, {})),", names(all));
    for Variant { ident, name, aliases, other, body } in all {
        let named = pattern_of_names(name, aliases);
        if *other {
            unknown = format!("_ => Partial::{ident},");
        }
        let n = types_for_partial.len();
        match body {
            Body::Unit => {
                write!(partial, "{ident},").unwrap();
                write!(start, "{named} => Partial::{ident},").unwrap();
                write!(take, "Partial::{ident} => false,").unwrap();
                write!(done, "Partial::{ident} => Self::{ident},").unwrap();
            }
            Body::Tuple(TupleTypes { len: 1, joined: ty }) => {
                let inner = format!("<{ty} as {J}::FromFields>");
                write!(partial, "{ident}(P{n}),").unwrap();
                types_for_partial.push(format!("{inner}::Partial"));
                write!(start, "{named} => Partial::{ident}({inner}::start(from)?),").unwrap();
                write!(take, "Partial::{ident}(p) => {inner}::take(p, key, o)?,").unwrap();
                write!(done, "Partial::{ident}(p) => Self::{ident}({inner}::done(p)?),").unwrap();
            }
            Body::Tuple(..) => return Err(format!("{ident} has no names for what is in it, so it can't be next to a tag")),
            Body::Fields(all) => {
                let r = code_to_read(all, false, t.strict);
                write!(partial, "{ident}(P{n}),").unwrap();
                types_for_partial.push(r.type_of_p);
                write!(start, "{named} => Partial::{ident}({}),", r.p_with_nothing_read).unwrap();
                write!(take, "Partial::{ident}(p) => {},", r.whether_p_took_key_from_o).unwrap();
                write!(done, "Partial::{ident}(p) => Self::{ident} {{ {} }},", r.fields_from_p).unwrap();
            }
        }
    }
    let of = (0..types_for_partial.len()).map(|n| format!("P{n},")).collect::<String>();
    let from = t.from("FromFields", &format!(
        "type Partial = (bool, Partial<{}>);
        {START} {{
            let {SOME}(tag) = {J}::Source::tag(from, {tag:?})? else {{
                return {ERR}({J}::Error::new({:?}));
            }};
            {OK}((false, match &*tag {{ {start} {unknown} }}))
        }}
        {TAKE} {{
            let (tag_was_read, partial) = p;
            if key == {tag:?} {{
                {J}::once(!*tag_was_read, key)?;
                *tag_was_read = true;
                {J}::Source::skip({J}::Object::value_of_last_key(o))?;
                return {OK}(true);
            }}
            {OK}(match partial {{ {take} }})
        }}
        {DONE} {{ {OK}(match p.1 {{ {done} }}) }}",
        types_for_partial.join(","), format!("missing field `{tag}`")
    ));
    Ok(format!(
        "#[allow(clippy::large_enum_variant, reason = \"it is gone as soon as all fields are there\")]
        pub enum Partial<{of}> {{ {partial} }}
        {from}"
    ))
}

fn make_variant_from_v(t: &Type, v: &Variant) -> String {
    let (name, it) = (&v.name, format!("Self::{}", v.ident));
    match &v.body {
        Body::Unit => format!(
            "{{ if {J}::Source::or_null(v)?.is_some() {{ return {ERR}({J}::Error::new({:?})); }} {it} }}",
            format!("`{name}` has nothing in it")
        ),
        Body::Tuple(types) => make_tuple_from_v(types, &it),
        Body::Fields(all) => {
            let r = code_to_read(all, false, t.strict);
            format!(
                "{{
                    let from = &v;
                    let _ = from;
                    let mut p: {} = {};
                    let mut fields = {J}::Source::object(v, {:?})?;
                    let o = &mut fields;
                    while let {SOME}(key) = {J}::Object::key(o)? {{
                        let key: &str = ::core::convert::AsRef::as_ref(&key);
                        if !{{ {} }} {{ {J}::Source::skip({J}::Object::value_of_last_key(o))?; }}
                    }}
                    {it} {{ {} }}
                }}",
                r.type_of_p, r.p_with_nothing_read, format!("struct variant {}::{}", t.ident, v.ident), r.whether_p_took_key_from_o, r.fields_from_p
            )
        }
    }
}

fn make_tuple_from_v(types: &TupleTypes, it: &str) -> String {
    let TupleTypes { len, joined: ty } = types;
    let parts = if *len == 1 { "v".into() } else { (0..*len).map(|i| format!("v.{i}")).collect::<Vec<_>>().join(",") };
    format!("{{ let v = <{ty} as {J}::FromJson>::read(v)?; {it}({parts}) }}")
}

fn from_name_or_name_with_content(t: &Type, all: &[Variant]) -> String {
    let names = names(all);
    let (mut alone, mut with) = (String::new(), String::new());
    let mut unknown = [format!("other => {ERR}({J}::unknown_variant(other, {names})),"), format!("other => return {ERR}({J}::unknown_variant(other, {names})),")];
    for v in all {
        let (named, it) = (pattern_of_names(&v.name, &v.aliases), format!("Self::{}", v.ident));
        if let Body::Unit = v.body {
            write!(alone, "{named} => {OK}({it}),").unwrap();
        }
        if v.other {
            unknown = [format!("_ => {OK}({it}),"), format!("_ => {{ {J}::Source::skip(v)?; {it} }}")];
        }
        write!(with, "{named} => {},", make_variant_from_v(t, v)).unwrap();
    }
    let [unknown_alone, unknown_with] = unknown;
    format!(
        "if {J}::Source::is_text(&from) {{
            let name = {J}::Source::text(from, \"\")?;
            return match ::core::convert::AsRef::as_ref(&name) {{ {alone} {unknown_alone} }};
        }}
        let mut all = {J}::Source::object(from, \"string or map\")?;
        let {SOME}(name) = {J}::Object::key(&mut all)? else {{ return {ERR}({J}::Error::new(\"expected the name of a variant\")) }};
        let v = {J}::Object::value_of_last_key(&mut all);
        let out = match ::core::convert::AsRef::as_ref(&name) {{ {with} {unknown_with} }};
        if {J}::Object::key(&mut all)?.is_some() {{
            return {ERR}({J}::Error::new(\"expected only one variant\"));
        }}
        {OK}(out)"
    )
}

fn from_the_first_variant_that_fits(t: &Type, all: &[Variant]) -> String {
    let mut tries = String::new();
    for v in all {
        write!(
            tries,
            "let one = |v: {J}::Value| -> {J}::Result<Self> {{ {OK}({}) }};
            if let {OK}(it) = one(::core::clone::Clone::clone(&all)) {{ return {OK}(it); }}",
            make_variant_from_v(t, v)
        )
        .unwrap();
    }
    format!("let all = {J}::Source::value(from)?; {tries} {ERR}({J}::Error::new({:?}))", format!("this is none of the variants of {}", t.ident))
}

pub fn from_json(t: &Type) -> Res<String> {
    let of_fields = format!("{J}::read_fields(from, {:?})", format!("struct {}", t.ident));
    let (fields, read) = match (&t.kind, &t.tag, &t.content) {
        (Kind::Struct(all), ..) => (from_struct(t, all), of_fields),
        (Kind::Tuple(types), ..) => (String::new(), format!("let v = from; {OK}({})", make_tuple_from_v(types, "Self"))),
        (Kind::Unit, ..) => (String::new(), format!("<() as {J}::FromJson>::read(from)?; {OK}(Self)")),
        (Kind::Enum(all), Some(tag), None) => (from_tagged(t, tag, all)?, of_fields),
        (Kind::Enum(all), Some(tag), Some(content)) => {
            (String::new(), format!("let from = {J}::beside(from, {tag:?}, {content:?}, {})?; {}", t.strict, from_name_or_name_with_content(t, all)))
        }
        (Kind::Enum(all), ..) if t.untagged => (String::new(), from_the_first_variant_that_fits(t, all)),
        (Kind::Enum(all), ..) => (String::new(), from_name_or_name_with_content(t, all)),
    };
    let first = t.first.as_ref().map_or(String::new(), |f| format!("let from = {f}({J}::Source::value(from)?);"));
    Ok(fields + &t.from("FromJson", &format!("fn read<S: {J}::Source>(from: S) -> {J}::Result<Self> {{ {first} {read} }}")))
}

fn add_to_o(name: &str, value: &str) -> String {
    let quoted_with_colon = format!("{name:?}:");
    format!("{J}::ObjectOut::add_known(o, {name:?}, {quoted_with_colon:?}, {value});")
}

fn add_all_to_o(all: &[Field], before_each: &str) -> String {
    let mut out = String::new();
    for f in all.iter().filter(|f| !f.skip && !f.silent) {
        let it = format!("{before_each}{}", f.ident);
        let add = if f.flat { format!("{J}::ToFields::fields({it}, o);") } else { add_to_o(&f.name, &f.write_with.as_ref().map_or(it.clone(), |with| format!("&{with}({it})"))) };
        match &f.skip_if {
            Some(skip) => write!(out, "if !{skip}({it}) {{ {add} }}").unwrap(),
            None => out += &add,
        }
    }
    out
}

fn pattern_of_written_fields(all: &[Field]) -> String {
    all.iter().filter(|f| !f.skip && !f.silent).map(|f| format!("{},", f.ident)).collect::<String>() + ".."
}

fn one_value_of_tuple(len: usize, before_each: &str) -> String {
    if len == 1 { format!("{before_each}0") } else { format!("&({})", (0..len).map(|i| format!("{before_each}{i},")).collect::<String>()) }
}

fn write_each_variant(t: &Type, all: &[Variant], from_name_and_content: impl Fn(&str, Option<&str>) -> String) -> String {
    let arms = all.iter().map(|Variant { ident, name, body, .. }| match body {
        Body::Unit => format!("Self::{ident} => {},", from_name_and_content(name, None)),
        Body::Tuple(types) => {
            let parts = (0..types.len).map(|i| format!("v{i},")).collect::<String>();
            format!("Self::{ident}({parts}) => {},", from_name_and_content(name, Some(&one_value_of_tuple(types.len, "v"))))
        }
        Body::Fields(fields) => {
            let types: String = fields.iter().filter(|f| !f.skip && !f.silent).map(|f| format!("{}: &'json {},", f.ident, f.ty)).collect();
            let some = pattern_of_written_fields(fields);
            let (all, names, clause) = (&t.generics.with_bounds, &t.generics.names, t.clause("ToJson", "ToFields"));
            format!(
                "Self::{ident} {{ {some} }} => {{
                    struct OneValue<'json, {all}> {clause} {{ {types} of: ::core::marker::PhantomData<&'json {}> }}
                    impl<'json, {all}> {J}::ToJson for OneValue<'json, {names}> {clause} {{
                        fn write<S: {J}::Sink>(&self, to: S) -> S::Done {{
                            let mut fields = {J}::Sink::object(to);
                            let o = &mut fields;
                            {}
                            {J}::ObjectOut::end(fields)
                        }}
                    }}
                    {}
                }}",
                t.with_generics(),
                add_all_to_o(fields, "self."),
                from_name_and_content(name, Some(&format!("&OneValue::<{names}> {{ {} of: ::core::marker::PhantomData }}", some.trim_end_matches(".."))))
            )
        }
    });
    format!("match self {{ {} }}", arms.collect::<String>())
}

pub fn to_json(t: &Type) -> Res<String> {
    let write = |code: String| t.to("ToJson", &format!("fn write<S: {J}::Sink>(&self, to: S) -> S::Done {{ {code} }}"));
    let object = |inside: String| format!("{{ let mut all = {J}::Sink::object(to); let o = &mut all; {inside} {J}::ObjectOut::end(all) }}");
    let fields = match (&t.kind, &t.tag, &t.content) {
        (Kind::Struct(all), ..) => add_all_to_o(all, "&self."),
        (Kind::Tuple(types), ..) => return Ok(write(format!("{J}::ToJson::write({}, to)", one_value_of_tuple(types.len, "&self.")))),
        (Kind::Unit, ..) => return Ok(write(format!("{J}::Sink::null(to)"))),
        (Kind::Enum(all), Some(tag), None) => {
            let arms = all.iter().map(|Variant { ident, name, body, .. }| {
                let tag = add_to_o(tag, &format!("{name:?}"));
                match body {
                    Body::Fields(all) => format!("Self::{ident} {{ {} }} => {{ {tag} {} }}", pattern_of_written_fields(all), add_all_to_o(all, "")),
                    Body::Tuple(..) => format!("Self::{ident}(v) => {{ {tag} {J}::ToFields::fields(v, o); }}"),
                    Body::Unit => format!("Self::{ident} => {{ {tag} }}"),
                }
            });
            format!("match self {{ {} }}", arms.collect::<String>())
        }
        (Kind::Enum(all), Some(tag), Some(content)) => {
            return Ok(write(write_each_variant(t, all, |name, v| {
                object(add_to_o(tag, &format!("{name:?}")) + &v.map_or(String::new(), |v| add_to_o(content, v)))
            })));
        }
        (Kind::Enum(all), ..) if t.untagged => {
            return Ok(write(write_each_variant(t, all, |_, v| v.map_or(format!("{J}::Sink::null(to)"), |v| format!("{J}::ToJson::write({v}, to)")))));
        }
        (Kind::Enum(all), ..) => {
            return Ok(write(write_each_variant(t, all, |name, v| v.map_or(format!("{J}::Sink::text(to, {name:?})"), |v| object(add_to_o(name, v))))));
        }
    };
    let fields = t.to("ToFields", &format!("fn fields<O: {J}::ObjectOut>(&self, o: &mut O) {{ {fields} }}"));
    Ok(fields + &write(object(format!("{J}::ToFields::fields(self, o);"))))
}

#[test]
fn a_name_needs_no_escapes() {
    assert_eq!(unquote("\"at once é\"").unwrap(), "at once é");
    for bad in ["plain", r#""a\"b""#, r#""a\\b""#, r#""a\nb""#, "\"a\u{1}b\"", "\"a\nb\""] {
        assert!(unquote(bad).is_err(), "{bad}");
    }
}
