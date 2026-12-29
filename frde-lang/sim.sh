#!/bin/sh
# The tests of whole simulated machines, compiled by frde-lang: sim.sh [files].
cd "$(dirname "$0")"; o=$PWD/target/run; mkdir -p $o
# Other people's internet stays Rust and C, in a program of its own.
./vault.sh --if-older || exit 1
(cd .. && ~/.cargo/bin/cargo build -q --release -p fos-sim --example far) || exit 1
all=$(V=1 ./l.sh shell | head -1 | sed 's|harness/src/lib.rs|&:simulator|')
for t in ${@:-log_chaos history heap worst tools world_chaos link extensions screen t3 tabs net effects browser}; do
  echo "== $t"; rm -f $o/$t.t; f=../crates/sim/tests/$t.rs
  # One test catches a panic, and here a panic ends the program.
  [ $t = extensions ] && f=$o/$t.rs && sed '/catch_unwind/d' ../crates/sim/tests/$t.rs > $f
  T=60 CARGO_MANIFEST_DIR=$PWD/../crates/sim ./t.sh $all fos_sim=../crates/sim/src/lib.rs fos_web=../crates/web/src/lib.rs $t=$f:test -o $o/$t.t --with target/vault.elf
  [ -f $o/$t.t ] && (cd ../crates/sim; FAR=../../target/release/examples/far timeout 900 $o/$t.t 2>&1 | tail -${N:-6})
done
