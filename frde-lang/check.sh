#!/bin/sh
# Compiles the test programs and the kernel while every step of the optimiser is looked over.
cd "$(dirname "$0")"; mkdir -p target/run; ./make.sh || exit 1
CARGO_MANIFEST_DIR=$PWD FRDE_STD=$PWD/std/lib.frde ./target/frde $(./own.sh ${F:-sound}) -o target/frde-${F:-sound} || exit 1
FRDE=$PWD/target/frde-${F:-sound}; export FRDE
for how in --linux --mac; do for f in tests/run/*.frde tests/run/*.rs; do $FRDE $how a=$f -o target/run/sound > target/run/fe 2>&1 || { echo "$f $how"; grep -m1 -A${N:-1} panicked target/run/fe; }; done; done
./k.sh
