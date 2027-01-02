#!/bin/sh
# Like d.sh, but as WebAssembly in Node. Leaves out what needs files, other programs or threads.
cd "$(dirname "$0")"; . ./mac.sh; mkdir -p target/run
one() {
  f=$1; n=$(basename ${f%.*}); o=target/run/$n
  rm -f $o.wasm
  timeout -s KILL 300 ${FRDE:-./target/frde} a=$f:told --node -o $o.wasm > $o.nodeerr 2>&1 || { echo "$n: doesn't compile"; head -${N:-6} $o.nodeerr; return 1; }
  timeout -s KILL 300 node node.mjs $o.wasm < $f > $o.node 2>$o.nodeerr; echo "exit $?" >> $o.node
  cmp -s ${f%.*}.out $o.node || { echo "$n: differs"; diff ${f%.*}.out $o.node | head -${N:-6}; head -3 $o.nodeerr | cut -c1-200; return 1; }
}
if [ "$ONE" ]; then one "$1"; exit; fi
[ -n "$1" ] || set -- $(grep -L 'fs::\|process::\|thread::\(spawn\|scope\)\|net::\|x86_switch' tests/run/*.frde tests/run/*.rs)
good=$(printf '%s\n' "$@" | ONE=1 xargs -P 6 -I{} sh -c 'sh ./n.sh {} 1>&2 && echo right' | grep -c right); bad=$(($# - good))
# And what goes between a program and a page.
o=target/run/border.wasm; rm -f $o
${FRDE:-./target/frde} a=tests/web/border.frde --web -o $o && node tests/web/border.mjs $o && good=$((good+1)) || { bad=$((bad+1)); echo "border: isn't right"; }
echo "$good right, $bad wrong"; [ $bad = 0 ]
