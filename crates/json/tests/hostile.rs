//! The worst text that anyone could send.
use fos_json::*;

#[test]
fn broken_text_is_an_error() {
    let broken = [
        "", " ", "nul", "nulll", "tru", "True", "01", "-", "-01", "1.", ".5", "1e", "1e+", "+1", "0x1", "1e999", "-1e999", "NaN", "Infinity", "'a'",
        "\"", "\"a", "\"\\", "\"\\x\"", "\"\\u12\"", "\"\\u123g\"", "\"\\ud800\"", "\"\\ud800\\n\"", "\"\\ud800\\u0041\"", "\"\\udc00\"", "\"\n\"", "\"\u{1}\"",
        "[", "]", "[1", "[1,", "[1,]", "[,1]", "[1 2]", "[1}", "{", "}", "{\"a\"", "{\"a\":", "{\"a\":1", "{\"a\":1,", "{\"a\":1,}", "{,}", "{a:1}", "{1:1}",
        "{\"a\" 1}", "{\"a\":1 \"b\":2}", "{\"a\":1]", "1 2", "{} {}", "null,", "\u{feff}1", "/**/1", "\u{a0}1",
    ];
    for text in broken {
        assert!(from_str::<Value>(text).is_err(), "{text:?}");
        // The same where nobody wants to know what it is.
        assert!(from_str::<Vec<Nothing>>(&format!("[{{\"a\":{text}}}]")).is_err(), "{text:?}");
    }
    assert!(from_slice::<Value>(b"\"\xff\"").is_err());
    assert!(from_slice::<Value>(b"\"\xed\xa0\x80\"").is_err());
}

#[derive(FromJson)]
struct Nothing {}

/// Whatever is done to a text, it's an error, or means the same when it's written and read again.
#[test]
fn fuzz() {
    let good = r#"{"at":1800000000784,"by":{"agent":{"turn":3}},"list":[1.5e-7,-0.25,true,null,[],{}],"text":"é \u00e9 \ud83d\ude00 \"\\\n","deep":[[[{"a":[{"b":""}]}]]]}"#;
    let chars: Vec<char> = "{}[]\",:\\ntfu0129.eE+-/ \u{1}é\u{2028}\t\nd8".chars().collect();
    let (mut seed, mut fine) = (3u64, 0);
    let mut below = |n: usize| {
        seed = seed.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
        (seed >> 33) as usize % n
    };
    for _ in 0..200_000 {
        let mut text: Vec<char> = good.chars().collect();
        for _ in 0..1 + below(3) {
            let at = below(text.len());
            match below(4) {
                0 => drop(text.remove(at)),
                1 => text[at] = chars[below(chars.len())],
                2 => text.insert(at, chars[below(chars.len())]),
                _ => {
                    let part = text[at..(at + below(20)).min(text.len())].to_vec();
                    text.splice(at..at, part);
                }
            }
        }
        let text: String = text.into_iter().collect();
        let Ok(v) = from_str::<Value>(&text) else { continue };
        fine += 1;
        assert_eq!(from_str::<Value>(&v.to_string()).as_ref(), Ok(&v), "{text}");
        assert_eq!(from_str::<Value>(&format!("{v:#}")).as_ref(), Ok(&v), "{text}");
        assert!(from_str::<Vec<Nothing>>(&format!("[{{\"a\":{text}}}]")).is_ok(), "{text}");
    }
    assert!(fine > 10_000, "only {fine} were still JSON");
}

/// On a stack as small as in the kernel, with nothing optimised.
#[test]
fn nothing_gets_too_deep() {
    let small = std::thread::Builder::new().stack_size(1 << 20);
    let run = small.spawn(|| {
        let nested = |n: usize| [("[", "]"), ("{\"a\":", "}")].map(|(a, b)| a.repeat(n) + "1" + &b.repeat(n));
        for text in nested(127) {
            assert_eq!(from_str::<Value>(&text).unwrap().to_string(), text);
        }
        for n in [128, 1_000_000] {
            for text in nested(n) {
                assert!(from_str::<Value>(&text).unwrap_err().to_string().starts_with("recursion limit exceeded"));
                assert!(from_str::<Nothing>(&format!("{{\"a\":{text}}}")).is_err());
            }
            assert!(from_str::<Value>(&"[".repeat(n)).is_err());
        }
    });
    run.unwrap().join().unwrap();
}

/// Any of these takes minutes if it takes more than about its size.
#[test]
fn nothing_takes_forever() {
    const N: usize = 300_000;
    let read = |text: String| from_str::<Value>(&text).unwrap();
    // Many keys, all of them different or all the same.
    let many = read(format!("{{{}\"\":1}}", (0..N).map(|n| format!("\"{n}\":{n},")).collect::<String>()));
    assert_eq!(many.as_object().unwrap().len(), N + 1);
    assert!((0..N).all(|n| many[&n.to_string()] == n));
    assert_eq!(many, many.clone());
    let same = read(format!("{{{}\"a\":1}}", "\"a\":0,".repeat(N)));
    assert_eq!(same, json!({"a": 1}));
    let twice = read(format!("{{{}\"\":1}}", (0..N).map(|n| format!("\"{}\":{n},", n / 2)).collect::<String>()));
    assert_eq!(twice["7"], 15);
    // Long texts, with and without anything to escape, and long numbers.
    let long = "\\\"\u{1}é".repeat(N);
    assert_eq!(read(to_string(&long)), long);
    assert_eq!(from_str::<f64>(&format!("0.{}1e{}", "0".repeat(N), N)).unwrap(), 0.1);
    assert!(from_str::<Value>(&"9".repeat(N)).is_err());
}

/// How `Map` makes the hash of a key of eight bytes. An enemy can read that too. If this
/// is no longer how, then the keys below don't collide, and `./os rules` says that the
/// test doesn't notice anything.
fn hash(key: &str) -> u32 {
    let last = u64::from_le_bytes(key.as_bytes().try_into().unwrap());
    let all = u128::from(8 << 32 ^ last ^ 0x9e37_79b9_7f4a_7c15u64) * u128::from(last ^ 0xd1b5_4a32_d192_ed03);
    all as u32 ^ (all >> 64) as u32
}

#[test]
fn keys_made_to_collide_are_not_slow() {
    const N: usize = 30_000;
    let some = |n: usize, wanted: fn(&String) -> bool| (0..).map(|n| format!("{n:08}")).filter(wanted).take(n).collect::<Vec<_>>();
    // These belong in the first 256 of 131072 places, so each would have to pass most others.
    let (good, bad) = (some(N, |_| true), some(N, |k| hash(k) % (1 << 17) < 256));
    // And a few of them can't make all others slow, in whatever order those come.
    let many: Vec<_> = (0..5 * N).map(|n| format!("{}", 99_999_998 - n)).collect();
    let mixed = [some(300, |k| hash(k) % (1 << 20) < 64), many.clone()].concat();
    let time = |keys: &[String]| {
        let start = std::time::Instant::now();
        let text = format!("{{{}}}", keys.iter().map(|k| format!("\"{k}\":\"{k}\"")).collect::<Vec<_>>().join(","));
        let at_once = from_str::<Value>(&text).unwrap();
        let mut one_by_one = Map::new();
        assert!(keys.iter().all(|k| one_by_one.insert(k.clone(), k.clone().into()).is_none()));
        for m in [at_once.as_object().unwrap(), &one_by_one] {
            assert!(m.keys().eq(keys) && keys.iter().all(|k| m[k.as_str()] == **k));
            assert!(!m.contains_key("0000000") && !m.contains_key("99999999"));
        }
        // Without some of them it's still right.
        for k in &keys[..20] {
            assert!(one_by_one.remove(k).is_some() && !one_by_one.contains_key(k));
        }
        assert!(one_by_one.keys().eq(&keys[20..]) && one_by_one.contains_key(&keys[keys.len() - 1]));
        start.elapsed()
    };
    for (good, bad) in [(good, bad), (many, mixed)] {
        let (good, bad) = (time(&good), time(&bad));
        println!("{good:?} for usual keys, {bad:?} for these");
        assert!(bad < good * 20, "{good:?} for usual keys, {bad:?} for these");
    }
}
