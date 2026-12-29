#!/bin/sh
# Quick: only the first part of os.sh, and only frde-lang's side again. Next to what rustc's took last time.
# With LIVE=n, both take turns n times instead, which is right even while the machine is busy with something else.
cd "$(dirname "$0")"; o=$PWD/target/run; all=$(V=1 ./l.sh shell | head -1 | sed 's|harness/src/lib.rs|&:simulator|')
FRDE_MAP=$o/os.map ./target/release/frde $all fos_sim=../crates/sim/src/lib.rs --with target/vault.elf os=speed/os.rs -o $o/os.f || exit 1
if [ -n "$LIVE" ]; then
  base=$o/os.live; rm -f $base $o/os.now
  for i in $(seq $LIVE); do ./alone.sh target/speed/release/os >> $base; ./alone.sh $o/os.f >> $o/os.now; done
else
base=$o/os.base
[ -f $o/os.base ] || for i in 1 2 3; do ./alone.sh target/speed/release/os >> $o/os.base; done
rm -f $o/os.now; for i in 1 2; do ./alone.sh $o/os.f >> $o/os.now; done
fi
awk '{ n = substr($0, 1, 12); t = $(NF-1) } FNR == NR { if (!(n in a) || t < a[n]) a[n] = t; next } { if (!(n in b)) l[++k] = n; if (!(n in b) || t < b[n]) b[n] = t }
  END { for (i = 1; i <= k; i++) { n = l[i]; if (!(n in a)) continue; printf "%s rust %8d  frde %8d  %5.2fx\n", n, a[n], b[n], b[n] / a[n]; s += log(b[n] / a[n]); c++ } printf "%.3fx\n", exp(s / c) }' $base $o/os.now
