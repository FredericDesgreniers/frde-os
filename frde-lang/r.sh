#!/bin/sh
# Random input for each layer that has a test for it: r.sh [how many] [first seed]. What a function does has to be the same before and
# after it's made fast, and as WebAssembly, in Node. That takes longer for each, so there are fewer of them.
cd "$(dirname "$0")"; . ./turn.sh; turn build
mkdir -p target/run; n=${1:-60000}; from=${2:-1}; k=4; o=target/run/random; export CARGO_MANIFEST_DIR=$PWD
rm -f $o $o.* $o-web*
l="random=layers/fast/tests/random.rs::frde_base,frde_ir,frde_fast"
${FRDE:-./target/frde} $(./own.sh sound | head -n 3) $l -o $o || exit 1
${FRDE:-./target/frde} $(./own.sh) $l web=tests/web/random.rs::frde_base,frde_ir,frde_fast,random,frde -o $o-web || exit 1
for i in $(seq 0 $((k-1))); do
  { $o $((n/k)) $((from+i*n/k)); w=$o-web.$i; m=$((n/k/20)); $o-web $w $m $((from+i*m)) && node tests/web/random.mjs $w; } > $o.$i 2>&1 &
done; wait
cat $o.?; [ "$(cat $o.? | grep -c '^[0-9]* seeds')" = $k ] && [ "$(cat $o.? | grep -c 'as WebAssembly.$')" = $k ]
