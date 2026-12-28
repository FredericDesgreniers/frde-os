//! Types that are read and written by what the derive makes, from text and from values.
use fos_json::*;
use std::{
    borrow::Cow,
    collections::{BTreeMap, VecDeque},
    fmt::Debug,
    rc::Rc,
};

/// Both ways to read, which must agree, and both ways to write.
fn read<T: FromJson + ToJson + Debug + PartialEq>(text: &str) -> Result<T> {
    let from_text = from_str::<T>(text);
    match (from_str(text).and_then(from_value::<T>), &from_text) {
        (Ok(a), Ok(b)) => {
            assert_eq!(a, *b, "{text}");
            assert_eq!(to_value(b), from_str::<Value>(&to_string(b)).unwrap());
            assert_eq!(from_str::<T>(&to_string(b)).unwrap(), a);
        }
        (Err(a), Err(b)) => assert!(b.to_string().starts_with(&a.to_string()), "{text}: {a}, {b}"),
        (a, b) => panic!("{text}: {a:?} as a value, {b:?} as text"),
    }
    from_text
}
fn same<T: FromJson + ToJson + Debug + PartialEq>(text: &str) -> T {
    let v = read::<T>(text).unwrap();
    assert_eq!(to_string(&v), text);
    v
}
fn error<T: FromJson + ToJson + Debug + PartialEq>(text: &str) -> String {
    let e = read::<T>(text).unwrap_err().to_string();
    e.split(" at line").next().unwrap().into()
}

fn seven() -> u8 {
    7
}
fn is_seven(n: &u8) -> bool {
    *n == 7
}
fn up_to_eight(from: impl Source) -> Result<i32> {
    i32::read(from).map(|n| n.min(8))
}

#[derive(Debug, PartialEq, FromJson, ToJson)]
struct Plain {
    name: String,
    #[json(default = "seven", skip_serializing_if = "is_seven")]
    days: u8,
    maybe: Option<i64>,
    #[json(default)]
    list: Vec<(i32, bool)>,
    #[json(rename = "at once", alias = "atOnce", alias = "at_once")]
    at_once: Rc<str>,
    #[json(skip)]
    hidden: u32,
    #[json(skip, default = "seven")]
    hidden_too: u8,
    r#type: Box<[i32; 2]>,
}

#[test]
fn a_struct_is_an_object() {
    let p: Plain = same(r#"{"name":"é\n","days":3,"maybe":-4,"list":[[1,true]],"at once":"x","type":[1,2]}"#);
    assert_eq!((p.days, p.maybe, p.hidden, p.hidden_too), (3, Some(-4), 0, 7));
    let p = read::<Plain>(r#" { "unknown" : [ { } , "\"" ] , "type":[1,2], "atOnce":"y", "name":"" } "#).unwrap();
    assert_eq!((p.days, p.maybe, p.list.len(), &*p.at_once), (7, None, 0, "y"));
    assert_eq!(to_string(&p), r#"{"name":"","maybe":null,"list":[],"at once":"y","type":[1,2]}"#);

    assert_eq!(error::<Plain>("{}"), "missing field `name`");
    assert_eq!(error::<Plain>("[1]"), "invalid type: sequence, expected struct Plain");
    assert_eq!(error::<Plain>(r#"{"days":256}"#), "invalid value: integer `256`, expected u8");
    assert_eq!(error::<Plain>(r#"{"days":-1}"#), "invalid value: integer `-1`, expected u8");
    assert_eq!(error::<Plain>(r#"{"days":1.5}"#), "invalid type: floating point `1.5`, expected u8");
    assert_eq!(error::<Plain>(r#"{"name":null}"#), "invalid type: null, expected a string");
    assert_eq!(error::<Plain>(r#"{"list":[[1]]}"#), "invalid length 1, expected 2");
    assert_eq!(error::<Plain>(r#"{"type":[1,2,3]}"#), "invalid length, expected 2");
    assert_eq!(from_str::<Plain>(r#"{"name":"","name":""}"#).unwrap_err().to_string(), "duplicate field `name` at line 1 column 18");
    assert_eq!(from_str::<Plain>("{\n \"name\": 5}").unwrap_err().to_string(), "invalid type: integer `5`, expected a string at line 2 column 10");
}

#[derive(Debug, Default, PartialEq, FromJson, ToJson)]
#[json(default)]
struct Look {
    color: String,
    size: Option<i32>,
    #[json(deserialize_with = "up_to_eight")]
    wide: i32,
}

/// Everything flattened: a struct with defaults, one that needs a field, and what is left.
#[derive(Debug, PartialEq, FromJson, ToJson)]
struct Mixed {
    first: u8,
    #[json(flatten)]
    look: Box<Look>,
    #[json(flatten)]
    what: What,
    last: u8,
}

#[derive(Debug, PartialEq, FromJson, ToJson)]
#[json(tag = "kind", rename_all = "snake_case")]
enum What {
    Nothing,
    SomeThing { n: u64, #[json(flatten)] more: BTreeMap<String, Value> },
    #[json(rename = "a.look", alias = "look")]
    Look(Look),
}

#[test]
fn fields_can_be_among_others() {
    let m: Mixed = same(r#"{"first":1,"color":"red","size":3,"wide":0,"kind":"some_thing","n":5,"a":{},"b":[1],"last":2}"#);
    let What::SomeThing { n: 5, more } = &m.what else { panic!("{m:?}") };
    // The tag, and what others have taken, aren't part of the rest.
    assert_eq!(more.keys().collect::<Vec<_>>(), ["a", "b"]);
    // In any order, with the tag at the end.
    let other = read::<Mixed>(r#"{"last":2,"a":{},"n":5,"b":[1],"size":3,"color":"red","first":1,"kind":"some_thing"}"#).unwrap();
    assert_eq!(other, m);
    assert_eq!(read::<Mixed>(r#"{"first":1,"kind":"nothing","last":2,"wide":40,"n":1}"#).unwrap().look.wide, 8);
    assert_eq!(read::<What>(r#"{"color":"blue","kind":"look"}"#).unwrap(), What::Look(Look { color: "blue".into(), ..Look::default() }));
    assert_eq!(error::<Mixed>(r#"{"first":1,"last":1}"#), "missing field `kind`");
    assert_eq!(error::<What>(r#"{"kind":"some_thing"}"#), "missing field `n`");
    assert_eq!(error::<What>(r#"{"kind":"other"}"#), "unknown variant `other`, expected one of `nothing`, `some_thing`, `a.look`");
    assert_eq!(error::<What>(r#"{"kind":1}"#), "invalid type: integer `1`, expected a string");
    for twice in [r#"{"kind":"nothing","kind":"nothing""#, r#"{"kind":"look","wide":1,"wide":1"#] {
        assert!(from_str::<What>(twice).unwrap_err().to_string().starts_with("duplicate field"), "{twice}");
    }
    assert_eq!(error::<What>("\"nothing\""), "invalid type: string \"nothing\", expected a map");
}

#[derive(Debug, PartialEq, FromJson, ToJson)]
#[json(rename_all = "lowercase")]
enum Event {
    Tick,
    #[json(alias = "k")]
    Key(String),
    Click(i32, Option<i32>),
    Run { action: String, #[json(default, skip_serializing_if = "Value::is_null")] with: Value },
}

#[test]
fn an_enum_is_a_name_and_what_is_in_it() {
    same::<Vec<Event>>(r#"["tick",{"key":"a"},{"click":[1,null]},{"run":{"action":"x","with":[1]}},{"run":{"action":"y"}}]"#);
    assert_eq!(read::<Event>(r#"{"tick":null}"#).unwrap(), Event::Tick);
    assert_eq!(read::<Event>(r#"{"k":"\u0061"}"#).unwrap(), Event::Key("a".into()));
    assert_eq!(error::<Event>(r#""key""#), "unknown variant `key`, expected one of `tick`, `key`, `click`, `run`");
    assert_eq!(error::<Event>(r#"{"key":"a","tick":null}"#), "expected only one variant");
    assert_eq!(error::<Event>(r#"{"run":{}}"#), "missing field `action`");
    assert!(read::<Event>("{}").is_err() && read::<Event>("[]").is_err() && read::<Event>("null").is_err());
}

#[derive(Debug, PartialEq, FromJson, ToJson)]
#[json(deny_unknown_fields, first = "from_name")]
struct Strict {
    name: String,
    of: Option<Box<Strict>>,
}
/// A shorter form, in which it's only a name.
fn from_name(v: Value) -> Value {
    if v.is_string() { json!({"name": v}) } else { v }
}

#[test]
fn a_type_can_be_strict_and_have_a_short_form() {
    let s = read::<Strict>(r#"{"name":"a","of":{"name":"b","of":"c"}}"#).unwrap();
    assert_eq!(s.of.unwrap().of.unwrap().name, "c");
    assert_eq!(error::<Strict>(r#"{"nam":"a"}"#), "unknown field `nam`, expected `name` or `of`");
}

#[test]
fn collections_are_lists_and_objects() {
    same::<BTreeMap<u64, VecDeque<Option<f64>>>>(r#"{"2":[1.5,null],"10":[]}"#);
    same::<Vec<(String, Rc<Vec<i8>>, Number)>>(r#"[["a",[-128],1.0]]"#);
    assert!(read::<BTreeMap<u64, bool>>(r#"{"-1":true}"#).is_err());
    assert!(read::<BTreeMap<u64, bool>>(r#"{"+1":true}"#).is_err());
}

#[derive(Debug, PartialEq, FromJson, ToJson)]
struct Meters(f64);
#[derive(Debug, PartialEq, FromJson, ToJson)]
struct Size(u32, pub u32);
#[derive(Debug, PartialEq, FromJson, ToJson)]
struct Marker;

#[test]
fn a_struct_without_names_is_what_is_in_it() {
    assert_eq!(same::<Meters>("1.5"), Meters(1.5));
    assert_eq!(same::<Size>("[1,2]"), Size(1, 2));
    assert_eq!(same::<Marker>("null"), Marker);
    assert_eq!(error::<Size>("[1]"), "invalid length 1, expected 2");
    assert!(read::<Marker>("1").is_err() && read::<Meters>("[1.5]").is_err());
    same::<(char, Marker, (), Cow<str>, i8, u8, bool, [String; 2])>(r#"["é",null,null,"x",-1,1,true,["a","b"]]"#);
    assert_eq!(error::<char>(r#""ab""#), "invalid value: string \"ab\", expected a character");
}

#[derive(Debug, PartialEq, FromJson, ToJson)]
struct Tree<T: Debug = u8, const N: usize = 2>
where
    T: Clone,
{
    it: T,
    pair: [Option<T>; N],
    #[json(default, skip_serializing_if = "Vec::is_empty")]
    below: Vec<Tree<T, N>>,
}
#[derive(Debug, PartialEq, FromJson, ToJson)]
struct With<A, B> {
    id: u8,
    #[json(flatten)]
    a: A,
    #[json(flatten)]
    b: Box<B>,
}
#[derive(Debug, PartialEq, FromJson, ToJson)]
struct Both<A, B>(A, Vec<B>)
where
    A: PartialEq;
#[derive(Debug, PartialEq, FromJson, ToJson)]
#[json(rename_all = "lowercase")]
enum Either<L, R> {
    Left(L),
    Right { is: R, #[json(skip)] not: Option<L> },
    Neither,
}
#[derive(Debug, PartialEq, FromJson, ToJson)]
#[json(tag = "is")]
enum Among<A, B> {
    A(A),
    B { b: B },
    C,
}
#[derive(ToJson)]
struct Borrowed<'a, T: ?Sized> {
    name: &'a str,
    of: &'a T,
}

#[test]
fn a_type_can_be_generic() {
    same::<Tree<String>>(r#"{"it":"a","pair":["b",null],"below":[{"it":"c","pair":[null,null]}]}"#);
    same::<Tree<(u8, i8), 1>>(r#"{"it":[1,-1],"pair":[null]}"#);
    let with = same::<With<Look, Map>>(r#"{"id":1,"color":"a","size":null,"wide":0,"rest":[]}"#);
    assert_eq!((with.a.color.as_str(), with.b.len()), ("a", 1));
    same::<Both<bool, Meters>>("[true,[1.0,2.5]]");
    same::<Vec<Either<u8, Vec<bool>>>>(r#"[{"left":1},{"right":{"is":[true]}},"neither"]"#);
    same::<Vec<Among<Strict, u8>>>(r#"[{"is":"A","name":"a","of":null},{"is":"B","b":1},{"is":"C"}]"#);
    assert_eq!(to_string(&Borrowed { name: "a", of: "b" }), r#"{"name":"a","of":"b"}"#);
}

#[derive(Debug, PartialEq, FromJson, ToJson)]
#[json(untagged)]
enum Any {
    Nothing,
    Count(u32),
    Pair(i32, i32),
    Named { name: String },
    Other(Value),
}
#[derive(Debug, PartialEq, FromJson, ToJson)]
#[json(tag = "t", content = "c", rename_all = "camelCase", deny_unknown_fields)]
enum Beside {
    JustThis,
    OneThing(Vec<u8>),
    TwoThings(u8, String),
    WithNames { a: bool },
}
#[derive(Debug, PartialEq, FromJson, ToJson)]
#[json(rename_all = "snake_case")]
enum Open {
    Known(u8),
    #[json(other)]
    Unknown,
}
#[derive(Debug, PartialEq, FromJson, ToJson)]
#[json(tag = "kind")]
enum OpenTag {
    Known { a: u8 },
    #[json(other)]
    Unknown,
}

#[test]
fn an_enum_can_be_told_apart_in_other_ways() {
    let all = same::<Vec<Any>>(r#"[null,1,[1,2],{"name":"a"},{"nam":1},-1]"#);
    assert_eq!(all[..4], [Any::Nothing, Any::Count(1), Any::Pair(1, 2), Any::Named { name: "a".into() }]);
    assert!(matches!(all[4..], [Any::Other(_), Any::Other(_)]));

    same::<Vec<Beside>>(r#"[{"t":"justThis"},{"t":"oneThing","c":[1]},{"t":"twoThings","c":[1,"a"]},{"t":"withNames","c":{"a":true}}]"#);
    assert_eq!(read::<Beside>(r#"{"c":[7],"t":"oneThing"}"#).unwrap(), Beside::OneThing(vec![7]));
    assert_eq!(error::<Beside>(r#"{"c":[7]}"#), "missing field `t`");
    assert_eq!(error::<Beside>(r#"{"t":"justThis","d":1}"#), "unknown field `d`, expected `t` or `c`");
    assert!(from_str::<Beside>(r#"{"t":"justThis","t":"justThis"}"#).is_err());
    assert_eq!(error::<Beside>(r#"{"t":"x"}"#), "unknown variant `x`, expected one of `justThis`, `oneThing`, `twoThings`, `withNames`");

    let open = from_str::<Vec<Open>>(r#"[{"known":1},"new",{"newer":[{}]}]"#).unwrap();
    assert_eq!(open, [Open::Known(1), Open::Unknown, Open::Unknown]);
    let open = from_str::<Vec<OpenTag>>(r#"[{"kind":"Known","a":1},{"a":[{}],"kind":"new"}]"#).unwrap();
    assert_eq!(open, [OpenTag::Known { a: 1 }, OpenTag::Unknown]);
}

macro_rules! cases {
    ($($how:literal $fields:literal $variant:literal,)*) => {$({
        #[derive(FromJson, ToJson, Debug, PartialEq)]
        #[json(rename_all = $how)]
        struct Fields { one: u8, two_words: u8 }
        #[derive(FromJson, ToJson, Debug, PartialEq)]
        #[json(rename_all = $how)]
        enum Variants { TwoWords }
        same::<Fields>($fields);
        same::<Variants>($variant);
    })*};
}

/// In all the ways that serde knows.
#[test]
fn names_can_be_changed_all_at_once() {
    cases! {
        "lowercase" r#"{"one":1,"two_words":2}"# r#""twowords""#,
        "UPPERCASE" r#"{"ONE":1,"TWO_WORDS":2}"# r#""TWOWORDS""#,
        "PascalCase" r#"{"One":1,"TwoWords":2}"# r#""TwoWords""#,
        "camelCase" r#"{"one":1,"twoWords":2}"# r#""twoWords""#,
        "snake_case" r#"{"one":1,"two_words":2}"# r#""two_words""#,
        "SCREAMING_SNAKE_CASE" r#"{"ONE":1,"TWO_WORDS":2}"# r#""TWO_WORDS""#,
        "kebab-case" r#"{"one":1,"two-words":2}"# r#""two-words""#,
        "SCREAMING-KEBAB-CASE" r#"{"ONE":1,"TWO-WORDS":2}"# r#""TWO-WORDS""#,
    }
}

fn as_hex(n: &u32) -> String {
    format!("{n:x}")
}
fn from_hex(from: impl Source) -> Result<u32> {
    u32::from_str_radix(&String::read(from)?, 16).map_err(|e| Error::new(e.to_string()))
}
#[derive(Debug, PartialEq, FromJson, ToJson)]
struct Color {
    #[json(serialize_with = "as_hex", deserialize_with = "from_hex")]
    rgb: u32,
}

#[test]
fn a_field_can_be_written_in_its_own_way() {
    assert_eq!(same::<Color>(r#"{"rgb":"ff00aa"}"#).rgb, 0xff00aa);
}

/// Whoever reads a text in pieces gets all of it, and sees the same mistakes.
#[test]
fn a_text_can_be_read_in_pieces() {
    use fos_json::{List as _, Object as _};
    fn all(from: &mut Text) -> fos_json::Result<Value> {
        Ok(match from.open()? {
            Opened::Other(v) => v,
            Opened::List(mut from) => {
                let mut out = vec![];
                while let Some(v) = from.next()? {
                    out.push(all(v)?);
                }
                out.into()
            }
            Opened::Object(mut from) => {
                let mut out = vec![];
                while let Some(key) = from.key()? {
                    out.push((key.into(), all(from.value())?));
                }
                Value::Object(out.into_iter().collect())
            }
        })
    }
    let deep = "[".repeat(200);
    for text in ["1", " \"a\\n\" ", "[]", "{}", "[1, [], {\"a\": [null, true], \"b\": {}}, -0.5]", "", "[1", "[1,]", "{\"a\"}", "{\"a\": 1,}", "1 2", "[x]", &deep] {
        let say = |r: fos_json::Result<Value>| r.map(|v| v.to_string()).map_err(|e| e.to_string());
        assert_eq!(say(read_str(text, all)), say(fos_json::from_str(text)), "{text}");
    }
}
