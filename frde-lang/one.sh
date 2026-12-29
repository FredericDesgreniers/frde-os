#!/bin/sh
# Where one of the small programs of s.sh spends its time: one.sh function [r], with r for the one by rustc.
cd "$(dirname "$0")"; mkdir -p target/run
sed '/^fn main/,$d; s/^fn '$1'(/#[inline(never)] fn '$1'(/' tests/speed/all.rs > target/run/one.rs; echo "fn main() { let t = Instant::now(); while t.elapsed().as_secs() < 2 { black_box($1()); } }" >> target/run/one.rs
if [ "$2" = r ]; then ~/.cargo/bin/rustc -A warnings --edition 2021 -g -C opt-level=3 -C panic=abort -C codegen-units=1 -o target/run/one.r target/run/one.rs; taskset -c 2 sudo perf record -q -F 5000 -o target/run/perf target/run/one.r > /dev/null 2>&1; sudo perf report -i target/run/perf --stdio --no-children 2>/dev/null | grep "%.*one.r  " | head -${N:-14} | cut -c1-130; exit; fi
FRDE_MAP=target/run/os.map ./target/release/frde a=target/run/one.rs -o target/run/os.f; OWN=1 ./pf.sh one
