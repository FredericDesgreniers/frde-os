#!/bin/sh
# How long programs take that Fir compiled, next to rustc's with the kernel's settings, in millionths of a second.
cd "$(dirname "$0")"; mkdir -p /tmp/fir-run; f=${1:-tests/speed/all.rs}; o=/tmp/fir-run/$(basename $f .rs)
[ $o.sr -nt $f ] || ~/.cargo/bin/rustc -A warnings --edition 2021 -C opt-level=3 -C overflow-checks=on -C panic=abort -C codegen-units=1 -o $o.sr $f
./target/release/fir a=$f -o $o.sf || exit 1
./alone.sh $o.sr > $o.1; ./alone.sh $o.sf > $o.2; paste $o.1 $o.2 | awk '{printf "%-10s rust %7d  fir %7d  %5.2fx%s\n", $1, $2, $5, $5/($2+0.01), ($3==$6?"":"  WRONG")}'
