//! What JSON looks like when we write it. Every disk is full of this, and apps are
//! compared by it, so it may never change.
use fos_json::*;

/// Numbers as they were written before this crate was there, by another library.
#[test]
fn floats_look_as_they_always_did() {
    let known = [
        (0.0, "0.0"),
        (-0.0, "-0.0"),
        (1.0, "1.0"),
        (-1.5, "-1.5"),
        (0.1, "0.1"),
        (0.30000000000000004, "0.30000000000000004"),
        (1e15, "1000000000000000.0"),
        (9007199254740992.0, "9007199254740992.0"),
        (1e16, "1e+16"),
        (f64::MAX, "1.7976931348623157e+308"),
        (5e-324, "5e-324"),
        (f64::MIN_POSITIVE, "2.2250738585072014e-308"),
        (0.0001, "0.0001"),
        (0.00001, "0.00001"),
        (0.000001, "1e-6"),
        (1.5e-7, "1.5e-7"),
        (123456789012345680.0, "1.2345678901234568e+17"),
        (18014398509481984.0, "1.8014398509481984e+16"),
        (1e23, "1e+23"),
        (4.35, "4.35"),
        (0.0005, "0.0005"),
        (999.9999, "999.9999"),
        (9.5367431640625e-7, "9.5367431640625e-7"),
        (8.41e21, "8.41e+21"),
        (12345678.901234567, "12345678.901234567"),
        (299792.458, "299792.458"),
        (4503599627370497.5, "4503599627370498.0"),
    ];
    for (n, text) in known {
        assert_eq!(to_string(&n), text);
        assert_eq!(from_str::<f64>(text).unwrap().to_bits(), n.to_bits(), "{text}");
    }
    assert_eq!(to_string(&[f64::NAN, f64::INFINITY]), "[null,null]");
}

/// Another way to numbers without a pattern than `sim` has, which uses this crate.
fn random(seed: &mut u64) -> u64 {
    *seed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let z = (*seed ^ (*seed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

#[test]
fn every_number_reads_back_as_itself_and_is_the_shortest() {
    let mut seed = 1;
    // Powers of two and their neighbours are where the rules are different.
    let edges = (0..2047u64).flat_map(|e| [0, 1, (1 << 52) - 1].map(|part| f64::from_bits(e << 52 | part)));
    let some = (0..300_000).map(|n| match n % 3 {
        0 => f64::from_bits(random(&mut seed)),
        1 => (random(&mut seed) >> 20) as f64 / 1000.0,
        _ => random(&mut seed) as f64 / 1e19,
    });
    for n in edges.chain(some).filter(|n| n.is_finite()) {
        let text = to_string(&n);
        assert_eq!(from_str::<f64>(&text).unwrap().to_bits(), n.to_bits(), "{text}");
        // Rust's own way is much slower, and has as few digits. When two are equally close, it can take the other.
        let digits = |s: &str| s.split('e').next().unwrap().replace(['.', '-'], "").trim_matches('0').len();
        assert_eq!(digits(&text), digits(&format!("{n:e}")));
    }
    for n in (0..20_000).map(|n| random(&mut seed) >> (n % 64)).chain([0, u64::MAX]) {
        assert_eq!(to_string(&n), n.to_string());
        assert_eq!(from_str::<u64>(&n.to_string()), Ok(n));
        let n = n as i64;
        assert_eq!(to_string(&n), n.to_string());
        assert_eq!(from_str::<Value>(&n.to_string()).unwrap(), n);
    }
}

#[test]
fn texts_and_order_are_as_they_always_were() {
    let s = "plain \"quoted\" \\ / \u{8}\u{c}\n\r\t\u{0}\u{1f}\u{7f} é 你好 \u{2028} 😀";
    let text = "\"plain \\\"quoted\\\" \\\\ / \\b\\f\\n\\r\\t\\u0000\\u001f\u{7f} é 你好 \u{2028} 😀\"";
    assert_eq!(to_string(s), text);
    assert_eq!(from_str::<String>(text).unwrap(), s);
    // Each special one at each place among eight.
    for at in 0..40 {
        for c in (0..=0x22).chain([0x5c, 0x7f]).map(char::from).chain(['é', '😀']) {
            let s = format!("{}{c}{}", "x".repeat(at), "y".repeat(40 - at));
            assert_eq!(from_str::<String>(&to_string(&s)).unwrap(), s);
            assert!(c >= ' ' || !to_string(&s).contains(c));
            assert!(c >= ' ' || from_str::<Value>(&format!("\"{s}\"")).is_err());
        }
    }

    let text = r#"{"b":[1,-2,3.50,[],{}, [[]]],"a":{"x":null,"y":[true,false]},"b2":"{[,]}\":","b":18446744073709551615,"c":-9223372036854775808,"d":18446744073709551616,"e":-0,"f":1E3}"#;
    let v: Value = from_str(text).unwrap();
    let short = r#"{"b":18446744073709551615,"a":{"x":null,"y":[true,false]},"b2":"{[,]}\":","c":-9223372036854775808,"d":1.8446744073709552e+19,"e":-0.0,"f":1000.0}"#;
    assert_eq!(v.to_string(), short);
    let long = r#"{
  "b": 18446744073709551615,
  "a": {
    "x": null,
    "y": [
      true,
      false
    ]
  },
  "b2": "{[,]}\":",
  "c": -9223372036854775808,
  "d": 1.8446744073709552e+19,
  "e": -0.0,
  "f": 1000.0
}"#;
    assert_eq!(format!("{v:#}"), long);
    assert_eq!(to_string_pretty(&json!([[], {}, [""], "}"])), "[\n  [],\n  {},\n  [\n    \"\"\n  ],\n  \"}\"\n]");
    assert_eq!(from_str::<String>(r#""\u00e9\ud83d\ude00\/""#).unwrap(), "é😀/");
}

#[test]
fn values_can_be_made_and_changed() {
    let (name, list) = ("key", vec![1, 2]);
    let mut v = json!({"a": null, name: list, ("b".to_string() + "c"): [1, {"d": [null, {}]}, 2 + 3,], "e": {"f": if list.is_empty() { 1 } else { 2 }},});
    assert_eq!(v.to_string(), r#"{"a":null,"key":[1,2],"bc":[1,{"d":[null,{}]},5],"e":{"f":2}}"#);
    v["new"]["deep"] = json!(1.5);
    v["key"][1] = json!("two");
    v["a"] = json!(false);
    assert_eq!(v["gone"]["further"][3], Value::Null);
    assert_eq!((&v["key"][1], &v["new"]["deep"], &v["a"]), (&json!("two"), &json!(1.5), &json!(false)));
    assert!(v["key"][1] == "two" && v["bc"][2] == 5 && v["new"]["deep"] == 1.5 && v["a"] == false);
    assert_eq!(v["key"].take(), json!([1, "two"]));
    assert_eq!(v.as_object().unwrap().keys().collect::<Vec<_>>(), ["a", "key", "bc", "e", "new"]);
    assert_eq!(json!({"a": 1, "b": 2}), json!({"b": 2, "a": 1}));
    assert_ne!(json!({"a": 1, "b": 2}), json!({"b": 2, "c": 1}));
    assert_ne!(json!(1), json!(1.0));
}

/// Against a plain list, with few keys and with many.
#[test]
fn a_map_is_a_list_that_finds_things_faster() {
    let mut seed = 7;
    for size in [3, 8, 9, 20, 700] {
        let (mut map, mut list) = (Map::new(), Vec::<(String, Value)>::new());
        for step in 0..size * 30 {
            let r = random(&mut seed);
            let key = format!("{}{}", ["", "a longer key, of more than sixteen "][r as usize % 2], (r >> 8) % size);
            let at = list.iter().position(|(k, _)| *k == key);
            match (r >> 40) % 8 {
                // First mostly more, and then mostly fewer.
                n if (n < 6) == (step < size * 15) => {
                    let old = at.map(|at| core::mem::replace(&mut list[at].1, json!(step)));
                    if at.is_none() {
                        list.push((key.clone(), json!(step)));
                    }
                    assert_eq!(map.insert(key.clone(), json!(step)), old);
                }
                6 if step % 50 == 0 => {
                    map.retain(|k, _| k.len() % 3 != 0);
                    list.retain(|(k, _)| k.len() % 3 != 0);
                }
                _ => assert_eq!(map.remove(&key), at.map(|at| list.remove(at).1)),
            }
            assert_eq!(map.get(&key), list.iter().find(|(k, _)| *k == key).map(|(_, v)| v));
            if step % size == 0 {
                assert!(map.iter().eq(list.iter().map(|(k, v)| (k, v))));
                assert!(list.iter().all(|(k, v)| map.get(k) == Some(v)));
                // The same one, made at once, also with old values for some keys before the others.
                let twice = list.iter().take(5).map(|(k, _)| (k.clone(), Value::Null)).chain(list.iter().cloned());
                assert!(twice.collect::<Map>().iter().eq(map.iter()));
                assert_eq!(from_str::<Map>(&to_string(&map)).unwrap(), map);
            }
        }
    }
}

/// Showing a value gives the same text, a small piece at a time.
#[test]
fn a_value_is_shown_in_pieces() {
    struct Pieces(String, usize);
    impl std::fmt::Write for Pieces {
        fn write_str(&mut self, s: &str) -> std::fmt::Result {
            self.0 += s;
            self.1 = self.1.max(s.len());
            Ok(())
        }
    }
    let odd = "é\u{1}\"\\a\n😀".repeat(20_000);
    let mut object = fos_json::Map::new();
    object.insert(odd.clone(), json!([odd, null, 1.5, -3, true, {}, []]));
    object.insert("".into(), json!({"many": vec![json!({"a": 1, "b": ["x", ""]}); 9000]}));
    for v in [json!(object), json!(""), json!(null), json!([1])] {
        let mut out = Pieces(String::new(), 0);
        std::fmt::write(&mut out, format_args!("{v}")).unwrap();
        assert!(out.0 == fos_json::to_string(&v) && out.1 < 40_000, "{}", out.1);
    }
}
