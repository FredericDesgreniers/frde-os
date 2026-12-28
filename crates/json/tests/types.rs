//! Types that are read and written by what the derive makes, from text and from values.
use fos_json::*;
use std::{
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
    r#type: Box<[i32; 2]>,
}

#[test]
fn a_struct_is_an_object() {
    let p: Plain = same(r#"{"name":"é\n","days":3,"maybe":-4,"list":[[1,true]],"at once":"x","type":[1,2]}"#);
    assert_eq!((p.days, p.maybe, p.hidden), (3, Some(-4), 0));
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
