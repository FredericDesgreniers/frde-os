#!/bin/sh
# The tests of whole simulated machines, compiled by Fir: sim.sh [files]. Those about the network aren't here.
cd "$(dirname "$0")"; mkdir -p /tmp/fir-run
all=$(V=1 ./l.sh shell | head -1 | sed 's|harness/src/lib.rs|&:simulator|')
for t in ${@:-log_chaos history heap worst tools world_chaos link extensions screen t3}; do
  echo "== $t"; rm -f /tmp/fir-run/$t.t; f=../crates/sim/tests/$t.rs
  # One test catches a panic, and here a panic ends the program.
  [ $t = extensions ] && f=/tmp/fir-run/$t.rs && sed '/catch_unwind/d' ../crates/sim/tests/$t.rs > $f
  T=60 CARGO_MANIFEST_DIR=$PWD/../crates/sim ./t.sh $all fos_sim=shims/sim.fir fos_web=../crates/web/src/lib.rs $t=$f:test -o /tmp/fir-run/$t.t
  [ -f /tmp/fir-run/$t.t ] && (cd ../crates/sim; timeout 900 /tmp/fir-run/$t.t 2>&1 | tail -${N:-6})
done
