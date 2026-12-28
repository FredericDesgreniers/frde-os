//! The app language, checked through what apps show and keep.
use fos_app::{apply, diff, fits, try_out, App, Host, Input, Press};
use fos_ui::Node;
use fos_json::{json, Value};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

/// Counts what each thread has now, and the most it had.
struct Counted;
thread_local!(static HELD: Cell<(isize, isize)> = const { Cell::new((0, 0)) });
fn count(by: isize) {
    // A thread that ends has no counter any more.
    let _ = HELD.try_with(|h| h.set((h.get().0 + by, h.get().1.max(h.get().0 + by))));
}
// SAFETY: the system's allocator does it all.
unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        count(l.size() as isize);
        System.alloc(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        count(-(l.size() as isize));
        System.dealloc(p, l)
    }
}
#[global_allocator]
static COUNTED: Counted = Counted;

/// The most megabytes that something holds at once.
fn megabytes(what: impl FnOnce()) -> isize {
    let before = HELD.get().0;
    HELD.set((before, before));
    what();
    (HELD.get().1 - before) >> 20
}

struct Nothing;
impl Host for Nothing {
    fn now(&self) -> u64 {
        1_798_365_600_000
    }
    fn read(&self, path: &str) -> Option<String> {
        (path == "a.txt").then(|| "one\ntwo".into())
    }
    fn files(&self) -> Vec<String> {
        vec!["a.txt".into()]
    }
}

/// Run `code`, and return what it leaves in `out` as JSON.
fn eval(code: &str) -> Result<Value, String> {
    let code = format!("function view() {{ return [] }}\nlet out;\n\n{code}\nos(out);");
    let (_, mut did) = App::start(&code, &Value::Null, &Nothing)?;
    Ok(did.commands.pop().unwrap())
}

#[track_caller]
fn is(code: &str, want: Value) {
    let code = if code.contains("out =") || code.contains("out.") { code.into() } else { format!("out = ({code})") };
    match eval(&code) {
        Ok(got) => assert_eq!(got, want, "{code}"),
        Err(e) => panic!("{code}\n{e}"),
    }
}

#[track_caller]
fn fails(code: &str, with: &str) {
    match eval(code) {
        Ok(v) => panic!("{code} gave {v}"),
        Err(e) => assert!(e.contains(with), "{code}: {e}"),
    }
}

#[test]
fn values_and_operators() {
    is("1 + 2 * 3 ** 2 - 4 / 8", json!(18.5));
    is("2 ** 3 ** 2", json!(512));
    is("(7 % 3) + -7 % 3", json!(0));
    is("'a' + 1 + 2", json!("a12"));
    is("1 + 2 + 'a'", json!("3a"));
    is("'5' * '2'", json!(10));
    is("[1, 2] + ''", json!("1,2"));
    is("0.1 + 0.2", json!(0.30000000000000004));
    is("String(1e21) + 1e-7 + 100", json!("1e+211e-7100"));
    is("[5 & 3, 5 | 3, 5 ^ 3, ~5, 1 << 4, -16 >> 2, -1 >>> 28]", json!([1, 7, 6, -6, 16, -4, 15]));
    is("[1 == '1', 1 === '1', null == undefined, null === undefined, NaN == NaN]", json!([true, false, true, false, false]));
    is("[null ?? 1, 0 ?? 1, 0 || 1, 0 && 1, '' || 'x']", json!([1, 0, 1, 0, "x"]));
    is("[typeof 1, typeof '', typeof {}, typeof [], typeof view, typeof nope, typeof null]", json!(["number", "string", "object", "object", "function", "undefined", "object"]));
    is("[!0, !!'a', +'3', -'3', 0x1f, 1_000, .5]", json!([true, true, 3, -3, 31, 1000, 0.5]));
    is("let i = 1; out = [i++, i, ++i, i--, --i]", json!([1, 2, 3, 3, 1]));
    is("let a = 5; a += 2; a *= 3; a -= 1; a /= 4; a **= 2; a %= 7; let b = null; b ??= 4; b ||= 5; b &&= 6; out = [a, b]", json!([4, 6]));
    is("true ? false ? 1 : 2 : 3", json!(2));
    is("'b' in {b: 1} && !('c' in {b: 1})", json!(true));
    is("`a${1 + 1}b${`c${'}'}`}`", json!("a2bc}"));
    is(r#"'\x41\u0042\u{43}\n' + "\ud83d\ude00""#, json!("ABC\n😀"));
}

#[test]
fn functions_and_scopes() {
    is("function f(a, b = a + 1, ...rest) { return [a, b, rest] } out = [f(1), f(1, 5, 6, 7)]", json!([[1, 2, []], [1, 5, [6, 7]]]));
    is("out = later(2); function later(x) { return x * 2 }", json!(4));
    is("const make = () => { let n = 0; return () => ++n }; const a = make(), b = make(); a(); a(); out = [a(), b()]", json!([3, 1]));
    is("const fs = []; for (let i = 0; i < 3; i++) fs.push(() => i); out = fs.map(f => f())", json!([0, 1, 2]));
    is("let x = 1; { let x = 2; } out = x", json!(1));
    is("const fib = n => n < 2 ? n : fib(n - 1) + fib(n - 2); out = fib(15)", json!(610));
    is("const o = {n: 2, twice() { return this.n * 2 }, f: function () { return [1].map(() => this.n) }}; out = [o.twice(), o.f()]", json!([4, [2]]));
    is("((a, {b, c: [d]}) => a + b + d)(1, {b: 2, c: [3]})", json!(6));
    is("const f = () => ({a: 1}); out = f().a", json!(1));
    is("const f = function g(n) { return n ? n + g(n - 1) : 0 }; out = f(4)", json!(10));
    is("function f() { return\n1 } out = f() === undefined", json!(true));
}

#[test]
fn control_flow() {
    is("out = 0; for (let i = 0; i < 10; i++) { if (i == 3) continue; if (i == 6) break; out += i }", json!(12));
    is("out = []; for (const [k, v] of Object.entries({a: 1, b: 2})) out.push(k + v)", json!(["a1", "b2"]));
    is("out = ''; for (const k in {x: 1, y: 2}) out += k; for (const c of 'ab') out += c", json!("xyab"));
    is("let n = 0; do { n++ } while (n < 5); while (true) { if (n++ > 8) break } out = n", json!(10));
    is("out = []; outer: for (let i = 0; i < 3; i++) for (let j = 0; j < 3; j++) { if (j == 1) continue outer; if (i == 2) break outer; out.push(i) }", json!([0, 1]));
    is("const f = x => { switch (x) { case 1: case 2: return 'low'; case 3: { x = 9; break } default: x = 0 } return x }; out = [f(1), f(2), f(3), f(4)]", json!(["low", "low", 9, 0]));
    is("out = []; try { nope() } catch (e) { out.push(e.message) } finally { out.push('end') }", json!(["nope isn't defined", "end"]));
    is("const f = () => { try { return 1 } finally { out = 5 } }; f()\nout.x", json!(5));
    is("try { throw new Error('bad') } catch ({message}) { out = message }", json!("bad"));
    is("try { throw 3 } catch (e) { out = e }", json!(3));
    is("if (0) out = 1; else if (1) out = 2; else out = 3", json!(2));
}

#[test]
fn destructuring_and_spread() {
    is("let [a, , b = 3, ...c] = [1, 2, undefined, 4, 5]; out = [a, b, c]", json!([1, 3, [4, 5]]));
    is("let a = 1, b = 2; [a, b] = [b, a]; out = [a, b]", json!([2, 1]));
    is("const g = [[1, 2]]; [g[0][0], g[0][1]] = [g[0][1], g[0][0]]; out = g", json!([[2, 1]]));
    is("const {x, y: {z = 7} = {}, ...rest} = {x: 1, p: 2, q: 3}; out = [x, z, rest]", json!([1, 7, {"p": 2, "q": 3}]));
    is("let x; ({x} = {x: 4}); out = x", json!(4));
    is("const a = [1, 2]; out = [...a, ...'hi', Math.max(...a)]", json!([1, 2, "h", "i", 2]));
    is("const k = 'z'; out = {...{a: 1, b: 2}, b: 3, [k + 1]: 4, 'q r': 5, k}", json!({"a": 1, "b": 3, "z1": 4, "q r": 5, "k": "z"}));
    is("const o = {}; out = [o?.a?.b.c, o.f?.(), o.a?.[0], [1]?.[0], null?.x.y.z]", json!([null, null, null, 1, null]));
    is("const o = {a: 1, b: 2}; delete o.a; o.c ??= 3; o['d'] = 4; out = o", json!({"b": 2, "c": 3, "d": 4}));
}

#[test]
fn lists() {
    is("[3, 1, 10, 2].sort()", json!([1, 10, 2, 3]));
    is("[3, 1, 10, 2].sort((a, b) => b - a)", json!([10, 3, 2, 1]));
    is("[1, 2, 3, 4].filter(x => x % 2).map((x, i) => x * 10 + i).reduce((a, b) => a + b, 1)", json!(42));
    is("const a = [1, 2, 3, 4, 5]; const cut = a.splice(1, 2, 'x'); out = [a, cut, a.slice(-2), a.indexOf(4), a.includes(9)]", json!([[1, "x", 4, 5], [2, 3], [4, 5], 2, false]));
    is("const a = []; a[3] = 1; a.length = 5; out = a.length", json!(5));
    is("[[1, [2]], [3]].flat()", json!([1, [2], 3]));
    is("[Array(3).fill(0), Array.from({length: 3}, (_, i) => i * i), Array.from('ab'), new Array(2).length, Array.isArray([])]", json!([[0, 0, 0], [0, 1, 4], ["a", "b"], 2, true]));
    is("const a = [1, 2, 3]; out = [a.find(x => x > 1), a.findIndex(x => x > 5), a.some(x => x > 2), a.every(x => x > 2), a.at(-1), a.join('-'), a.concat(4, [5])]", json!([2, -1, true, false, 3, "1-2-3", [1, 2, 3, 4, 5]]));
    is("const a = [1, 2]; a.unshift(0); a.push(3, 4); out = [a.shift(), a.pop(), a.reverse(), [...a.entries()][0]]", json!([0, 4, [3, 2, 1], [0, 3]]));
    is("const s = new Set([1, 2, 2]); s.add(3); s.delete(1); const m = new Map([['a', 1]]); m.set('b', 2); out = [s.size, s.has(2), [...s], m.get('b'), [...m.keys()], [...m]]", json!([2, true, [2, 3], 2, ["a", "b"], [["a", 1], ["b", 2]]]));
}

#[test]
fn texts_numbers_and_time() {
    // Where to begin looking counts, as in any other JavaScript.
    is("['cart, cart'.indexOf('cart', 1), 'éaéa'.indexOf('a', 2), 'aba'.indexOf('a', 9), 'aba'.indexOf('a', -5), 'abab'.lastIndexOf('ab', 1), 'abab'.lastIndexOf('ab', 2), 'éé'.lastIndexOf('é', 0), 'abab'.lastIndexOf('ab', undefined), 'abc'.startsWith('c', 2), 'abc'.includes('a', 1), 'abc'.indexOf('', 9), [1,2,1].indexOf(1, 1), [1,2,1].includes(2, -1), [1,2,1].lastIndexOf(1, 1), [1,2,1].lastIndexOf(1, -1)]",
        json!([6, 3, -1, 0, 0, 2, 0, 2, true, false, 3, 2, false, 0, 2]));
    is("['Hello'.slice(1, -1), 'abc'.toUpperCase(), ' a '.trim(), 'a,b'.split(','), 'abc'.split(''), 'x'.repeat(3), '5'.padStart(3, '0'), 'a-b-c'.replaceAll('-', '+'), 'a-b-c'.replace('-', '')]",
        json!(["ell", "ABC", "a", ["a", "b"], ["a", "b", "c"], "xxx", "005", "a+b+c", "ab-c"]));
    is("['héllo'.length, 'héllo'[1], 'héllo'.indexOf('l'), 'héllo'.substring(1, 3), 'abc'.charCodeAt(0), 'abc'.includes('bc')]", json!([5, "é", 2, "él", 97, true]));
    is("[(1.005).toFixed(2), (3).toFixed(1), (1234567.891).toLocaleString(), (255).toString(16), parseInt('42px'), parseFloat('3.5kg'), Number('x') ? 1 : 0, Number.isInteger(3)]",
        json!(["1.01", "3.0", "1,234,567.891", "ff", 42, 3.5, 0, true]));
    is("[Math.max(1, 5, 3), Math.floor(-1.5), Math.round(2.5), Math.sign(-3), Math.hypot(3, 4), Math.abs(-2), Math.trunc(2.7)]", json!([5, -2, 3, -1, 5, 2, 2]));
    is("const r = Math.random(); out = r >= 0 && r < 1 && r !== Math.random()", json!(true));
    is("Date.UTC(2024, 1, 29) === new Date(2024, 1, 29).getTime()", json!(true));
    is("const d = new Date(0); const e = new Date('2024-02-29T13:05:09'); out = [d.getFullYear(), d.getDay(), e.getMonth(), e.getDate(), e.getHours(), e.getTime(), new Date(2024, 1, 29).getTime(), e.toISOString()]",
        json!([1970, 4, 1, 29, 13, 1709211909000u64, 1709164800000u64, "2024-02-29T13:05:09.000Z"]));
    is("[JSON.stringify({b: [1, 'x\"', null], a: undefined}), JSON.parse('{\"a\": [1.5]}').a[0]]", json!(["{\"b\":[1,\"x\\\"\",null]}", 1.5]));
    is("[read('a.txt').split('\\n').length, read('none'), files()]", json!([2, null, ["a.txt"]]));
}

#[test]
fn texts_for_the_web() {
    is("encodeURIComponent('a b&c=é/~')", json!("a%20b%26c%3D%C3%A9%2F~"));
    is("decodeURIComponent('a%20b%26c%3D%C3%A9%2F~')", json!("a b&c=é/~"));
    fails("decodeURIComponent('%zz')", "isn't encoded");
    fails("decodeURIComponent('%e')", "isn't encoded");
    is("['', 'f', 'fo', 'foo', 'né?>'].map(btoa)", json!(["", "Zg==", "Zm8=", "Zm9v", "bsOpPz4="]));
    is("['', 'Zg==', 'Zm8', 'Zm9v', 'bsOpPz4=', 'bsOp Pz4', '_-8='].map(atob)", json!(["", "f", "fo", "foo", "né?>", "né?>", "\u{fffd}\u{fffd}"]));
    fails("atob('a*b')", "isn't base64");
}

#[test]
fn mistakes_are_explained_with_their_line() {
    fails("let a = 1;\nlet b = ;", "line 5: unexpected ;");
    fails("const a = 1;\na = 2", "line 5: a is const");
    fails("undefined.x", "can't read x of undefined");
    fails("const o = {}; o.go()", "a text has no function go".replace("a text", "this value").as_str());
    fails("setInterval(() => 1, 5)", "tick()");
    fails("class A {}", "classes aren't supported");
    fails("out = /a/.test('a')", "regular expressions");
    fails("async function f() {}", "async");
    fails("fetch('x')", "web.request");
    fails("if (1) { out = 1", "missing its }");
    fails("out = new Set()", "plain data");
    fails("out = () => 1", "plain data");
    fails("const a = {}; a.a = a; out = a", "contains itself");
}

/// Whatever an app does, it stops soon and the machine is fine.
#[test]
fn nothing_runs_away() {
    // On a stack smaller than the kernel's.
    let run = || {
        fails("while (true) {}", "too long");
        fails("for (;;) try { while (true) {} } catch (e) {}", "too long");
        fails("const f = () => f(); f()", "too deeply");
        fails("const f = x => [x].map(y => f([...[y]].concat([(() => ({a: f(y)}))()]))); f(1)", "too deeply");
        fails("let s = 'x'; for (;;) s += s", "too long");
        fails("let a = [1]; for (;;) a = a.concat(a)", "");
        fails("const a = []; for (;;) a.push([1, 2, 3])", "");
        fails("out = 'x'.repeat(1e9)", "too long");
        fails("Array(1e9)", "length");
        fails("const a = []; a[1e9] = 1", "no place");
        fails("[3, 2, 1].sort(() => { for (;;) {} })", "too long");
        fails("for (;;) os({do: 'theme.set', name: 'dark'})", "too many commands");
        fails(&format!("out = {}1{}", "(".repeat(5000), ")".repeat(5000)), "nested too deeply");
        fails(&format!("out = {}1", "1 + ".repeat(5000)), "split it up");
        fails(&format!("out = {}{{}}{}", "{a: ".repeat(3000), "}".repeat(3000)), "nested too deeply");
        fails(&format!("out = {}1{}", "`${".repeat(2000), "}`".repeat(2000)), "nested too deeply");
        fails(&"{".repeat(9000), "nested too deeply");
    };
    std::thread::Builder::new().stack_size(2 << 20).spawn(run).unwrap().join().unwrap();
}

/// What is small from outside can't take more memory than a machine with 512 MB can spare.
#[test]
fn nothing_fills_the_memory() {
    struct Outside(String);
    impl Host for Outside {
        fn now(&self) -> u64 { 0 }
        fn read(&self, _: &str) -> Option<String> { Some(self.0.clone()) }
        fn files(&self) -> Vec<String> { vec![] }
    }
    let large = 5 << 20;
    let of = |piece: &str| piece.repeat(large / piece.len());
    // Each stops while it's read. By the time that all of it is there, it's too late.
    for json in [format!("[{}0]", of("0,")), format!("[{}0]", of("[],")), format!("[{}0]", of("{\"a\":0},")), format!("[{}0]", of("[0,0,0],")), format!("{{{}\"b\":0}}", of("\"a\":0,"))] {
        let host = Outside(json);
        let code = "let a = JSON.parse(read('x')); function view() { return [] }";
        let used = megabytes(|| assert!(App::start(code, &Value::Null, &host).is_err_and(|e| e.contains("took too long"))));
        assert!(used < 160, "{used} MB for {}", &host.0[..20]);
    }
    let nested = format!("let a = {}1{}; function view() {{ return [] }}", "`${".repeat(100), "}`".repeat(100));
    for code in [of(";"), of("a,"), of("a=1;"), of("`${1}`;"), nested.replace('1', &format!("'{}'", of("x")))] {
        let used = megabytes(|| assert!(App::start(&code, &Value::Null, &Nothing).is_err_and(|e| e.contains("too much code"))));
        assert!(used < 160, "{used} MB for {}", &code[..20]);
    }
    // A long article is no problem, nor is a long list, and it's what it was.
    let rows: Vec<Value> = (0..5_000).map(|n| json!({"n": n, "name": format!("row \"{n}\""), "of": [n, -1.5, null, true]})).collect();
    let all = json!({"text": "Canada, a country. ".repeat(100_000), "rows": rows});
    let host = Outside(all.to_string());
    let code = "function make() { const all = JSON.parse(read('x')); return {text: all.text.length, rows: all.rows} } let state = make(); function view() { return [] }";
    let app = App::start(code, &Value::Null, &host).unwrap().0;
    assert_eq!(app.vars["state"], json!({"text": all["text"].as_str().unwrap().len(), "rows": rows}));
    is("JSON.parse('{\"b\": 1, \"a\": 2, \"b\": 3}')", json!({"b": 3, "a": 2}));
    is("let why; try { JSON.parse('[1, 2') } catch (e) { why = e.message } out = why.startsWith(\"that isn't JSON\")", json!(true));
    is("let why; try { JSON.parse('1 2') } catch (e) { why = e.message } out = why.startsWith(\"that isn't JSON\")", json!(true));

    // What it takes to keep says so too.
    let data = json!({"what": "Call the dentist about Tuesday", "done": false});
    assert_eq!(fos_app::size(&data), data.to_string().len());
    let keys = |n: u32| Value::Object((0..n).map(|k| (format!("{k:x}"), json!(0))).collect());
    for tiny in [json!(vec![0; 1 << 20]), keys(1 << 18), json!(vec![keys(1); 1 << 17])] {
        let used = megabytes(|| drop(tiny.clone())) as usize;
        assert!(fos_app::size(&tiny) * 20 > used << 20, "{used}");
    }
}

const COUNTER: &str = r#"
let state = {n: 0, names: []};
function view() {
  return [
    {type: "heading", text: state.n},
    state.n > 1 && {type: "text", text: "many"},
    {type: "input", name: "who"},
    {type: "button", label: "Add", action: form => { state.n++; if (form.who) state.names.push(form.who) }},
    {type: "canvas", width: 100.4, height: 50, shapes: [0 && 1, [1, 2].map(i => ({rect: [i * 10.6, 0, 5, 5], color: "good"}))], action: (x, y) => { state.at = [x, y] }},
    {type: "button", label: "Tell", action: {do: "message.send", to: "Sam", body: "{{who}}"}},
  ];
}
"#;

fn press(app: &mut App, label: &str, form: Value) {
    let form = form.as_object().unwrap().clone();
    app.input(&Nothing, Input::Press(Press { button: Some(label.into()), form, ..Default::default() })).unwrap();
}

#[test]
fn an_app_works_and_keeps_its_data() {
    let (mut app, _) = App::start(COUNTER, &Value::Null, &Nothing).unwrap();
    press(&mut app, "Add", json!({"who": "Kim"}));
    press(&mut app, "Add", json!({"who": ""}));
    let Node::Column { children } = app.view(&Nothing).unwrap() else { panic!() };
    assert_eq!(children[0], Node::Heading { text: "2".into() });
    assert!(matches!(&children[1], Node::Text(t) if t.text == "many"));
    assert!(matches!(&children[4], Node::Canvas { width: 100, shapes, .. } if shapes.len() == 2 && shapes[1].rect == Some([21, 0, 5, 5])));
    let data = app.vars["state"].clone();
    assert_eq!(data, json!({"n": 2, "names": ["Kim"]}));

    // New code starts from the old data, except where it doesn't fit.
    let code = COUNTER.replace("n: 0", "n: 0, extra: 1").replace("names: []", "names: ''");
    let (app, _) = App::start(&code, &data, &Nothing).unwrap();
    assert_eq!(app.vars["state"], json!({"n": 2, "names": "", "extra": 1}));
}

/// What JavaScript leaves behind in a component means what it would in a web page.
#[test]
fn a_box_takes_what_code_gives_it() {
    let code = r#"
let on = false, third = 100 / 3;
function view() { return {type: "box", width: third, pad: [third, 8.6], radius: 7.5, fill: on && "red", border: on && "blue", label: on && "x", col: [1.2, 2],
  children: [on && {type: "text", text: "gone"}, {type: "text", text: third > 0 && "a", bold: 1, strike: on, mono: null},
    {type: "canvas", width: 10, height: 10, stretch: 1, shapes: [{path: [[0, third], [third, 0]], smooth: 1, center: 0 > 1}]}]} }
"#;
    let (app, _) = App::start(code, &Value::Null, &Nothing).unwrap();
    let plain = json!({"type": "box", "width": 33, "pad": [33, 9], "radius": 8, "col": [1, 2], "children": [
        {"type": "text", "text": "a", "bold": true, "strike": false, "mono": false},
        {"type": "canvas", "width": 10, "height": 10, "stretch": true, "shapes": [{"path": [[0, 33], [33, 0]], "smooth": true, "center": false}]}]});
    assert_eq!(app.view(&Nothing).unwrap(), fos_json::from_value::<Node>(plain).unwrap());
}

/// An app from before there were primitives may hold what did nothing then, and would be a mistake now.
#[test]
fn an_old_app_still_opens() {
    let code = r##"
let state = {n: 0};
function view() { return [
  {type: "row", gap: "large", style: {margin: 4}, children: [{type: "text", text: "Hello", size: "large", color: "blurple", weight: 700}]},
  {type: "input", name: "who", required: true, width: "wide"},
  {type: "canvas", width: 100, height: 50, stretch: "yes please", id: 7, shapes: [{rect: [0, 0, 5, 5], path: "none"}]},
  {type: "button", label: "Add", action: () => { state.n++ }}] }
"##;
    let (mut app, _) = App::start(code, &Value::Null, &Nothing).unwrap();
    let Node::Column { children } = app.view(&Nothing).unwrap() else { panic!() };
    assert_eq!(children[0], fos_json::from_value(json!({"type": "row", "children": [{"type": "text", "text": "Hello"}]})).unwrap());
    press(&mut app, "Add", json!({}));
    assert_eq!(app.vars["state"]["n"], 1);
    // Who writes one now hears about it.
    let why = try_out(code, &Value::Null, &Nothing, &|_| Ok(())).unwrap_err();
    assert!(why.contains("isn't a gap"), "{why}");
    let blank = "function view() { return {type: 'canvas', width: 9, height: 9, shapes: []} }";
    assert!(try_out(blank, &Value::Null, &Nothing, &|_| Ok(())).unwrap_err().contains("nothing on it"));
}

#[test]
fn trying_out_finds_what_would_break_later() {
    let ok = |_: &Value| Ok(());
    try_out(COUNTER, &Value::Null, &Nothing, &ok).unwrap();
    let broken = |code: &str, with: &str| {
        let e = try_out(code, &Value::Null, &Nothing, &ok).expect_err(code);
        assert!(e.contains(with), "{e}");
    };
    let view = "function view() { return [] }\n";
    broken("let a = 1", "view()");
    broken("function view() {}", "returned nothing");
    broken("function view() { return {type: 'spinner'} }", "spinner");
    broken(&format!("{view}let n = 0; function tick() {{ if (++n > 15) boom() }}"), "in tick(): line 2: boom isn't defined");
    broken(&format!("{view}function key(k) {{ if (k == 'ArrowLeft') boom() }}"), "in key()");
    broken("function view() { return {type: 'button', label: 'x', action: () => boom()} }", "button's action");
    // What it asks of the web fails in the trial, as it will some day.
    let web = |then: &str| format!("{view}os({{do: 'web.request', url: 'https://a.test', tag: 'x'}}); function event(e) {{ if (e.type == 'web') {{ {then} }} }}");
    broken(&web("JSON.parse(e.body)"), "in event()");
    try_out(&web("if (e.status == 200) JSON.parse(e.body)"), &Value::Null, &Nothing, &ok).unwrap();
    let e = try_out(COUNTER, &Value::Null, &Nothing, &|_| Err("no".into())).unwrap_err();
    assert!(e.contains("no"));
}

/// An app can be of use to others without a screen.
#[test]
fn actions_answer_whoever_asks() {
    let code = "let state = {sum: 0};
const actions = {
  add: {about: 'add n to the sum. with: {n}', run(w) { state.sum += w.n; return {sum: state.sum} }},
  reset: {about: 'start again', run: () => { state.sum = 0 }}
};";
    let (mut app, _) = App::start(code, &Value::Null, &Nothing).unwrap();
    let names: Vec<&str> = app.program.actions.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["add", "reset"]);
    let mut run = |action: &str, with: Value| app.input(&Nothing, Input::Run { action: action.into(), with }).map(|d| d.answer);
    assert_eq!(run("add", json!({"n": 2})), Ok(Some(json!({"sum": 2}))));
    assert_eq!(run("add", json!({"n": 3})), Ok(Some(json!({"sum": 5}))));
    assert_eq!(run("reset", Value::Null), Ok(None));
    assert!(run("fly", Value::Null).unwrap_err().contains("only: add, reset"));
    // Asking for nonsense says so, and the app goes on.
    let wrong = app.program.run(&app.vars, &Input::Run { action: "add".into(), with: Value::Null }, &Nothing);
    assert!(matches!(wrong, Err(fos_app::Fault::Refused(why)) if why.contains("in an action: line 3")));
    assert!(fos_json::to_string(&app.view(&Nothing).unwrap()).contains("add n to the sum"));
    try_out(code, &Value::Null, &Nothing, &|_| Ok(())).unwrap();

    let e = App::start("const actions = {add: {run() {}}}", &Value::Null, &Nothing).err().unwrap();
    assert!(e.contains("the action add needs a text `about`"), "{e}");
    // An app may use the name for something else.
    let (app, _) = App::start("let actions = {left: 3}; function view() { return [] }", &Value::Null, &Nothing).unwrap();
    assert!(app.program.actions.is_empty());
}

/// Drive an app, and check at every step that what was kept says it all.
fn steps(code: &str, inputs: usize) -> Value {
    let view = "function view() { return [] }\n";
    let (mut app, _) = App::start(&format!("{view}{code}"), &Value::Null, &Nothing).unwrap();
    for _ in 0..inputs {
        let before = app.vars.clone();
        app.tick(&Nothing).unwrap();
        let mut again = before.clone();
        apply(&mut again, &diff(&before, &app.vars));
        assert_eq!(again.to_string(), app.vars.to_string());
        app.vars = fos_json::from_str(&app.vars.to_string()).unwrap();
    }
    app.vars
}

/// Between inputs an app is only its variables. The code must not notice.
#[test]
fn nothing_is_lost_between_inputs() {
    // Two names for one thing stay that, also through constants.
    let v = steps("let items = [{n: 1}, {n: 2}]; let chosen = items[1]; const all = {items}; function tick() { chosen.n++; all.items.push({n: 0}) }", 3);
    assert_eq!(v["items"], json!([{"n": 1}, {"n": 5}, {"n": 0}, {"n": 0}, {"n": 0}]));
    assert_eq!(v["chosen"], json!({"$same": ["items", 1]}));
    // Rings, sets, maps, dates, odd numbers and missing values.
    let v = steps(
        "let a = {n: 0}; a.me = a; let s = new Set([1]), m = new Map([['k', a]]), d = new Date(5), x = NaN, y = -1 / 0, z = 3, f = 0.1;
         function tick() { a.me.me.n++; s.add(a.n); m.get('k').n += 10; z = undefined; f += 0.2; if (d.getTime() !== 5 || x === x || y > 0) boom() }",
        3,
    );
    assert_eq!((&v["a"]["n"], &v["s"]["$set"]), (&json!(33), &json!([1, 12, 23])));
    assert_eq!((&v["z"], v["f"].as_f64()), (&json!({"$undefined": true}), Some(0.1 + 0.2 + 0.2 + 0.2)));
    // Constants are made by the code, unless they changed.
    let v = steps("const table = [[1, 2], [3]], tally = {n: 0}; let at = table[0]; function tick() { tally.n += at.length }", 2);
    assert_eq!(v, json!({"at": {"$same": ["table", 0]}, "tally": {"n": 4}}));
    // Methods and functions that the code makes are not data, but can be used and chosen.
    let v = steps("const g = {x: 1, move() { this.x *= 2 }}; let list = [() => 1, 5]; const slow = () => 1, fast = () => 5; let pace = slow; let sum = 0;
        function tick() { g.move(); sum += pace() + list[0]() + list[1]; pace = fast }", 3);
    assert_eq!((&v["g"], &v["pace"], &v["sum"]), (&json!({"x": 8}), &json!({"$same": ["fast"]}), &json!(1 + 5 + 5 + 18)));
    // Keys stay in the order they were added in.
    let v = steps("let o = {z: 1, a: 2}; let n = 0; function tick() { o['k' + n++] = n; delete o.z; o.z = n }", 3);
    assert_eq!(v["o"].to_string(), r#"{"a":2,"k0":1,"k1":2,"k2":3,"z":3}"#);
    // Random at the top level happens once, and then differs from input to input.
    let v = steps("let deck = [1, 2, 3, 4, 5, 6, 7, 8].map(() => Math.random()); const id = Math.random(); let ids = [], r = []; function tick() { ids.push(id); r.push(Math.random()) }", 3);
    assert!(v["ids"][0] == v["ids"][2] && v["r"][0] != v["r"][1] && v["r"][1] != v["r"][2]);
    steps("let $o = {$set: 1}, p = {$same: ['x']}; function tick() { if ($o.$set !== 1 || p.$same[0] !== 'x') boom() }", 2);
}

/// What can't be kept is refused with advice, never quietly forgotten.
#[test]
fn what_would_be_forgotten_is_refused() {
    let refused = |code: &str, with: &str| {
        let (mut app, _) = App::start(&format!("{code}\nfunction view() {{ return [] }}"), &Value::Null, &Nothing).unwrap();
        let before = app.vars.clone();
        let e = app.tick(&Nothing).map(|_| app.vars["n"].clone()).expect_err(code);
        assert!(e.contains(with), "{code}: {e}");
        assert_eq!(app.vars, before);
    };
    refused("const next = (() => { let n = 0; return () => ++n })(); function tick() { next() }", "n is inside a function");
    refused("const game = (() => { const board = []; return {play: () => board.push(1)} })(); function tick() { game.play() }", "only a function can see");
    refused("let all = []; function tick() { all.push({go: () => 1}) }", "all.0.go is a function");
    refused("let n = 0; function tick() { n = 5; boom() }", "boom");
    for view in ["n++", "list.push(1)", "list.sort()", "delete o.a", "o.a = 2", "set.add(4)"] {
        let code = format!("let n = 0; let list = [2, 1], o = {{a: 1}}, set = new Set(); function view() {{ {view}; return [] }}");
        let (app, _) = App::start(&code, &Value::Null, &Nothing).unwrap();
        assert!(app.view(&Nothing).unwrap_err().contains("only shows things"), "{view}");
    }
    let code = "let list = [2, 1]; function view() { const c = [...list].sort(); c.push(3); let n = 0; for (const x of c) n += x; return [n] }";
    App::start(code, &Value::Null, &Nothing).unwrap().0.view(&Nothing).unwrap();
}

#[test]
fn differences_say_what_changed() {
    let differ = |a: Value, b: Value| fos_json::to_value(diff(&a, &b));
    assert_eq!(differ(json!({"x": 1, "y": [1, 2]}), json!({"x": 1, "y": [1, 2, 3]})), json!([{"at": ["y", 2], "to": 3}]));
    assert_eq!(differ(json!({"x": 1, "y": [1, 2]}), json!({"y": [1]})), json!([{"at": ["x"], "gone": true}, {"at": ["y", 1], "gone": true}]));
    assert_eq!(differ(json!({"x": 1}), json!({"x": 1})), json!([]));
    // A long text that grows is told by what came at its end, whatever letters it's made of.
    let long = "é".repeat(100);
    let (a, b) = (json!({"t": [long]}), json!({"t": [format!("{long} ünd more")]}));
    assert_eq!(differ(a.clone(), b.clone()), json!([{"at": ["t", 0], "to": " ünd more", "more": true}]));
    let mut again = a.clone();
    apply(&mut again, &diff(&a, &b));
    assert_eq!(again, b);
    // Nothing breaks if there's no text at that place.
    let mut other = json!({"t": 5});
    apply(&mut other, &diff(&a, &b));
    assert_eq!(other, json!({"t": 5}));
    let v = json!({"state": {"items": [1]}});
    for (at, ok) in [(json!(["state", "items", 1]), true), (json!(["state", "new"]), true), (json!(["new"]), false), (json!(["state", "items", 2]), false), (json!([]), false)] {
        assert_eq!(fits(&v, at.as_array().unwrap()), ok, "{at}");
    }
}

/// Garbage in must give an error, not a crash or a hang.
#[test]
fn fuzz() {
    let words: Vec<&str> = "let const function => ( ) { } [ ] , ; : . ?. ... = == + - * / % ** ! ? ?? && || ++ -- a b c state view tick 0 1 2.5 'x' `t${ } ` return if else for while of in break continue try catch throw new Set Map Array delete typeof os read this null undefined true .map( .push( .length .splice( .slice( .sort( .split( .repeat( Math.max( JSON.stringify( Object.keys( \n"
        .split(' ').collect();
    let mut seed = 7u64;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n
    };
    let mut ran = 0;
    for _ in 0..60_000 {
        // Either word soup, or a working program with a few words changed.
        let code: String = if next(5) == 0 {
            (0..next(30)).map(|_| words[next(words.len())].to_string() + " ").collect()
        } else {
            let mut parts: Vec<&str> = COUNTER.split_inclusive(' ').collect();
            for _ in 0..1 + next(2) {
                let i = next(parts.len());
                parts[i] = words[next(words.len())];
            }
            parts.concat()
        };
        if let Ok((mut app, _)) = App::start(&code, &json!({"n": "x", "names": [1]}), &Nothing) {
            ran += 1;
            let _ = app.view(&Nothing);
            for n in 0..4 {
                let before = app.vars.clone();
                let press = Press { n: Some(n), at: (n == 1).then_some((3, 4)), ..Default::default() };
                let _ = app.input(&Nothing, Input::Press(press));
                let _ = app.tick(&Nothing);
                let mut same = before.clone();
                apply(&mut same, &diff(&before, &app.vars));
                assert_eq!(same.to_string(), app.vars.to_string(), "{code}");
            }
        }
    }
    assert!(ran > 1500, "only {ran} programs ran");
}
