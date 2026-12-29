#!/usr/bin/env python3
"""Makes a program that frde-lang compiles wrong as small as it gets: less.py <file>. The result is in target/run/less.rs"""
import os, re, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
import fuzz
AT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "target/run/less"); os.makedirs(AT, exist_ok=True)
def bad(job):
    n, text = job; f = f"{AT}/{n}.rs"; open(f, "w").write(text)
    if fuzz.go([fuzz.FRDE, "build", f, "-o", f"{AT}/{n}.f"], 20)[0]: return False
    y = fuzz.go([f"{AT}/{n}.f"], 5)
    if fuzz.go([os.path.expanduser("~/.cargo/bin/rustc"), "--edition", "2021", "-C", "panic=abort", "-C", "overflow-checks=on", "-o", f"{AT}/{n}.r", f], 60)[0]: return False
    x = fuzz.go([f"{AT}/{n}.r"], 5)
    return x[0] == 0 and y[0] == 0 and x[1] != y[1]
def pieces(t):
    """What can be taken out: anything between two places where something starts or ends at the same depth."""
    out = set(); stack = [[0]]
    for i, c in enumerate(t):
        if c in "([{": stack.append([i + 1])
        elif c in ")]}":
            for at in stack: pass
            level = stack.pop() + [i]; out |= {(a, b) for k, a in enumerate(level) for b in level[k + 1:k + 9]}
            stack[-1].append(i + 1)
        elif c in ",;\n": stack[-1].append(i + 1)
    level = stack[0]; out |= {(a, b) for k, a in enumerate(level) for b in level[k + 1:k + 9]}
    return sorted((p for p in out if t[p[0]:p[1]].strip()), key=lambda p: p[0] - p[1])
def tries(t):
    for a, b in pieces(t): yield t[:a] + t[b:]
    # Something in brackets instead of what's around it.
    for m in re.finditer(r"\(", t):
        d = 0
        for i in range(m.start(), len(t)):
            d += (t[i] in "([{") - (t[i] in ")]}")
            if d == 0: yield t[:m.start()] + "0" + t[i + 1:]; break
def main():
    t = open(sys.argv[1]).read()
    assert bad((0, t)), "it's the same with both"
    with ThreadPoolExecutor(16) as p:
        again = True
        while again:
            again = False; all = list(tries(t)); i = 0
            while i < len(all):
                part = all[i:i + 48]; i += 48
                for x, b in zip(part, p.map(bad, enumerate(part))):
                    if b: t = x; again = True; break
                if again: open(AT + ".rs", "w").write(t); break
    print(t)
main()
