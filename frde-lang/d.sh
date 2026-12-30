#!/bin/sh
# Runs each program and compares what it says with the .out next to it. Each can read its own source. The programs are those given, or all.
cd "$(dirname "$0")"; mkdir -p target/run
all=${@:-tests/run/*.rs}; bad=0; good=0
for f in $all; do
  n=$(basename $f .rs); o=target/run/$n
  rm -f $o.f
  timeout -s KILL 300 ${FRDE:-./target/frde} a=$f:told -o $o.f > $o.err 2>&1 || { echo "$n: doesn't compile"; [ $bad = 0 ] && head -${N:-12} $o.err; bad=$((bad+1)); continue; }
  timeout -s KILL 300 $o.f < $f > $o.frde 2>$o.frdeerr; echo "exit $?" >> $o.frde
  if cmp -s ${f%.rs}.out $o.frde; then good=$((good+1)); else bad=$((bad+1)); echo "$n: differs"; diff ${f%.rs}.out $o.frde | head -${N:-12}; head -3 $o.frdeerr; fi
done
echo "$good right, $bad wrong"; [ $bad = 0 ]
