#!/bin/sh
# Like d.sh, but as WebAssembly in Node. Leaves out what needs files, other programs or threads.
cd "$(dirname "$0")"; mkdir -p target/run
[ -n "$1" ] || set -- $(grep -L 'fs::\|process::\|thread::\(spawn\|scope\)\|net::' tests/run/*.rs)
bad=0; good=0
for f in "$@"; do
  n=$(basename $f .rs); o=target/run/$n
  [ $o.rust -nt $f ] || { ~/.cargo/bin/rustc -A warnings --edition 2021 -O -C overflow-checks=on -o $o.r $f || { echo "$n: rustc refuses it"; bad=$((bad+1)); continue; }; $o.r < $f > $o.rust 2>/dev/null; echo "exit $?" >> $o.rust; }
  rm -f $o.wasm
  timeout -s KILL 20 ${FRDE:-./target/release/frde} a=$f --node -o $o.wasm > $o.err 2>&1 || { echo "$n: doesn't compile"; head -${N:-6} $o.err; bad=$((bad+1)); continue; }
  timeout -s KILL 20 node node.mjs $o.wasm < $f > $o.node 2>$o.nodeerr; echo "exit $?" >> $o.node
  if cmp -s $o.rust $o.node; then good=$((good+1)); else bad=$((bad+1)); echo "$n: differs"; diff $o.rust $o.node | head -${N:-6}; head -3 $o.nodeerr | cut -c1-200; fi
done
echo "$good right, $bad wrong"; [ $bad = 0 ]
