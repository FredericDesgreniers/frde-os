#!/usr/bin/env python3
"""Random programs, compiled by frde-lang and by rustc, have to say the same: fuzz.py [how many] [first seed].
What differs stays in ~/.cache/frde-fuzz."""
import os, random, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
HERE = os.path.dirname(os.path.abspath(__file__))
AT = os.path.expanduser("~/.cache/frde-fuzz")
FRDE = os.environ.get("FRDE", HERE + "/target/release/frde")
INTS = ["u8", "i8", "u16", "i16", "u32", "i32", "u64", "i64", "usize", "u128", "i128"]
BITS = {t: 64 if t == "usize" else int(t[1:]) for t in INTS}

class Make:
    def __init__(self, seed):
        self.r = random.Random(seed); self.n = 0; self.fns = []; self.data = {}
    def name(self, p="v"): self.n += 1; return f"{p}{self.n}"
    def number(self, t):
        b = BITS[t]; low, high = (-(1 << b - 1), (1 << b - 1) - 1) if t[0] == "i" else (0, (1 << b) - 1)
        v = self.r.choice([0, 1, 2, 3, 7, 8, low, high, high - 1, 1 << self.r.randrange(b - 1), self.r.randint(low, high), self.r.randint(0, 100)])
        return f"({v}{t})" if v >= 0 else (f"{t}::MIN" if v == low else f"({v}{t})")
    def of(self, scope, t, mut=False):
        return [n for n, (u, m) in scope.items() if u == t and (m or not mut)]
    def types(self):
        """Some structs and enums, each made of those before it."""
        r = self.r; o = []
        for _ in range(r.randint(0, 4)):
            n = self.name("D").upper().replace("D", "D"); have = list(self.data)
            def field():
                k = r.random(); t = r.choice(INTS + ["bool", "f64", "char", "String", "Loud"] + have * 3)
                return f"Option<{t}>" if k < .15 else f"Box<{t}>" if k < .25 else f"Vec<{t}>" if k < .3 else f"({t}, {r.choice(INTS)})" if k < .35 else t
            if r.random() < .5: self.data[n] = [("", [field() for _ in range(r.randint(0, 5))])]; o.append(f"#[derive(Clone, Debug, PartialEq, PartialOrd)] struct {n} {{ {', '.join(f'f{i}: {t}' for i, t in enumerate(self.data[n][0][1]))} }}")
            else:
                self.data[n] = [(f"V{i}", [field() for _ in range(r.choice([0, 0, 1, 1, 2, 3]))]) for i in range(r.randint(1, 6))]
                o.append(f"#[derive(Clone, Debug, PartialEq, PartialOrd)] enum {n} {{ {', '.join(v + ('(' + ', '.join(f) + ')' if f else '') for v, f in self.data[n])} }}")
        return o
    def put(self, n, v, f): return f"{n} {{ {', '.join(f'f{i}: {x}' for i, x in enumerate(f))} }}" if not v else f"{n}::{v}" + (f"({', '.join(f)})" if f else "")
    def whole(self, t, scope, d):
        """Something that isn't a number."""
        r = self.r; have = self.of(scope, t); e = lambda u: self.expr(u, scope, d - 1)
        if have and r.random() < .5: return f"{r.choice(have)}.clone()"
        if t == "char": return r.choice(["'a'", "'é'", "'\\u{10ffff}'", f"(({e('u8')}) as char)"])
        if t == "String": return r.choice(["String::new()", "String::from(\"añb\")", f"format!(\"{{:?}}\", {e(r.choice(INTS))})"])
        if t == "Loud": return self.loud(scope, d)
        if t.startswith("Option<"): return "None" if r.random() < .3 else f"Some({e(t[7:-1])})"
        if t.startswith("Box<"): return f"Box::new({e(t[4:-1])})"
        if t.startswith("Vec<"): return f"vec![{', '.join(e(t[4:-1]) for _ in range(r.randint(0, 3)))}]" if r.random() < .9 else "Vec::new()"
        if t[0] == "(": a, b = t[1:-1].rsplit(", ", 1); return f"({e(a)}, {e(b)})"
        fs = [f for f in self.fns if f[2] == t]
        if fs and d > 0 and r.random() < .3: n, args, _ = r.choice(fs); return f"{n}({', '.join(e(a) for a in args)})"
        v, f = r.choice(self.data[t]); return self.put(t, v, [e(x) for x in f])
    def loud(self, scope, d):
        """Something that says when it goes away, made with others that are only there for that."""
        r = self.r; l = lambda: self.loud(scope, d - 1); have = [n for n, (u, _) in scope.items() if u == "Loud"]
        k = r.randrange(9) if d > 0 else 9
        if k < 2: return f"{l()}.on(&{l()})"
        if k == 2: return f"mix(&{l()}, {l()}, &{l()})"
        if k == 3: return f"{l()}.me().on({l()}.me())"
        if k == 4: return f"half({l()}).unwrap_or({l()})"
        if k == 5: return f"(|| {{ let x = half({l()})?.on(&half({l()})?); Some(x.on(&half({l()})?)) }})().unwrap_or_else(|| {l()})"
        if k == 6: return f"match {l()}.n() {{ 0..=99 => {l()}, _ => {l()} }}"
        if k == 7: return f"{{ let x = &{l()}; {l()}.on(x) }}"
        if have and r.random() < .6: return f"{r.choice(have)}.me().clone()"
        return f"Loud({r.randrange(256)})"
    def look(self, scope, t, d):
        """Takes something apart to get a number out of it."""
        r = self.r; have = [(n, u) for n, (u, _) in scope.items() if u in self.data]
        if not have: return None
        n, u = r.choice(have); arms = []
        vs = list(self.data[u]); r.shuffle(vs)
        for v, f in vs:
            s = dict(scope); names = []
            for x in f:
                if r.random() < .3: names.append("_"); continue
                b = self.name("b"); names.append(b)
                if x in INTS + ["bool", "f64"]: s[f"(*{b})"] = (x, False)
            for g in ([True] if r.random() < .3 else []) + [False]:
                arms.append(f"{self.put(u, v, names)}{' if ' + self.expr('bool', s, 1) if g else ''} => {self.expr(t, s, max(d-1, 0))}")
        return f"(match &{n} {{ {', '.join(arms)} }})"
    def expr(self, t, scope, d):
        r = self.r
        if t != "bool" and t != "f64" and t not in INTS: return self.whole(t, scope, d)
        if d > 0 and r.random() < .06:
            x = self.look(scope, t, d)
            if x: return x
        if d > 0 and r.random() < .03 and t in INTS: return f"({self.loud(scope, d)}.n() as {t})"
        if d > 0 and r.random() < .03 and t in INTS:
            n = self.name("c"); u = r.choice(INTS); return f"(({self.expr(u, scope, d-1)})..({self.expr(u, scope, 0)})).take({r.randint(0, 9)}).map(|{n}| {self.expr(t, {**scope, n: (u, False)}, d-1)}).fold({self.number(t)}, |a, b| a.wrapping_mul(31{t if BITS[t] > 8 else ''}) ^ b)".replace("wrapping_mul(31)", "wrapping_mul(31)")
        if t == "bool":
            if d <= 0: return r.choice(self.of(scope, "bool") + ["true", "false"])
            k = r.randrange(6)
            if k < 4:
                u = r.choice(INTS); return f"({self.expr(u, scope, d-1)} {r.choice(['<','<=','>','>=','==','!='])} {self.expr(u, scope, d-1)})"
            if k == 4: return f"({self.expr('bool', scope, d-1)} {r.choice(['&&','||','^','&','|'])} {self.expr('bool', scope, d-1)})"
            return f"(!{self.expr('bool', scope, d-1)})"
        if t == "f64":
            if d <= 0: return r.choice(self.of(scope, "f64") + [f"{r.randint(-1000, 1000) / 8}f64", "0f64", "1e300f64"])
            k = r.randrange(5)
            if k < 3: return f"({self.expr(t, scope, d-1)} {r.choice('+-*/')} {self.expr(t, scope, d-1)})"
            if k == 3: return f"({self.expr(r.choice(INTS), scope, d-1)} as f64)"
            return f"({self.expr(t, scope, d-1)}).{r.choice(['abs()', 'sqrt()', 'floor()'])}"
        if d <= 0:
            have = self.of(scope, t)
            return r.choice(have) if have and r.random() < .8 else self.number(t)
        e = lambda u=t: self.expr(u, scope, d - 1)
        k = r.randrange(22)
        if k < 6: return f"({e()}).wrapping_{r.choice(['add','sub','mul'])}({e()})"
        if k == 6: return f"({e()} {r.choice('+-*')} {e()})" if r.random() < .3 else f"({e()} / {r.choice([2,3,7,10,16,100])})"
        if k == 7: return f"({e()} {r.choice('/%')} {self.number(t)})" if r.random() < .2 else f"({e()} % {r.choice([2,3,7,10,16,100])})"
        if k < 10: return f"({e()} {r.choice('&|^')} {e()})"
        if k == 10: return f"({e()} {r.choice(['<<','>>'])} ({e('u32')} % {BITS[t]}))"
        if k == 11: return f"(!{e()})"
        if k < 14: return f"({e(r.choice(INTS))} as {t})"
        if k == 14: return f"(if {e('bool')} {{ {e()} }} else {{ {e()} }})"
        if k == 15: return f"({e()}).{r.choice(['min','max','saturating_add','saturating_sub'])}({e()})"
        if k == 16: return f"({e()}).{r.choice(['rotate_left','rotate_right'])}({e('u32')} % 40)"
        if k == 17: return f"(({e()}).{r.choice(['count_ones()','leading_zeros()','trailing_zeros()'])} as {t})"
        if k == 18: return f"({e()}).checked_{r.choice(['add','sub','mul'])}({e()}).unwrap_or({self.number(t)})"
        if k == 19: return f"({e('f64')} as {t})"
        if k == 20 and self.of(scope, "arr:" + t):
            a = r.choice(self.of(scope, "arr:" + t)); return f"{a}[{e('usize')} % {a}.len()]"
        have = [f for f in self.fns if f[2] == t]
        if have:
            n, args, _ = r.choice(have); return f"{n}({', '.join(e(a) for a in args)})"
        return f"(match {e()} {{ {self.number(t).strip('()')} => {e()}, _ => {e()} }})"
    def body(self, scope, d, loop):
        r = self.r; o = []; scope = dict(scope)
        for _ in range(r.randint(1, 5)):
            if r.random() < .15:
                n = self.name("l"); l = lambda: self.loud(scope, 2); k = r.randrange(9)
                o.append([f"{l()};", f"let _ = {l()};", f"let {n} = {l()};", f"let {n} = &{l()};", f"if {l()}.n() > {l()}.n() {{ note(&1); }}", f"if let Loud(0..=128) = {l()} {{ note(&2); }}",
                    f"match ({l()}, {l()}) {{ (Loud(0..=99), b) => note(&b), (a, _) => note(&a) }}", f"let ({n}, _) = ({l()}, {l()});", f"for x in [{l()}, {l()}].iter().map(|x| x.on(&{l()})) {{ note(&x.n()); }}"][k])
                if k in (2, 3, 7): scope[n] = ("Loud", False)
                continue
            k = r.randrange(13); t = r.choice(INTS + ["bool", "f64"])
            if k < 2 and self.data:
                t = r.choice(list(self.data)); n = self.name("d"); o.append(f"let mut {n}: {t} = {self.expr(t, scope, 3)};"); scope[n] = (t, True)
            elif k < 3:
                n = self.name(); m = r.random() < .7
                o.append(f"let {'mut ' if m else ''}{n}: {t} = {self.expr(t, scope, 2)};"); scope[n] = (t, m)
            elif k == 3:
                t = r.choice(INTS); n = self.name("a"); c = r.randint(1, 9)
                o.append(f"let mut {n}: [{t}; {c}] = [{', '.join(self.expr(t, scope, 1) for _ in range(c))}];" if r.random() < .5 else f"let mut {n}: Vec<{t}> = vec![{self.expr(t, scope, 1)}; {c}];"); scope[n] = ("arr:" + t, True)
            elif k < 7:
                have = [(n, u) for n, (u, m) in scope.items() if m]
                if not have: continue
                n, u = r.choice(have)
                if u.startswith("arr:"): o.append(f"{{ let i = {self.expr('usize', scope, 1)} % {n}.len(); {n}[i] = {self.expr(u[4:], scope, 2)}; }}")
                else: o.append(f"{n} = {self.expr(u, scope, 3)};")
            elif k == 7 and d > 0:
                o.append(f"if {self.expr('bool', scope, 2)} {{ {self.body(scope, d-1, loop)} }} else {{ {self.body(scope, d-1, loop)} }}")
            elif k < 10 and d > 0:
                n = self.name("i"); u = r.choice(["usize", "u32", "i32", "u8"]); s = dict(scope); s[n] = (u, False)
                o.append(f"for {n} in 0..{r.randint(1, 12)}{u} {{ {self.body(s, d-1, True)} }}")
            elif k == 10 and loop: o.append(f"if {self.expr('bool', scope, 1)} {{ {r.choice(['break', 'continue'])}; }}")
            elif k == 11:
                have = [n for n, (u, m) in scope.items() if u.startswith("arr:") and "u128" not in u]
                if have: a = r.choice(have); o.append(r.choice([f"{a}.reverse();", f"{a}.sort();", f"for x in {a}.iter_mut() {{ *x = x.wrapping_mul(3); }}", f"{{ let k = {self.expr('usize', scope, 1)} % {a}.len(); {a}.swap(0, k); }}"]))
            else: o.append(self.say(scope))
        o.append(self.say(scope)) if r.random() < .5 else None
        return " ".join(x for x in o if x)
    def say(self, scope):
        n = self.r.choice(list(scope)) if scope else None
        return f"note(&{n});" if n else ""
    def program(self):
        types = self.types()
        o = ["use std::{cell::Cell, fmt::Debug};", "thread_local!(static LEFT: Cell<u32> = Cell::new(400); static STEPS: Cell<u32> = Cell::new(20000));",
             "fn note<T: Debug>(x: &T) { LEFT.with(|l| if l.get() > 0 { l.set(l.get() - 1); println!(\"{x:?}\"); }); }",
             "fn step() { STEPS.with(|l| { if l.get() == 0 { println!(\"enough\"); std::process::exit(0); } l.set(l.get() - 1); }); }",
             "#[derive(Clone, Debug, PartialEq, PartialOrd)] struct Loud(u8);", "impl Drop for Loud { fn drop(&mut self) { note(&(\"gone\", self.0)); } }",
             "impl Loud { fn on(&self, o: &Loud) -> Loud { Loud(self.0.wrapping_mul(3) ^ o.0) } fn n(&self) -> u8 { self.0 } fn me(&self) -> &Loud { self } }",
             "fn mix(a: &Loud, b: Loud, c: &Loud) -> Loud { Loud(a.0 ^ b.0.wrapping_add(c.0)) }", "fn half(x: Loud) -> Option<Loud> { if x.0 & 3 == 1 { None } else { Some(x) } }"] + types
        for _ in range(self.r.randint(1, 5)):
            n = self.name("f"); args = [self.r.choice(INTS + ["bool", "f64"] + list(self.data) * 3) for _ in range(self.r.randint(0, 7))]; t = self.r.choice(INTS + list(self.data) * 2)
            scope = {self.name("p"): (a, False) for a in args}
            b = self.body(scope, 2, False)
            o.append(f"fn {n}({', '.join(f'{p}: {a}' for p, (a, _) in scope.items())}) -> {t} {{ step(); {b} {self.expr(t, scope, 3)} }}")
            self.fns.append((n, args, t))
        o.append(f"fn main() {{ {self.body({}, 3, False)} }}")
        for n, args, _ in self.fns: o[-1] = o[-1][:-1] + "".join(f"println!(\"{{:?}}\", {n}({', '.join(self.number(a) if a in INTS else self.expr(a, {}, 1) for a in args)})); " for _ in range(3)) + "}"
        return "#![allow(warnings, arithmetic_overflow, unconditional_panic, overflowing_literals)]\n" + "\n".join(o) + "\n"

def go(cmd, t):
    try: p = subprocess.run(cmd, capture_output=True, timeout=t); return p.returncode, p.stdout, p.stderr.decode(errors="replace")
    except subprocess.TimeoutExpired: return "too long", b"", ""
def one(seed):
    b = f"{AT}/{seed}"; f = b + ".rs"
    open(f, "w").write(Make(seed).program())
    r = go([os.path.expanduser("~/.cargo/bin/rustc"), "--edition", "2021", "-C", "opt-level=1", "-C", "panic=abort", "-C", "overflow-checks=on", "-C", "codegen-units=1", "-o", b + ".r", f], 120)
    say = None
    if r[0]: say = "rustc: " + r[2].split("\nerror")[0][:600]
    else:
        c = go([FRDE, "build", f, "-o", b + ".f"], 60)
        if c[0]: say = f"frde-lang: {c[0]} {c[2][:600]}"
        else:
            x, y = go([b + ".r"], 20), go([b + ".f"], 20)
            # The one is ended by a signal where the other has a number for it.
            if x[0] == -6: x = (101,) + x[1:]
            if x[:2] != y[:2]: say = f"differs: {x[0]} {y[0]} {y[2][:300]}"
            elif x[0] == 101: say = "stops"
    for e in ([".r", ".f"] if say not in (None, "stops") else [".r", ".f", ".rs"]):
        if os.path.exists(b + e): os.remove(b + e)
    return seed, say
if __name__ == "__main__":
    many = int(sys.argv[1]) if len(sys.argv) > 1 else 200; first = int(sys.argv[2]) if len(sys.argv) > 2 else 0
    os.makedirs(AT, exist_ok=True); bad = stops = 0
    with ThreadPoolExecutor(os.cpu_count()) as p:
        for seed, say in p.map(one, range(first, first + many)):
            if say == "stops": stops += 1
            elif say: bad += 1; print(seed, say) if bad < 15 else None
    print(f"{many} programs, {stops} of them stop with an error, {bad} differ"); sys.exit(bad > 0)
