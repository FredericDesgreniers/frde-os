#!/bin/sh
# Like n.sh, but each program is in two files, and the second is only there once something needs it: with everything in that one, and with
# either half of the functions.
cd "$(dirname "$0")"; mkdir -p target/run
[ -n "$1" ] || set -- $(grep -L 'fs::\|process::\|thread::\(spawn\|scope\)\|net::\|x86_switch' tests/run/*.rs)
frde=${FRDE:-./target/frde}
one() {
  f=$1; o=target/run/split-$(basename $f .rs); rm -f $o.*
  $frde a=$f:told --node --tells -o $o.wasm > $o.err 2>&1 || { echo "$f: doesn't compile"; head -6 $o.err; return 1; }
  node -e 'const m = new WebAssembly.Module(require("fs").readFileSync(process.argv[1])); for (const { name } of WebAssembly.Module.exports(m)) if (name.startsWith("ran ")) console.log(name.slice(4))' $o.wasm > $o.all
  : > $o.none; awk 'NR % 2' $o.all > $o.half; awk '!(NR % 2)' $o.all > $o.other
  for first in none half other; do
    $frde a=$f:told --node --first $o.$first -o $o.$first.wasm > $o.err 2>&1 || { echo "$f, $first: doesn't compile"; head -6 $o.err; return 1; }
    [ -s $o.$first.wasm.rest ] || { echo "$f, $first: isn't split"; return 1; }
    timeout -s KILL 300 node node.mjs $o.$first.wasm < $f > $o.node 2> $o.nodeerr; echo "exit $?" >> $o.node
    cmp -s ${f%.rs}.out $o.node || { echo "$f, $first: differs"; diff ${f%.rs}.out $o.node | head -6; head -3 $o.nodeerr | cut -c1-200; return 1; }
  done
  rm -f $o.*
}
if [ "$ONE" ]; then one "$1"; exit; fi
printf '%s\n' "$@" | ONE=1 xargs -P 6 -n 1 sh ./s.sh && echo "$# programs do the same in two files"
