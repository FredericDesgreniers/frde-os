#!/bin/sh
# Runs each program with frde-lang and with rustc and compares what they say. Each can read its own source. The programs are those given, or all.
cd "$(dirname "$0")"; mkdir -p target/run
all=${@:-tests/run/*.rs}; bad=0; good=0
for f in $all; do
  n=$(basename $f .rs); o=target/run/$n
  [ $o.rust -nt $f ] || { ~/.cargo/bin/rustc -A warnings --edition 2021 -O -C overflow-checks=on -o $o.r $f 2>$o.rerr || { echo "$n: rustc refuses it"; head -20 $o.rerr; bad=$((bad+1)); continue; }; $o.r < $f > $o.rust 2>$o.rusterr; echo "exit $?" >> $o.rust; }
  rm -f $o.f
  timeout -s KILL 20 ${FRDE:-./target/release/frde} a=$f -o $o.f > $o.err 2>&1 || { echo "$n: doesn't compile"; [ $bad = 0 ] && head -${N:-12} $o.err; bad=$((bad+1)); continue; }
  timeout -s KILL 20 $o.f < $f > $o.frde 2>$o.frdeerr; echo "exit $?" >> $o.frde
  if cmp -s $o.rust $o.frde; then good=$((good+1)); else bad=$((bad+1)); echo "$n: differs"; diff $o.rust $o.frde | head -${N:-12}; head -3 $o.frdeerr; fi
done
echo "$good right, $bad wrong"; [ $bad = 0 ]
