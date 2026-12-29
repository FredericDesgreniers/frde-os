#!/bin/sh
# The tests of a layer as WebAssembly in Node: nt.sh layer [file of tests, or 1]
cd "$(dirname "$0")"; C=../crates; want=$1; t=${2:-1}; a=$(V=1 ./l.sh $want | head -1)
if [ $t = 1 ]; then a="$a:test"; else a="$a $t=$C/$want/tests/$t.rs:test"; fi
T=60 ./t.sh $a --node -o target/run/$want-$t.wasm && timeout 600 node node.mjs target/run/$want-$t.wasm $3 | tail -${N:-12} | cut -c1-400
