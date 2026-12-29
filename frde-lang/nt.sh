#!/bin/sh
# The tests of a layer as WebAssembly in Node: nt.sh layer [file of tests, or 1 for those inside it]
cd "$(dirname "$0")"; t=${2:-1}; o=target/run/$1-$t.wasm
T=60 TEST=$t ./l.sh $1 --node -o $o && timeout 600 node node.mjs $o $3 | tail -${N:-12} | cut -c1-400
