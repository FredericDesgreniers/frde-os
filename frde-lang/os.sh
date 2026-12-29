#!/bin/sh
# How fast the system's own code is, by frde-lang and by rustc with what the kernel is built with: os.sh [parts of names].
# First whole pieces of work, and then what a step of the app language takes in the tests that make it as slow as they can.
cd "$(dirname "$0")"; mkdir -p target/run; o=target/run
sed 's|^mod cost;|#[path = "'$PWD'/../crates/app/tests/cost/mod.rs"] mod cost;|; s|let nanos = (worked() - start) / host.1.get();|let picos = (worked() - start) * 1000 / host.1.get(); let nanos = picos / 1000; println!("{what}\| {picos}");|; s/for (what, code) in slow {/&\n            if !std::env::var("ONLY").map_or(true, \|o\| o.is_empty() \|\| o.split(\x27,\x27).any(\|o\| o == what)) { continue; }/; s/^    \(worst_calls\|long_code_is_paid_for\|large_apps_are_paid_for\)();$//; s/^        \(fails(.*\);$/        if std::env::var("ONLY").is_err() { \1; }/; s/^        assert!(quick(&.*;$//' ../crates/app/tests/language.rs > $o/steps.new
cmp -s $o/steps.new $o/steps.rs || cp $o/steps.new $o/steps.rs
[ -n "$FRDE_ONLY" ] || { cp ../Cargo.lock speed/Cargo.lock; ~/.cargo/bin/cargo build --release --offline --manifest-path speed/Cargo.toml --target-dir target/speed 2>&1 | grep -A9 ^error
t=$(~/.cargo/bin/cargo test --release --offline --no-run --test steps --manifest-path speed/Cargo.toml --target-dir target/speed 2>&1 | sed -n 's/.*Executable.*(\(.*\))/\1/p'); cp $t $o/steps.r; }
all=$(V=1 ./l.sh shell | head -1 | sed 's|harness/src/lib.rs|&:simulator|')
FRDE_MAP=$o/os.map ./target/release/frde $all fos_sim=../crates/sim/src/lib.rs --with target/vault.elf os=speed/os.rs -o $o/os.f || exit 1
FRDE_MAP=$o/steps.map ./target/release/frde $all steps=$o/steps.rs:test -o $o/steps.f || exit 1
[ -n "$BUILD" ] && exit
rm -f $o/os.1 $o/os.2
for i in 1 2 3; do
  ./alone.sh target/speed/release/os >> $o/os.1; ./alone.sh $o/os.f >> $o/os.2
  ./alone.sh $o/steps.r nothing_runs_away --nocapture --test-threads=1 | grep '| ' >> $o/os.1; ./alone.sh $o/steps.f --one nothing_runs_away | grep '| ' >> $o/os.2
done
python3 -I - $o/os.1 $o/os.2 <<'P'
import re, sys, math
def read(p):
    out = {}
    for l in open(p):
        m = re.match(r"(.*\|) (\d+)$", l) or re.match(r"(.{12}) +(\d+) \d+$", l)
        if m: n = m[1].strip(); out[n] = min(int(m[2]), out.get(n, 1 << 60))
    return out
a, b = map(read, sys.argv[1:])
def mean(l): return math.exp(sum(math.log(b[n] / a[n]) for n in l) / len(l))
for kind in ([n for n in a if n[-1] != "|"], [n for n in a if n[-1] == "|"]):
    kind = [n for n in kind if n in b and a[n]]
    for n in sorted(kind, key=lambda n: -b[n] / a[n]): print(f"{n.strip('|'):20} rust {a[n]:8}  frde {b[n]:8}  {b[n]/a[n]:5.2f}x")
    print(f"{len(kind)} together {mean(kind):.3f}x\n")
P
