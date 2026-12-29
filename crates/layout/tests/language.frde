//! What a layout may say, where that puts everything, and layouts that mean harm.
use fos_json::{from_value, json, to_value, Value};
use fos_layout::*;

fn read(v: Value) -> Result<Layout, String> {
    from_value(v).map_err(|e| e.to_string())
}
fn of(v: Value) -> Layout {
    read(v).unwrap()
}
const SCREEN: Area = Area { x: 0, y: 48, w: 1600, h: 900 };

#[test]
fn reads_and_writes_the_same() {
    for v in [json!("Maps"), json!(null), json!({"row": ["a", null]}), json!({"column": [{"row": ["a", "b"]}, "c"], "sizes": [700, 300]}), json!({"row": ["a", "b", "c"]})] {
        assert_eq!(to_value(of(v.clone())), v);
    }
    // Shares, however someone likes to write them.
    let two_to_one = of(json!({"row": ["a", "b"], "sizes": [2, 1]}));
    assert_eq!(two_to_one, of(json!({"row": ["a", "b"], "sizes": [0.5, 0.25]})));
    assert_eq!(two_to_one, of(to_value(&two_to_one)));
    assert_eq!(of(json!({"row": ["a"]})), of(json!("a")), "one thing is no row");
}

#[test]
fn says_what_is_wrong() {
    for (v, why) in [
        (json!({"row": ["a", {"column": ["b", "a"]}]}), "twice"),
        (json!({"row": [null, null]}), "one empty pane"),
        (json!({"row": []}), "something in it"),
        (json!({"row": ["a", "b"], "column": ["c"]}), "either a row or a column"),
        (json!({"row": "a"}), "either a row or a column"),
        (json!({"rows": ["a", "b"]}), "no \"rows\""),
        (json!({"row": ["a", "b"], "sizes": [1]}), "a list with 2"),
        (json!({"row": ["a", "b"], "sizes": [1, 0]}), "above 0"),
        (json!({"row": ["a", "b"], "sizes": [1, -3]}), "above 0"),
        (json!(7), "isn't a layout"),
    ] {
        let said = read(v.clone()).unwrap_err();
        assert!(said.contains(why), "{v}: {said}");
    }
}

#[test]
fn divides_all_of_the_room() {
    let l = of(json!({"row": ["a", {"column": ["b", "c"]}], "sizes": [3, 1]}));
    let Placed { panes, edges } = l.place(SCREEN).unwrap();
    let w = SCREEN.w - GAP;
    assert_eq!(panes[0], (Some("a".into()), Area { w: w * 3 / 4, ..SCREEN }));
    assert_eq!(panes[1].1.w, w / 4);
    assert_eq!(panes[2].1.y + panes[2].1.h, SCREEN.y + SCREEN.h);
    assert_eq!(edges.iter().map(|e| e.down).collect::<Vec<_>>(), [false, true]);
    // On a phone there is no room for it, but always for one.
    let phone = Area { x: 0, y: 48, w: 375, h: 600 };
    assert_eq!(l.place(phone), None);
    assert_eq!(of(json!("a")).place(Area { w: 10, ..phone }).unwrap().panes.len(), 1);
    // One that would be too small gets what it needs from the other.
    let small = of(json!({"row": ["a", "b"], "sizes": [99, 1]})).place(SCREEN).unwrap();
    assert_eq!(small.panes[1].1.w, MIN_W);
}

#[test]
fn an_edge_follows_the_hand() {
    let l = of(json!({"row": ["a", {"column": ["b", "c"]}, "d"]}));
    let before = l.place(SCREEN).unwrap();
    for (n, edge) in before.edges.iter().enumerate() {
        let after = l.drag(n, 60, SCREEN).place(SCREEN).unwrap();
        for (i, (was, is)) in before.edges.iter().zip(&after.edges).enumerate() {
            let went = if edge.down { is.area.y - was.area.y } else { is.area.x - was.area.x };
            // Shares are in thousandths, so it's off by a pixel or two.
            assert!(if i == n { (58..=62).contains(&went) } else { went.abs() <= 2 || edge.down != was.down }, "{n} {i}: {went}");
        }
        // As far as it goes, and not further.
        for by in [i32::MIN, i32::MAX] {
            let far = l.drag(n, by, SCREEN).place(SCREEN).unwrap();
            assert!(far.panes.iter().all(|(_, a)| a.w >= MIN_W && a.h >= MIN_H));
        }
    }
    assert_eq!(l.drag(9, 60, SCREEN), l);
}

#[test]
fn changes_keep_it_valid() {
    let l = of(json!({"row": ["a", {"column": ["b", "c"]}]}));
    assert_eq!(l.without(Some("c")).unwrap(), of(json!({"row": ["a", "b"]})));
    assert_eq!(of(json!("a")).without(Some("a")), None);
    assert_eq!(l.put(Some("b"), Some("d".into())), of(json!({"row": ["a", {"column": ["d", "c"]}]})));
    assert_eq!(l.put(Some("b"), Some("a".into())), l, "it's there already");
    assert_eq!(l.put(Some("b"), None).put(Some("a"), None), of(json!({"column": [null, "c"]})), "there is one empty pane");
    assert_eq!(of(json!("a")).beside(Some("a"), None, false).unwrap(), of(json!({"row": ["a", null]})));
    assert!(l.beside(Some("a"), Some("c".into()), true).is_err());
}

#[test]
fn hostile_layouts() {
    // Deep, wide and strange ones are refused with few words, and quickly.
    let mut deep = json!("a");
    for n in 0..100 {
        deep = json!({"row": [deep, n.to_string()]});
    }
    let wide: Vec<Value> = (0..100_000).map(|n| n.to_string().into()).collect();
    let long = "x".repeat(1 << 20);
    for v in [deep, json!({"row": wide}), json!({"row": [long, long]}), json!({"row": ["a", "b"], "sizes": "1".repeat(1 << 20)}), json!([long]), json!({long: 1})] {
        assert!(read(v).unwrap_err().len() < 400);
    }
    // And whatever is taken covers its screen without overlaps, and stays the same when it's written.
    let mut seed = 1u64;
    let mut dice = |n: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    fn any(dice: &mut dyn FnMut(u64) -> u64, deep: usize, next: &mut u32) -> Value {
        if deep == 0 || dice(3) == 0 {
            *next += 1;
            return if *next == 3 { Value::Null } else { next.to_string().into() };
        }
        let parts: Vec<Value> = (0..1 + dice(4)).map(|_| any(dice, deep - 1, next)).collect();
        let sizes: Vec<Value> = parts.iter().map(|_| [1e-300, 1e308, 1.0, 3.7][dice(4) as usize].into()).collect();
        let way = if dice(2) == 0 { "row" } else { "column" };
        if dice(2) == 0 { json!({way: parts, "sizes": sizes}) } else { json!({way: parts}) }
    }
    let mut placed = 0;
    for _ in 0..3000 {
        let Ok(l) = read(any(&mut dice, 4, &mut 0)) else { continue };
        assert_eq!(of(to_value(&l)), l);
        let at = Area { x: 7, y: 48, w: dice(6000) as i32, h: dice(4000) as i32 };
        let Some(p) = l.place(at) else { continue };
        placed += 1;
        assert_eq!(p.panes.len(), l.leaves().len());
        let areas: Vec<Area> = p.panes.iter().map(|p| p.1).chain(p.edges.iter().map(|e| e.area)).collect();
        assert_eq!(areas.iter().map(|a| a.w as i64 * a.h as i64).sum::<i64>(), at.w as i64 * at.h as i64, "{l:?}");
        for (i, a) in areas.iter().enumerate() {
            assert!(a.x >= at.x && a.y >= at.y && a.x + a.w <= at.x + at.w && a.y + a.h <= at.y + at.h);
            assert!(areas[..i].iter().all(|b| a.x >= b.x + b.w || b.x >= a.x + a.w || a.y >= b.y + b.h || b.y >= a.y + a.h));
        }
        for n in 0..p.edges.len() {
            assert!(l.drag(n, dice(2000) as i32 - 1000, at).place(at).is_some());
        }
    }
    assert!(placed > 300, "{placed}");
}
