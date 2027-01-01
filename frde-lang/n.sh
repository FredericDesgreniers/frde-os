#!/bin/sh
# Like d.sh, but as WebAssembly in Node. Leaves out what needs files, other programs or threads.
cd "$(dirname "$0")"; . ./mac.sh; mkdir -p target/run
[ -n "$1" ] || set -- $(grep -L 'fs::\|process::\|thread::\(spawn\|scope\)\|net::\|x86_switch' tests/run/*.frde tests/run/*.rs)
bad=0; good=0
for f in "$@"; do
  n=$(basename ${f%.*}); o=target/run/$n
  rm -f $o.wasm
  timeout -s KILL 300 ${FRDE:-./target/frde} a=$f:told --node -o $o.wasm > $o.err 2>&1 || { echo "$n: doesn't compile"; head -${N:-6} $o.err; bad=$((bad+1)); continue; }
  timeout -s KILL 300 node node.mjs $o.wasm < $f > $o.node 2>$o.nodeerr; echo "exit $?" >> $o.node
  if cmp -s ${f%.*}.out $o.node; then good=$((good+1)); else bad=$((bad+1)); echo "$n: differs"; diff ${f%.*}.out $o.node | head -${N:-6}; head -3 $o.nodeerr | cut -c1-200; fi
done
# And what goes between a program and a page.
o=target/run/border.wasm; rm -f $o
${FRDE:-./target/frde} a=tests/web/border.frde --web -o $o && node tests/web/border.mjs $o && good=$((good+1)) || { bad=$((bad+1)); echo "border: isn't right"; }
echo "$good right, $bad wrong"; [ $bad = 0 ]
