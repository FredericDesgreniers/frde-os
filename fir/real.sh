#!/bin/sh
# How fast the system's own code is: what a step of the app language takes in its tests, by rustc and by Fir.
cd "$(dirname "$0")/.."; mkdir -p /tmp/fir-run
r=$(~/.cargo/bin/cargo test --release -p fos-app --test language --no-run 2>&1 | sed -n 's/.*Executable.*(\(.*\))/\1/p')
rm -f /tmp/fir-run/language.t; TEST=language ./fir/l.sh app > /dev/null
for i in 1 2 3; do $r nothing_runs_away --nocapture --test-threads=1 2>&1 | sed 's/.*\.\.\. //' >> /tmp/fir-run/real.r.$$; /tmp/fir-run/language.t --one nothing_runs_away 2>&1 >> /tmp/fir-run/real.f.$$; done
python3 -I - /tmp/fir-run/real.r.$$ /tmp/fir-run/real.f.$$ <<'P'
import re, sys, math
def read(p):
    out = {}
    for l in open(p):
        m = re.match(r"(.*): (\d+) ns for a step", l)
        if m: out[m[1]] = min(int(m[2]), out.get(m[1], 1 << 30))
    return out
a, b = map(read, sys.argv[1:]); all = [n for n in a if n in b and a[n] and b[n]]
for n in all: print(f"{n:22} rust {a[n]:4}  fir {b[n]:4}  {b[n]/a[n]:5.2f}x")
print(f"{len(all)} kinds of work, {math.exp(sum(math.log(b[n]/a[n]) for n in all)/len(all)):.2f}x as long on average")
P
rm -f /tmp/fir-run/real.r.$$ /tmp/fir-run/real.f.$$
