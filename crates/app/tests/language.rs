//! The app language, checked through what apps show and keep.
use fos_app::{apply, diff, fits, try_out, App, Host, Input, Press};
use fos_ui::Node;
use fos_json::{json, Value};
use std::cell::Cell;

mod cost;
use cost::{held, used, worked};

struct Nothing;
impl Host for Nothing {
    fn now(&self) -> u64 {
        1_798_365_600_000
    }
    fn read(&self, path: &str) -> Option<String> {
        (path == "a.txt").then(|| "one\ntwo".into())
    }
    fn spent(&self, _: u64) {}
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
    worst_calls();
    long_code_is_paid_for();
    large_apps_are_paid_for();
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
        // Files that make putting them together slow. Even without optimization it's
        // less than a second, unless something looks at everything for everything.
        let quick = |code: &str, files: Vec<(&str, &str)>| {
            let start = worked();
            let host = self::files(files);
            let made = fos_app::bundle("m.js", code, &host);
            let took = (worked() - start) / 1_000_000;
            assert!(took < 5000, "{took} ms");
            // Whoever gave it is charged for it.
            assert!(host.1.get() >= code.len() as u64);
            made
        };
        let marks = |n: usize, imports: usize| format!("//# file b\n{}{}", "import'b'\n".repeat(imports), format!("//# file {}\n", "a/".repeat(95)).repeat(n));
        assert!(quick(&marks(60, 14_000), vec![]).is_ok());
        assert!(quick(&marks(1000, 14_000), vec![]).is_ok());
        let exports: String = (0..4000).map(|n| format!("export const a{n} = 1\n")).collect();
        let names = format!("import {{{}}} from 'l'", "a3999,".repeat(20_000));
        assert!(quick(&names, vec![("l.js", &exports)]).is_ok());
        let large = format!("export const a = 1 //{}", "x".repeat(200_000));
        assert!(quick(&"import 'l'\n".repeat(5000), vec![("l.js", &large)]).is_ok());
        let chain: Vec<(String, String)> = (0..200).map(|n| (format!("f{n}"), format!("import 'f{}'", n + 1))).collect();
        let chain = chain.iter().map(|(p, c)| (p.as_str(), c.as_str())).collect();
        assert!(quick("import 'f0'", chain).unwrap_err().contains("over 64 deep"));

        // What code costs has to be counted, whatever makes it slow. Otherwise
        // nobody knows when it has been enough. So a step can't take long.
        let many = |n: usize, part: &str| part.repeat(n);
        let rest = "\nfunction tick() {} function view() { return ['x'] }";
        let slow = [
            ("nothing", String::new()),
            ("names", format!("function f() {{ return [{}0] }}", (0..36_000).map(|n| format!("a{n},")).collect::<String>())),
            ("marks", many(22_000, "//# file a\n")),
            ("functions", (0..12_000).map(|n| format!("function f{n}() {{}}\n")).collect()),
            ("variables", format!("let {}z", (0..6000).map(|n| format!("v{n} = {n},")).collect::<String>())),
            ("constants", (0..9000).map(|n| format!("const c{n} = [{n}]\n")).collect()),
            ("a text", "let s = 'x'.repeat(120000)".into()),
            ("quotes", "let s = '\"'.repeat(60000)".into()),
            ("a list", "let l = Array(20000).fill(1)".into()),
            ("objects", "let l = []; for (let i = 0; i < 6000; i++) l.push({a: i})".into()),
            ("a deep one", "let l = 1; for (let i = 0; i < 50; i++) l = [l, [l]]".into()),
            ("a map", "const m = new Map(); for (let i = 0; i < 1500; i++) m.set('k' + i, i)".into()),
            ("work", "for (let i = 0; i < 90000; i++) {}".into()),
        ];
        for (what, code) in slow {
            let host = Files(vec![], Default::default());
            let start = worked();
            let (mut app, _) = App::start(&(code + rest), &Value::Null, &host).unwrap_or_else(|e| panic!("{what}: {e}"));
            let mut ticks = 0;
            while host.1.get() < 10_000_000 {
                app.tick(&host).unwrap();
                ticks += 1;
            }
            let nanos = (worked() - start) / host.1.get();
            println!("{what}: {nanos} ns for a step, {ticks} ticks");
            assert!(nanos < 300, "{what}: {nanos} ns for a step, {ticks} ticks");
        }
        let long = "let a = 'x'.repeat(900000), b = 'x'.repeat(899999) + 'x', l = Array(1000).fill(a), m = new Map([[a, 1]]), n = '1'.repeat(900000);";
        let variables = format!("let {}z = 1;", (0..30_000).map(|n| format!("v{n},")).collect::<String>());
        let slow = [
            ("finding a variable", format!("{variables} while (true) z")),
            ("finding a built-in", format!("{variables} while (true) Math")),
            ("setting a variable", format!("{variables} while (true) z = 2")),
            ("its own variables", format!("function f() {{ let {}y = 1; while (true) y }} f()", (0..20_000).map(|n| format!("w{n},")).collect::<String>())),
            ("equal texts", format!("{long} while (true) a === b")),
            ("texts in order", format!("{long} while (true) a < b")),
            ("equal enough", format!("{long} while (true) a == b")),
            ("a switch", format!("{long} while (true) switch (a) {{ case b: }}")),
            ("a text in a list", format!("{long} while (true) l.indexOf(b)")),
            ("a text in a map", format!("{long} while (true) m.get(b)")),
            ("a long number", format!("{long} while (true) +n")),
            ("numbers in it", format!("{long} while (true) parseInt(n)")),
            ("a fraction in it", format!("{long} while (true) parseFloat(n)")),
            ("a date in it", format!("{long} while (true) new Date(n)")),
            ("a place in it", format!("{long} n = '0'.repeat(900000); while (true) l[n]")),
            ("spaces", format!("{long} n = ' '.repeat(900000); while (true) parseInt(n)")),
            ("replacing", format!("{long} while (true) a.replaceAll('x', 'y')")),
            ("encoding", format!("{long} n = 'é'.repeat(450000); while (true) encodeURIComponent(n)")),
            ("decoding", format!("{long} while (true) decodeURIComponent(a)")),
            ("base64", format!("{long} while (true) atob(btoa(a))")),
            ("capitals", format!("{long} while (true) a.toUpperCase()")),
            ("parts of a text", format!("{long} while (true) a.slice(1, 2)")),
            ("places in a text", format!("{long} while (true) a[5]")),
            ("words in a text", format!("{long} while (true) a.includes('y')")),
            ("splitting", format!("{long} while (true) a.split('y')")),
            ("joining", format!("{long} while (true) a + b")),
            ("the first", "const l = Array(90000).fill(1); while (true) { l.shift(); l.push(1) }".into()),
            ("sorting", "const l = Array(3000).fill(1); while (true) l.sort()".into()),
            ("an object", "const o = {}; for (let i = 0; i < 2000; i++) o['k' + i] = 1; while (true) o.k999z".into()),
            ("another way", "const o = {}; for (let i = 0; i < 2000; i++) o['k' + i] = 1; while (true) o.k999?.()".into()),
            ("its text", "const o = {}; for (let i = 0; i < 2000; i++) o['k' + i] = 1; while (true) '' + o".into()),
            ("a part of it", "const o = {}; for (let i = 0; i < 2000; i++) o['k' + i] = 1; while (true) { const {k4999} = o }".into()),
            ("the rest of it", "const o = {}; for (let i = 0; i < 2000; i++) o['k' + i] = 1; while (true) { const {k1, ...r} = o }".into()),
            ("a copy", "const o = {}; for (let i = 0; i < 2000; i++) o['k' + i] = 1; while (true) Object.assign({}, o)".into()),
            ("deleting", "const o = {}; for (let i = 0; i < 2000; i++) o['k' + i] = 1; while (true) { delete o.k4999; o.k4999 = 1 }".into()),
            ("a rest", "const l = Array(50000).fill(1); while (true) { const [a, ...b] = l }".into()),
            ("spreading", "const l = Array(50000).fill(1); while (true) [...l]".into()),
            ("a loop", "const l = Array(50000).fill(1); while (true) for (const a of l) break".into()),
            ("many arguments", "const l = Array(50000).fill(1); const f = () => 1; while (true) f(...l)".into()),
            ("a list as text", "const l = Array(50000).fill(1); while (true) '' + l".into()),
            ("a length", "const l = Array(50000).fill(1); while (true) l.length = 50000".into()),
            ("a map's walk", "const m = new Map(); for (let i = 0; i < 1000; i++) m.set(i, i); while (true) for (const a of m) break".into()),
            ("a map's keys", "const m = new Map(); for (let i = 0; i < 1000; i++) m.set(i, i); while (true) m.keys()".into()),
            ("a map each", "const m = new Map(); for (let i = 0; i < 1000; i++) m.set(i, i); while (true) try { m.forEach(null) } catch (e) {}".into()),
            ("templates", "const s = 'x'.repeat(100000); while (true) `${s}`".into()),
            ("commands", "for (let i = 0; i < 200; i++) os({do: 'x'.repeat(9)}); while (true) 1".into()),
            ("a wide file", "const s = read('l.js'); while (true) read('l.js')".into()),
            ("its keys", "const o = {}; for (let i = 0; i < 9000; i++) o['k' + i] = 1; while (true) Object.keys(o)".into()),
            ("JSON", "const l = Array(9000).fill('abc'); while (true) JSON.parse(JSON.stringify(l))".into()),
            ("calls", "const f = (a, b) => a; while (true) f(1, 2)".into()),
            ("printing", "while (true) print('hello')".into()),
        ];
        for (what, code) in slow {
            let host = files(vec![("l.js", &large)]);
            let start = worked();
            let ran = fos_app::script(&code, &host);
            assert!(ran.error.is_some());
            let nanos = (worked() - start) / host.1.get();
            println!("{what}: {nanos} ns for a step ({})", ran.error.unwrap());
            assert!(nanos < 300, "{what}: {nanos} ns for a step");
        }
    };
    std::thread::Builder::new().stack_size(2 << 20).spawn(run).unwrap().join().unwrap();
}

/// Calls everything that's built in with the worst values in every place. What is
/// added to the language later is in here by itself.
fn worst_calls() {
    let make = [
        "'x'.repeat(1000000)",
        "'é'.repeat(500000)",
        "'\"'.repeat(1000000)",
        "'1.' + '0'.repeat(397) + '1'",
        "'0.' + '0'.repeat(300) + '1234567890'.repeat(9)",
        "(() => { const l = Array(100000); l[0] = l; return l })()",
        "Array(100000).fill('ab')",
        "Array(8000).fill('x'.repeat(1000000))",
        "[1, 2, 3, 4, 5, 6, 7, 8].map(n => 'x'.repeat(900000) + n)",
        "(() => { const o = {}; for (let i = 0; i < 2000; i++) o['k' + i] = i; return o })()",
        "(() => { const o = {}; for (let i = 0; i < 9; i++) o['x'.repeat(900000) + i] = i; return o })()",
        "(() => { const m = new Map(); for (let i = 0; i < 500; i++) m.set(i, i); return m })()",
        "() => 'x'.repeat(100000)",
        // Small objects take far more room as JSON.
        "(() => { let o = {a: 0}; for (let i = 0; i < 30; i++) o = {a: o}; return Array(24).fill(Array(1000).fill(o)) })()",
        "new Date(5)",
    ];
    // The thing itself, among small things, and as lists of arguments.
    let given = ["", "v", "'a', v", "...l", "50000, v, v"];
    let ops = [
        "v + v", "`${v}${v}`", "`${l}`", "v === v", "v < v", "v == l", "[...l, ...l]", "({...v})", "o[v] = 1", "delete o[v]",
        "delete v.zz", "v.zz", "v[v]", "v in o", "+v", "v * v", "v - v - v - v - v - v - v - v - v - v", "typeof v", "v.length", "({[v]: v})", "for (const x of v) break",
        "for (const x in v) break", "const {a, ...r} = v", "const {[v]: a, ...r} = o", "const [a, ...r] = v", "throw v", "v.a = 1", "v[5] = 1",
    ];
    let one = |make: &str| {
        let first = format!("const v = {make}, o = {{a: 1}}; const l = Array.isArray(v) ? v : Array(3000).fill(v);");
        let made = timed(&format!("{first} now()"), 0).1;
        let worst = |what: &str| {
            let code = format!("{first} while (now() < 10) try {{ {what} }} catch (e) {{}}");
            within_limits(&code, made);
        };
        for (kind, name) in fos_app::built_in() {
            let on: &[&str] = match kind {
                "" => &[""],
                "list" => &["v.", "[1, 2, 3]."],
                "text" => &["v.", "'xaxa'."],
                "number" => &["(5.5)."],
                "table" => &["v.", "new Set([v])."],
                "date" => &["new Date(5)."],
                "function" => &["(() => 1)."],
                "object" => &["v.", "({a: v})."],
                _ => &["true."],
            };
            on.iter().for_each(|on| given.iter().for_each(|given| worst(&format!("{on}{name}({given})"))));
        }
        ops.iter().for_each(|op| worst(op));
    };
    std::thread::scope(|s| make.iter().for_each(|make| drop(s.spawn(move || one(make)))));
}

/// What leaves an app is copied and written as text by others, so all of it has a limit.
#[test]
fn only_so_much_comes_out() {
    let limited = |code: &str, input: Option<Input>, with: &str| {
        let mut error = String::new();
        let most = used(|| {
            let code = format!("const k = 'x'.repeat(1000000), odd = '\\u0001'.repeat(1000000); let state = {{l: 0}}; function view() {{ return ['x'] }}\n{code}");
            error = match App::start(&code, &Value::Null, &Nothing) {
                Ok((mut app, _)) => input.and_then(|i| app.input(&Nothing, i).err()).unwrap_or_default(),
                Err(e) => e,
            };
        });
        assert!(error.contains(with), "{error}: {code}");
        assert!(most < 100, "{most} MB: {code}");
    };
    let run = || Some(Input::Run { action: "big".into(), with: Value::Null });
    let key = || Some(Input::Key("a".into()));
    for list in ["Array(20).fill(k)", "Array(40).fill(odd)", "Array(40000).fill({a: 0})"] {
        limited(&format!("const actions = {{big: {{about: 'b', run() {{ return {list} }}}}}}"), run(), "too l");
        limited(&format!("function key() {{ os({{do: 'file.list', l: [k, odd, {list}]}}) }}"), key(), "too l");
        // Nobody asked for that.
        limited(&format!("function event() {{ return {list} }}"), Some(Input::Event(json!({}))), "");
    }
    // What went wrong may quote names of its own.
    let actions = "const actions = {[k]: {run() { return 1 }}}";
    limited(actions, None, "needs a text `about`");
    for code in [actions, "const o = {}; o[k]()", "null[k]", "throw new Error(k)", "const actions = {a: {about: 'a', run() {}}}; k.b.c"] {
        let e = App::start(&format!("const k = 'x'.repeat(1000000); {code}; function view() {{ return ['x'] }}"), &Value::Null, &Nothing).err().unwrap();
        assert!(e.len() < 1200, "{} bytes: {code}", e.len());
    }
    let name = "n".repeat(200_000);
    let twice = format!("import './b'\nconst {name} = 1");
    for code in [format!("let {name} {name}"), format!("import {{{name}}} from './b'"), twice, format!("import '{name}'")] {
        let other = if code.contains("= 1") { format!("const {name} = 2") } else { String::new() };
        let host = files(vec![("b.js", &other)]);
        let e = fos_app::bundle("a.js", &code, &host).unwrap_err();
        assert!(e.len() < 1200, "{} bytes: {e:.300}", e.len());
    }
    // Nor does what is on a button.
    let button = |l: &str| format!("let on = 0; function key() {{ on = 1 }} function view() {{ return on ? [{{type: 'button', label: 'b', action: {{do: 'file.list', l: {l}}}}}] : ['x'] }}");
    for list in ["Array(20).fill(k)", "Array(40).fill(odd)"] {
        let most = used(|| {
            let code = format!("const k = 'x'.repeat(1000000), odd = '\\u0001'.repeat(1000000);\n{}", button(list));
            let (mut app, _) = App::start(&code, &Value::Null, &Nothing).unwrap();
            app.input(&Nothing, Input::Key("a".into())).unwrap();
            assert!(app.view(&Nothing).unwrap_err().contains("too l"), "{list}");
        });
        assert!(most < 100, "{most} MB: {list}");
    }
    // What is typed goes in many places, or is written with six letters for each.
    for (places, typed) in [(2000, "x".repeat(100_000)), (200_000, "x".repeat(1000)), (1, "\u{1}".repeat(5_000_000))] {
        let press = Press { button: Some("b".into()), form: fos_json::from_value(json!({"a": typed})).unwrap(), ..Default::default() };
        let code = format!("function view() {{ return [{{type: 'button', label: 'b', action: {{do: 'file.read', path: '{{{{a}}}}'.repeat({places})}}}}] }}");
        limited(&code, Some(Input::Press(press)), if places == 1 { "too l" } else { "too much was typed" });
    }
    // Many together may be as much as one.
    limited("function key() { for (let i = 0; i < 18; i++) os({do: k}) }", key(), "too many commands at once");
    // What it gave when it started, or for the screen, isn't part of that.
    let many = "for (let i = 0; i < 15; i++) os({do: 'x'.repeat(400000)})";
    let (mut app, _) = App::start(&format!("{many}; function key() {{ {many} }} function view() {{ {many}; return [{{type: 'button', label: 'b', action: key}}] }}"), &Value::Null, &Nothing).unwrap();
    for input in [key().unwrap(), Input::Press(Press { button: Some("b".into()), ..Default::default() })] {
        assert_eq!(app.input(&Nothing, input).unwrap().commands.len(), 15);
    }
    // A function on a button is an object there.
    let most = used(|| {
        let (app, _) = App::start("const f = () => 1; function view() { return [{type: 'button', label: 'b', action: Array(60000).fill(f)}] }", &Value::Null, &Nothing).unwrap();
        assert!(app.view(&Nothing).is_err());
    });
    assert!(most < 40, "{most} MB");
    // Nor does an error say all of what is wrong.
    let (app, _) = App::start("function view() { return [{type: 'x'.repeat(1000000)}] }", &Value::Null, &Nothing).unwrap();
    assert!(app.view(&Nothing).unwrap_err().len() < 1000);
    limited("function key() { state.l = Array(60).fill(odd) }", key(), "too much memory");
    limited("state.l = Array(60).fill(odd)", None, "too much memory");
    limited("const f = () => 1, actions = {}; for (let i = 0; i < 2000; i++) actions['a' + i] = {about: k, run: f}", None, "take more than 64 KiB");
    limited("const actions = {}, n = k.slice(0, 10000); for (let i = 0; i < 40; i++) actions[n + i] = {about: '', run() {}}", None, "take more than 64 KiB");
}

/// Files that import each other are all held at once, so they are counted before that.
#[test]
fn long_files_are_not_all_read() {
    let names: String = (0..40_000).map(|i| format!("z{i},")).collect();
    let file = |n: usize| (format!("f{n}.js"), format!("import './f{}.js'; export let {}y", n + 1, names.replace('z', &format!("z{n}_")).chars().take(250_000).collect::<String>()));
    let all: Vec<_> = (1..60).map(file).collect();
    let host = files(all.iter().map(|(path, code)| (&**path, &**code)).collect());
    let most = used(|| assert!(fos_app::bundle("f0.js", &file(0).1, &host).unwrap_err().contains("too much code")));
    assert!(most < 160, "{most} MB");
    // In code that was put together, each import looks for its file among the names in it.
    let named = format!("//# file {}a\n", "x/".repeat(100));
    let made = fos_app::bundle("", &format!("{named}import './a'"), &files(vec![]));
    assert!(made.unwrap_err().contains("only for code that was put together"));
}

/// Text that is much larger than code may be is never read as code.
#[test]
fn only_so_much_is_read() {
    let host = files(vec![]);
    for start in ["", "//# file a\n"] {
        let code = format!("{start}function f() {{ return\n{} }} function view() {{ return ['x'] }}", ";".repeat(1_000_000));
        let most = used(|| {
            assert!(fos_app::script(&code, &host).error.unwrap().contains("too much code"));
            assert!(fos_app::bundle("", &code, &host).unwrap_err().contains("too much code"));
            assert!(fos_app::Program::new(&code, 0, &host).err().unwrap().contains("too much code"));
        });
        assert!(most < 160, "{most} MB");
    }
}

/// How much memory code takes once it's read is never more than it says.
#[test]
fn room_is_enough() {
    for dense in [";", "{;}", "{}", "0;", "a;", "a => a;", "() => {};", "({a});", "f(f);", "[a];", "!a;", "a ? a : a;", "`${0}`;", "'';", "a.b;", "{let [,,,,a] = [];}", "for(;;);", "try{}catch(a){}", "switch(0){case 0:}", "[a] = [];", "if(0);else;", "function g(){}"] {
        let code = format!("let a; function f() {{ return\n{} }} function view() {{ return [] }}", dense.repeat(100_000 / dense.len()));
        let before = held();
        let program = fos_app::Program::new(&code, 0, &Nothing).unwrap();
        let took = held() - before;
        assert!(took <= program.room() as isize, "{dense} takes {took} bytes, not {}", program.room());
        println!("{dense} {took} of {}", program.room());
    }
    for constant in ["Array(20).fill('x'.repeat(1000000))", "Array(20000).fill(0)", "Array(300).fill(0).map(() => Array(100).fill({a: 0}))", "Array(20000).fill(0).map(() => ({a: 0}))", "new Set(Array(500).fill(0).map((x, i) => i))"] {
        let before = held();
        let program = fos_app::Program::new(&format!("const l = {constant}; function view() {{ return [] }}"), 0, &Nothing).unwrap();
        let took = held() - before;
        assert!(took <= program.room() as isize, "{constant} takes {took} bytes, not {}", program.room());
        println!("{constant} {took} of {}", program.room());
    }
}

/// Reading one takes about as long as other steps do, but there can be two in each.
#[test]
fn long_numbers_are_paid_for() {
    let steps = |make: &str| {
        let host = Files(vec![], Default::default());
        assert_eq!(fos_app::script(&format!("const n = {make}; for (let i = 0; i < 1000; i++) n - n"), &host).error, None);
        host.1.get()
    };
    assert!(steps("'0.' + '0'.repeat(300) + '1234567890'.repeat(9)") > steps("'0.5'") + 2 * 1000 * 40);
}

/// Letters that JSON writes with six take far longer than others, and all are looked at.
#[test]
fn measuring_is_paid_for() {
    let host = Files(vec![], Default::default());
    let ran = fos_app::script("const k = '\\u0001'.repeat(345000); for (let i = 0; i < 10; i++) os({l: k})", &host);
    assert_eq!(ran.error, None);
    assert!(host.1.get() > 10 * 6 * 345_000 / 64, "{}", host.1.get());
}

/// A text inside a list becomes a text on the way, and costs as much as one that was.
#[test]
fn made_texts_are_paid_for() {
    let steps = |of: &str| {
        let host = files(vec![]);
        let code = format!("const k = 'İ'.repeat(100000), l = [k]; for (let i = 0; i < 20; i++) 'a'.localeCompare({of})");
        assert_eq!(fos_app::script(&code, &host).error, None);
        host.1.get()
    };
    assert!(steps("l") > steps("k"));
    // Looking letters up takes longer than anything else that goes over them.
    let calls = |what: &str| {
        let host = files(vec![]);
        let code = format!("const k = 'Σ'.repeat(100000); for (let i = 0; i < 50; i++) {{ {what} }}");
        assert_eq!(fos_app::script(&code, &host).error, None);
        host.1.get()
    };
    for what in ["k.toLowerCase()", "k.toUpperCase()", "k.localeCompare('a')", "'a'.localeCompare(k)"] {
        assert!(calls(what) > calls("k.includes('a')") + 50 * 200_000 / 5, "{what}");
    }
}

/// Every kind of code, very long, and run again and again. Lists in code can only
/// be read by paying for them, see `Many` in parse.rs: this checks the price.
#[test]
fn long_code_is_paid_for() {
    let n = 20_000;
    // As much as code may have.
    let many = |part: &str| part.repeat(n.min(220_000 / part.len()));
    let of = |before: &str, part: &str, after: &str| format!("{before}{}{after}", many(part));
    let name = "x".repeat(60_000);
    let nested = |inner: &str| format!("{}{inner}{}", "{ let a = 1; ".repeat(100), "}".repeat(100));
    let code = [
        (of("function f() { return", ";", "}"), "f()".to_string()),
        (of("function f() { return\n", "z\n", "}"), "f()".into()),
        (of("function f() {", ";", "}"), "f()".into()),
        (of("function f() {", "function g() {}", "}"), "f()".into()),
        (of("function f(", "z,", "a) {}"), "f()".into()),
        (of("function f(", "z = 1,", "a) {}"), "f()".into()),
        (of("function f(", "z,", "...a) {}"), "f(...l)".into()),
        (of("const f = (", "[],", "a) => a"), "try { f(l) } catch (e) {}".into()),
        (String::new(), of("if (0) {", ";", "}")),
        (String::new(), of("if (1) {", ";", "}")),
        (String::new(), of("a: {", "z;", "break a }")),
        (String::new(), of("try {", ";", "} finally { }")),
        (String::new(), of("try { throw 1 } catch (e) { throw 2;", ";", "}")),
        (String::new(), of("let ", "z,", "z")),
        (String::new(), of("let ", "z = 1,", "z")),
        (String::new(), of("let [", ",", "a] = l")),
        (String::new(), of("[", "z,", "z] = l")),
        (String::new(), of("[", "z = 1,", "z] = []")),
        (String::new(), of("[", "o.a,", "z] = l")),
        (String::new(), of("({", "a: z,", "a: z} = o)")),
        (String::new(), of("const {", "a: z,", "...r} = o")),
        (String::new(), of("for (const [", ",", "a] of [l, l]) break")),
        (String::new(), of("switch (1) { case 1:", "case 1:", "}")),
        (String::new(), of("switch (1) {", "case 2:", "}")),
        (String::new(), of("switch (1) {", "default:", "}")),
        (String::new(), of("switch (1) { case 1: break; ", ";", "}")),
        (String::new(), of("`", "${z}", "`")),
        (String::new(), of("[", "z,", "z]")),
        (String::new(), of("[", "...e,", "z]")),
        (String::new(), of("({", "a: z,", "})")),
        (String::new(), of("({", "...o,", "})")),
        (String::new(), of("({", "[z]: z,", "})")),
        (String::new(), of("(", "z,", "z)")),
        (String::new(), of("Math.max(", "z,", "z)")),
        (String::new(), of("new Set(", "z,", "z)")),
        (String::new(), of("o.a?.(", "z,", "z)")),
        (String::new(), of("for (let i = 0; i < 2; i++) {", ";", "}")),
        (String::new(), of("for (const i of [1, 2]) {", ";", "}")),
        (of("let ", "z,", "z; ") + "let fs", format!("for (let {} i = 0; i < 2; i++) {{ fs = () => i }}", (0..n).map(|n| format!("v{n},")).collect::<String>())),
        (String::new(), format!("try {{ {name} }} catch (e) {{}}")),
        (String::new(), format!("try {{ {name}() }} catch (e) {{}}")),
        (String::new(), format!("try {{ {name} = 1 }} catch (e) {{}}")),
        (String::new(), format!("try {{ z.{name}() }} catch (e) {{}}")),
        (String::new(), format!("try {{ z.{name}.b }} catch (e) {{}}")),
        (String::new(), format!("typeof {name}; o.{name}; o.{name} = 1; l.{name}")),
        (String::new(), format!("{name}: for (;;) {{ break {name} }}")),
        (String::new(), format!("try {{ new {name}() }} catch (e) {{}}")),
        (String::new(), nested("z; z; z; z; z; z; z; z; z")),
        (String::new(), nested("Math; Math; Math; Math; Math; Math")),
    ];
    let one = |(before, again): &(String, String)| {
        let first = format!("const o = {{a: 1}}, l = Array({n}), e = []; {{ let z = 1; {before}\n");
        let made = timed(&format!("{first} while (now() < 0) try {{ {again} }} catch (e) {{}} }}"), 0).1;
        within_limits(&format!("{first} while (now() < 10) try {{ {again} }} catch (e) {{}} }}"), made);
    };
    std::thread::scope(|s| code.chunks(8).for_each(|some| drop(s.spawn(move || some.iter().for_each(one)))));
}

/// Short code can be slow too, if something in it is read again for each level that
/// it's in. So this puts everything that can hold other code into everything else.
#[test]
fn deep_code_is_paid_for() {
    let parts = [
        ("for (let [a = () => {", "}] = []; ;) break;"),
        ("for (const [a = () => {", "}] of []) break;"),
        ("for (const {a = () => {", "}} of []) break;"),
        ("for (let a = () => {", "}; ;) break;"),
        ("for (a = () => {", "}; ;) break;"),
        ("for (;; (() => {", "})()) break;"),
        ("let {[(() => {", "})()]: b} = 0;"),
        ("let {a: b = () => {", "}} = 0;"),
        ("let {a: {b = () => {", "}}} = 0;"),
        ("let {b = () => {", "}} = 0;"),
        ("let [[[b = () => {", "}]]] = 0;"),
        ("let a = 1, b = () => {", "};"),
        ("(a = () => {", "}) => 1;"),
        ("((((((a = () => {", "}))))));"),
        ("(([a = () => {", "}]) => 1);"),
        ("(({a = () => {", "}}) => 1);"),
        ("(({[() => {", "}]: b}) => 1);"),
        ("[a = () => {", "}] = [];"),
        ("({a: b = () => {", "}} = {});"),
        ("({a = () => {", "}} = {});"),
        ("[[[b = () => {", "}]]] = [];"),
        ("({a: () => {", "}, b: {c: 1}});"),
        ("({a() {", "}});"),
        ("function f(a = () => {", "}, ...[b]) {}"),
        ("function f() {", "}"),
        ("a ? b : (() => {", "})();"),
        ("a = b = c = () => {", "};"),
        ("a?.b?.[() => {", "}]?.();"),
        ("-(!(() => {", "}));"),
        ("`${`${(() => {", "})()}`}`;"),
        ("switch (() => {", "}) { case 1: default: }"),
        ("switch (1) { case () => {", "}: }"),
        ("try {", "} catch ({a}) {} finally {}"),
        ("try {} catch ({a = () => {", "}}) {}"),
        ("if (() => {", "}) {} else {}"),
        ("if (1) {} else {", "}"),
        ("a: b: {", "}"),
        ("do {", "} while (0);"),
        ("while (0) {", "}"),
        ("new Set(() => {", "});"),
        ("return () => {", "};"),
    ];
    let read = |code: &str| {
        let host = Files(vec![], Default::default());
        let start = worked();
        let mut error = None;
        // It's only read, since the whole is in a function.
        let most = used(|| error = fos_app::script(code, &host).error);
        let nanos = worked() - start;
        assert!(error.as_ref().is_none_or(|e| e.contains("nested too deeply") || e.contains("split it up")), "{error:?}: {code}");
        nanos < 3_000_000 + cost::STEP * host.1.get() && most < 100
    };
    let mut slow = vec![];
    for (n, a) in parts.iter().enumerate() {
        for b in &parts[n..] {
            // Something long that is read again only once for each level is slow too.
            if a.0 == b.0 {
                let long = ";;".repeat(60_000);
                let codes = [50, 20, 8].map(|n| format!("function all() {{ {}{long}{} }}", a.0.repeat(n), a.1.repeat(n)));
                if let Some(code) = codes.iter().find(|code| !(0..4).any(|_| read(code))) {
                    slow.push(format!("long code in {} times {} …", code.matches(a.0).count(), a.0));
                }
            }
            // First a little, or what is slow would take forever.
            for levels in [6, 8, 12, 50] {
                let code = format!("function all() {{ {}{} }}", [a.0, b.0].concat().repeat(levels), [b.1, a.1].concat().repeat(levels));
                if !(0..4).any(|_| read(&code)) {
                    slow.push(format!("{levels} times {} … and {} …", a.0, b.0));
                    break;
                }
            }
        }
    }
    assert!(slow.is_empty(), "{} are slow: {slow:#?}", slow.len());
}

/// What an app leaves in its variables is saved and loaded around every input,
/// and what it shows is made into components.
#[test]
fn large_apps_are_paid_for() {
    let own = ["state = {}; state[k] = {}; state.l = Array(150).fill(state[k])", "state = {}; state[k] = {}; state.l = Array(100000).fill(state[k])"];
    let apps = [
        "const x = {}; x[k] = x; state = Array(9000).fill(x)",
        "let x = {}; const top = x; for (let i = 0; i < 40; i++) { x[k + i] = {}; x = x[k + i] } state = [top, Array(9000).fill(x)]",
        "state = Array(100000).fill('ab')",
        "state = Array(9000).fill('x'.repeat(1000000))",
        "state = Array(60000).fill(0).map(a => ({a}))",
        "state = Array(60000).fill(state)",
        "const x = Array(100000); state = [x, x, x, x, x, x]",
        "state = new Map(); for (let i = 0; i < 2000; i++) state.set({i}, k)",
        "state = {}; for (let i = 0; i < 2000; i++) state['k' + i] = i",
        "for (let i = 0; i < 2000; i++) state.old['k' + i] = i",
        "state = {}; state[k] = () => 1",
        "actions[k]()",
        "throw {name: 'Error', message: k}",
        // Many changes under a long name.
        "state = {[k.slice(0, 60000)]: Array(20000).fill(state.old ? 0 : 1)}",
        "state = state.old ? {[k.slice(0, 60000)]: Array(20000).fill(0)} : {[k.slice(0, 60000)]: Object.values(state)[0].map((x, i) => i % 3 ? x : x + 1)}",
    ];
    let views = [
        "Array(100000).fill({type: 'text', text: 'a'})",
        "Array(90000).fill('a')",
        "[...'x'.repeat(90000)]",
        "Array(40).fill(k)",
        "Array(3000).fill({type: 'button', label: 'a', action: () => 1})",
        "Array(8000).fill({type: k})",
        "({type: 'canvas', width: 100, height: 100, shapes: Array(100000).fill({rect: [1, 2, 3, 4]})})",
        "Array(9000).fill(Array(10).fill('a'))",
        "Array(3000).fill([[[[['a']]]]])",
        "({[k]: k})",
    ];
    let mut last = String::new();
    // A few times, for the same reason as in `within_limits`.
    let mut fine = |what: &str, host: &Files, run: &mut dyn FnMut()| {
        let fine = (0..4).any(|_| {
            host.1.set(0);
            let start = worked();
            let most = used(&mut *run);
            let nanos = worked() - start;
            last = format!("{what}: {} ms and {most} MB for {} steps", nanos / 1_000_000, host.1.get());
            nanos < 1_000_000 + 300 * host.1.get() && most < 200
        });
        assert!(fine, "{last}");
    };
    for what in views {
        for size in [10, 1_000_000] {
            let host = Files(vec![], Default::default());
            let code = format!("const k = 'x'.repeat({size}); function view() {{ return {what} }}");
            let (app, _) = App::start(&code, &Value::Null, &host).unwrap();
            fine(what, &host, &mut || drop(app.view(&host)));
        }
    }
    for what in own.iter().chain(&apps) {
        for size in [10, 10_000, 1_000_000] {
            let old: String = (0..2000).map(|n| format!("k{n}: {n},")).collect();
            let code = format!("const k = 'x'.repeat({size}); let state = {{old: {{{old}}}}}; function key() {{ {what} }} function view() {{ return ['x'] }}");
            let host = Files(vec![], Default::default());
            let (mut app, _) = App::start(&code, &Value::Null, &host).unwrap();
            // Twice, since the second starts from what the first one left.
            for _ in 0..2 {
                let before = app.vars.clone();
                fine(&format!("{size}, {what}"), &host, &mut || drop(app.input(&host, Input::Key("a".into()))));
                // What changed is kept in the log, so it can't be much larger than all of it.
                let mut changes = vec![];
                let all = fos_app::size(&before) + fos_app::size(&app.vars);
                assert!(used(|| changes = diff(&before, &app.vars)) < 20 + ((8 * all as isize) >> 20), "{size}, {what}");
                assert!(fos_json::to_string(&changes).len() < 200_000 + 2 * all, "{size}, {what}");
                let mut after = before;
                apply(&mut after, &changes);
                assert!(after == app.vars, "{size}, {what}");
            }
        }
    }
}

fn within_limits(code: &str, made: u64) {
    // Some things cost more just once, such as a list that has to move. So what
    // looks slow gets more and more time: work that isn't counted stays slow.
    let mut last = String::new();
    for time in [2_000_000, 8_000_000, 30_000_000] {
        let (nanos, steps, most) = timed(code, time);
        assert!(steps >= made, "this isn't code: {}", &code[code.len().saturating_sub(200)..]);
        let steps = steps - made;
        if nanos < time / 2 + cost::STEP * steps && most < 200 {
            return;
        }
        last = format!("{} ms and {most} MB for {steps} steps", nanos / 1_000_000);
    }
    panic!("{last}: {} … {}", code.chars().take(400).collect::<String>(), code.chars().rev().take(80).collect::<Vec<_>>().iter().rev().collect::<String>());
}

/// Nanoseconds since the first `now()` in the code, all steps, and the most memory in MB.
fn timed(code: &str, time: u64) -> (u64, u64, isize) {
    struct Clock(Cell<u32>, Cell<Option<u64>>, Cell<u64>, u64);
    impl Host for Clock {
        /// 10 when it has been long enough. The first to ask is the machine, before it starts.
        fn now(&self) -> u64 {
            self.0.set(self.0.get() + 1);
            if self.0.get() == 2 {
                self.1.set(Some(worked()));
            }
            self.1.get().is_some_and(|start| worked() - start >= self.3) as u64 * 10
        }
        fn read(&self, _: &str) -> Option<String> {
            Some("x".repeat(200_000))
        }
        fn files(&self) -> Vec<String> {
            (0..2000).map(|n| format!("f{n}")).collect()
        }
        fn spent(&self, steps: u64) {
            self.2.set(self.2.get() + steps);
        }
    }
    let host = Clock(Cell::new(0), Cell::new(None), Cell::new(0), time);
    let mut ran = Default::default();
    let most = used(|| ran = fos_app::script(code, &host));
    // Without a word from the code there was none.
    assert!(host.0.get() > 1 || ran.error.is_some_and(|e| e.contains("too")), "this isn't code: {}", code.chars().take(300).collect::<String>());
    let took = host.1.get().map_or(0, |start| worked() - start);
    (took, host.2.get(), most)
}

/// What is small from outside can't take more memory than a machine with 512 MB can spare.
#[test]
fn nothing_fills_the_memory() {
    struct Outside(String);
    impl Host for Outside {
        fn now(&self) -> u64 { 0 }
        fn read(&self, _: &str) -> Option<String> { Some(self.0.clone()) }
        fn files(&self) -> Vec<String> { vec![] }
        fn spent(&self, _: u64) {}
    }
    let large = 5 << 20;
    let of = |piece: &str| piece.repeat(large / piece.len());
    // Each stops while it's read. By the time that all of it is there, it's too late.
    for json in [format!("[{}0]", of("0,")), format!("[{}0]", of("[],")), format!("[{}0]", of("{\"a\":0},")), format!("[{}0]", of("[0,0,0],")), format!("{{{}\"b\":0}}", of("\"a\":0,"))] {
        let host = Outside(json);
        let code = "let a = JSON.parse(read('x')); function view() { return [] }";
        let used = used(|| assert!(App::start(code, &Value::Null, &host).is_err_and(|e| e.contains("took too long"))));
        assert!(used < 160, "{used} MB for {}", &host.0[..20]);
    }
    let nested = format!("let a = {}1{}; function view() {{ return [] }}", "`${".repeat(100), "}`".repeat(100));
    for code in [of(";"), of("a,"), of("a=1;"), of("`${1}`;"), of("a.b;")] {
        let used = used(|| assert!(App::start(&code, &Value::Null, &Nothing).is_err_and(|e| e.contains("too much code"))));
        assert!(used < 160, "{used} MB for {}", &code[..20]);
    }
    let nested = nested.replace('1', &format!("'{}'", of("x")));
    assert!(used(|| drop(App::start(&nested, &Value::Null, &Nothing))) < 160);
    // What is kept of an app takes more than its text, most of all what is there many times.
    let same = "let o = {}, l = [1, 2, 3, 4, 5].map(() => Array(40000).fill(o)); function view() { return [] }";
    let most = used(|| assert!(App::start(same, &Value::Null, &Nothing).is_err_and(|e| e.contains("too much memory"))));
    assert!(most < 160, "{most} MB");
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
    // Many small values by what they take in memory, and the same with every compiler.
    assert_eq!(fos_app::size(&json!(vec![0; 100])), 101 * 32 / 16);
    let keys = |n: u32| Value::Object((0..n).map(|k| (format!("{k:x}"), json!(0))).collect());
    for tiny in [json!(vec![0; 1 << 20]), keys(1 << 18), json!(vec![keys(1); 1 << 17])] {
        let used = used(|| drop(tiny.clone())) as usize;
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

/// However many ways there are to use it, and whichever of them is slow.
#[test]
fn trying_out_stops() {
    let work = "for (let i = 0; i < 100000; i++) {}";
    let asks = "for (let i = 0; i < 20; i++) os({do: 'web.request', url: 'https://a.test', tag: 't' + i});";
    for slow in [
        format!("{asks} function event(e) {{ {work} }} function view() {{ return ['x'] }}"),
        format!("{asks} function event(e) {{}} function view() {{ {work} return ['x'] }}"),
        format!("function tick() {{ {work} }} function view() {{ {work} return ['x'] }}"),
        format!("function key() {{ {work} }} function view() {{ {work} return ['x'] }}"),
        format!("function view() {{ {work} return Array(24).fill(0).map((x, i) => ({{type: 'button', label: 'b' + i, action: () => {{ {work} }}}})) }}"),
    ] {
        let host = Files(vec![], Default::default());
        try_out(&slow, &Value::Null, &host, &|_| Ok(())).unwrap();
        assert!(host.1.get() < 15_000_000, "{} steps: {slow}", host.1.get());
    }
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

    // The same for code in files, which import each other and pretend to be put together.
    let lines = ["import {a} from './b.js'", "import {b, a} from \"../c\"", "import './b'", "import 'c'", "import ''", "import {", "/*", "`", "//# file b.js", "//# file ", "export const a = 1", "export function b() { return a }", "export let {a, c: [b]} = {a: 1, c: [2]}", "let a = 2", "let d", "", "", "print(a, b)", "é", "\r"];
    let (mut made, mut refused) = (0, 0);
    for _ in 0..40_000 {
        let mut file = || (0..next(6)).map(|_| lines[next(lines.len())].to_string() + "\n").collect::<String>();
        let (main, b, c, d) = (file(), file(), file(), file());
        let host = files(vec![("b.js", &b), ("c.js", &c), ("d/b.js", &d)]);
        for path in ["", "x/", "x/m.js", "b.js"] {
            match fos_app::bundle(path, &main, &host) {
                Ok(whole) => {
                    made += (whole != main) as u32;
                    // Putting it together again changes nothing.
                    if whole != main {
                        assert_eq!(fos_app::bundle(path, &whole, &host).as_ref(), Ok(&whole), "{main}");
                    }
                    let _ = fos_app::script(&whole, &host);
                }
                Err(_) => refused += 1,
            }
        }
    }
    assert!(made > 1000 && refused > 1000, "{made} were put together, {refused} refused");
}

struct Files<'a>(Vec<(&'a str, &'a str)>, std::cell::Cell<u64>);
fn files<'a>(files: Vec<(&'a str, &'a str)>) -> Files<'a> {
    Files(files, Default::default())
}
impl Host for Files<'_> {
    fn now(&self) -> u64 {
        1_798_365_600_000
    }
    fn read(&self, path: &str) -> Option<String> {
        self.0.iter().find(|(p, _)| *p == path).map(|(_, c)| c.to_string())
    }
    fn files(&self) -> Vec<String> {
        self.0.iter().map(|(p, _)| p.to_string()).collect()
    }
    fn spent(&self, steps: u64) {
        self.1.set(self.1.get() + steps);
    }
}

#[test]
fn code_in_several_files() {
    let ok = files(vec![
        ("apps/a/size.js", "export const W = 3, H = 4;\nconst hidden = 1;"),
        ("apps/a/lib/area.js", "import {W, H} from '../size.js'\n\nexport function area() { return W * H }\nexport function boom() { return nothing }"),
    ]);
    let main = "import {area, boom} from \"./lib/area\";\nimport {W,} from \"/apps/a/size.js\";\nprint(area(), W, {a: [1]});";
    let whole = fos_app::bundle("apps/a/main.js", main, &ok).unwrap();
    let ran = fos_app::script(&whole, &ok);
    assert_eq!((ran.printed.as_str(), ran.error), ("12 3 {\"a\":[1]}\n", None));
    // Errors say which file they're in, by its own lines.
    let whole = fos_app::bundle("apps/a/main.js", &format!("{main}\nboom()"), &ok).unwrap();
    assert_eq!(fos_app::script(&whole, &ok).error.unwrap(), "apps/a/lib/area.js line 4: nothing isn't defined");
    // What was put together once stays as it is.
    assert_eq!(fos_app::bundle("", &whole, &files(vec![])).unwrap(), whole);
    // It can't quietly get another file with the same name, wherever the first ones were.
    for folder in ["", "apps/", "apps/b/"] {
        let whole = fos_app::bundle(folder, "import {W} from '/apps/a/size.js';\nimport {H} from '/apps/a/size.js'; print(W, H)", &ok).unwrap();
        assert_eq!(fos_app::bundle("else.js", &whole, &files(vec![])).as_ref(), Ok(&whole));
        for other in ["./size.js", "/apps/b/size.js", "a/size.js", "../../../size"] {
            let e = fos_app::bundle("", &whole.replacen("/apps/a/size.js", other, 1), &ok).unwrap_err();
            assert!(e.contains("line 1: this code was put together"), "{e}");
        }
    }
    let near = fos_app::bundle("apps/a/", "import {W} from './size.js'; print(W)", &ok).unwrap();
    assert_eq!(fos_app::bundle("", &near, &files(vec![])).as_ref(), Ok(&near));
    // Alone it isn't touched at all.
    assert_eq!(fos_app::bundle("x.js", "print(1)", &ok).unwrap(), "print(1)");

    let wrong = |main: &str, files: Files, with: &str| {
        let e = fos_app::bundle("m.js", main, &files).unwrap_err();
        assert!(e.contains(with), "{e}");
    };
    wrong("import {hidden} from './s.js'", files(vec![("s.js", "const hidden = 1")]), "m.js line 1: s.js doesn't export hidden");
    wrong("\nimport './no.js'", files(vec![]), "m.js line 2: there's no file no.js");
    wrong("import '../../x.js'", files(vec![("x.js", "")]), "above the top");
    wrong("import './s.js'; let a = 1", files(vec![("s.js", "let a = 2")]), "a is declared in both");
    wrong("import './s.js'", files(vec![("s.js", "\n\n(")]), "s.js line 3");
    wrong("import './s.js'; let b", files(vec![("s.js", "let a /* oops")]), "missing its */");
    wrong("import x from './s.js'", files(vec![("s.js", "")]), "write imports as");
    wrong("import {a} from './s.js'", files(vec![("s.js", "export const a = 1\n//# file b.js\n")]), "which is only for");
    wrong("export default 1", files(vec![]), "only `export function`");
    wrong("import {q} from './s.js'; let p", files(vec![("s.js", "export const {p, r: [q]} = {}")]), "p is declared in both");
    // They may import each other.
    let round = files(vec![("b.js", "import {a} from './a.js'; export function b() { return 1 }"), ("a.js", "import {b} from './b.js'; export function a() { return b() }")]);
    let whole = fos_app::bundle("m.js", "import {a} from './a.js'; print(a())", &round).unwrap();
    assert_eq!(fos_app::script(&whole, &round).printed, "1\n");
}

/// The code in a text is read like any other, however it's nested.
#[test]
fn code_in_texts() {
    let run = |code: &str| fos_app::script(code, &Nothing);
    let code = r"const a = 1, o = {b: {c: 2}};
print(`${a}`, `x${a}y${ {a: 3}.a }z`, `${`${`${a + 1}`}!`}?`, `}{$a \${a} \``, `${'}`${'}`);
print(`${ /* } ` */ [1, 2].map(n => { return `<${n}>` }).join('') // }
}`, `${o.b.c}${(() => { const {b: {c}} = o; return `${c}}` })()}`, `a
b` + `c`, `${4}` / 2)";
    let ran = run(code);
    assert_eq!((ran.printed.as_str(), ran.error), ("1 x1y3z 2!? }{$a ${a} ` }`${\n<1><2> 22} a\nbc 2\n", None));
    let wrong = |code: &str, why: &str| assert_eq!(run(code).error.as_deref(), Some(why), "{code}");
    wrong("\n`a${}b`", "line 2: unexpected }");
    wrong("`a${1 2}b`", "line 1: unexpected 2 inside ${ }");
    wrong("`a\n${1;}b`", "line 2: unexpected ; inside ${ }");
    wrong("\n`a${1", "line 2: a ${ is missing its }");
    wrong("\n`a${1}b\n", "line 2: a text is missing its closing `");
    wrong("`${(1}`", "line 1: expected ) but found }");
    wrong("`a\n\n${1}\n${no}`", "line 4: no isn't defined");
}

#[test]
fn scripts_are_held_in() {
    let run = |code: &str| fos_app::script(code, &Nothing);
    let ran = run("for (const l of read('a.txt').split('\\n')) os({do: 'file.write', path: l, content: l}); print(files())");
    assert_eq!((ran.commands.len(), ran.printed.as_str()), (2, "[\"a.txt\"]\n"));
    // What failed halfway does nothing, but says how far it came.
    let ran = run("os({do: 'undo'}); print('here'); nope()");
    assert!(ran.commands.is_empty() && ran.printed == "here\n" && ran.error.unwrap().contains("nope isn't defined"));
    assert!(run("while (true) print('x'.repeat(1000))").printed.len() < 70 << 10);
    assert!(run("while (true) {}").error.unwrap().contains("took too long"));
    // A file as large as the storage fits in a command, and something that takes many times more room doesn't.
    assert_eq!(run("os({do: 'file.write', path: 'a', content: 'x'.repeat(8 << 20)})").error, None);
    assert!(run("os({do: 'file.list', l: Array(40000).fill({a: 0})})").error.unwrap().contains("too large"));
    assert_eq!(fos_app::start(&json!(["éé", 1]), 5), "[\"é…");
    assert_eq!((fos_app::start(&12345, 5), fos_app::length(&12345, 5), fos_app::length(&12345, 4)), ("12345".into(), Some(5), None));
    assert!(run("while (true) os({do: 'undo'})").error.unwrap().contains("too many commands"));
    assert!(run("let s = 'x'; while (true) s += s").error.is_some());
}
