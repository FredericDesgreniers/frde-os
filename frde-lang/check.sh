#!/bin/sh
# Compiles the test programs and the kernel while every step of the optimiser is looked over.
cd "$(dirname "$0")"; mkdir -p target/run; PATH=~/.cargo/bin:$PATH cargo build --release --features ${F:-sound} --target-dir target/${F:-sound} 2>&1 | grep -E '^error' -A9
FRDE=$PWD/target/${F:-sound}/release/frde; export FRDE
for f in tests/run/*.rs tests/speed/*.rs; do $FRDE a=$f -o target/run/sound > target/run/fe 2>&1 || { echo "$f"; grep -m1 -A${N:-1} panicked target/run/fe; }; done
./k.sh
