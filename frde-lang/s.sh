#!/bin/sh
# Like n.sh, but each program is in two files, and the second is only there once something needs it. Any parts of any functions can be in the
# first: none, all functions with only their start, and parts that are chosen by chance. Each function that is taken apart is looked over.
cd "$(dirname "$0")"; . ./mac.sh; mkdir -p target/run
[ -n "$1" ] || set -- $(grep -L 'fs::\|process::\|thread::\(spawn\|scope\)\|net::\|x86_switch' tests/run/*.frde tests/run/*.rs)
frde=${FRDE:-./target/frde-sound}
[ "$FRDE" ] || [ "$ONE" ] || CARGO_MANIFEST_DIR=$PWD FRDE_STD=$PWD/std/lib.frde ./target/frde $(./own.sh sound) -o $frde || exit 1
one() {
  f=$1; o=target/run/split-$(basename ${f%.*}); rm -f $o.*
  $frde a=$f:told --node --tells -o $o.wasm > $o.err 2>&1 || { echo "$f: doesn't compile"; head -6 $o.err; return 1; }
  node tests/web/parts.mjs $o.wasm $o
  for first in none starts few half most; do
    $frde a=$f:told --node --first $o.$first -o $o.$first.wasm > $o.err 2>&1 || { echo "$f, $first: doesn't compile"; head -6 $o.err; return 1; }
    [ -s $o.$first.wasm.rest ] || { echo "$f, $first: isn't split"; return 1; }
    timeout -s KILL 300 node node.mjs $o.$first.wasm < $f > $o.node 2> $o.nodeerr; echo "exit $?" >> $o.node
    cmp -s ${f%.*}.out $o.node || { echo "$f, $first: differs"; diff ${f%.*}.out $o.node | head -6; head -3 $o.nodeerr | cut -c1-200; return 1; }
  done
  rm -f $o.*
}
if [ "$ONE" ]; then one "$1"; exit; fi
printf '%s\n' "$@" | ONE=1 xargs -P 6 -n 1 sh ./s.sh && echo "$# programs do the same in two files"
