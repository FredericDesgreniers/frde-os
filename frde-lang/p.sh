#!/bin/sh
# Contracts and proofs. `//# name stops what` has to compile, and to stop with these words.
# `//# name refused what` may not compile, and has to say this. What is right has to be proven and to work.
cd "$(dirname "$0")"; d=target/run/prove; mkdir -p $d; rm -f target/run/prove/*
frde=${FRDE:-./target/release/frde}
n=0; bad=0
for f in tests/prove/*.out; do
  b=$(basename $f .out); n=$((n+1))
  $frde a=tests/prove/$b.frde -o $d/$b > $d/$b.say 2>&1 && $d/$b 2>&1 | cmp - $f || { echo "$b: isn't right"; head -5 $d/$b.say; bad=$((bad+1)); }
done
awk -v d=$d 'sub(/^\/\/# /, "") { n = $1; k = $2; sub(/^[^ ]* [^ ]* ?/, ""); print k " " $0 > (d "/" n ".want"); o = d "/" n ".frde"; next } { print > o }' tests/prove/wrong.frde
for f in $d/*.frde; do
  b=${f%.frde}; n=$((n+1)); read -r k what < $b.want
  timeout 10 $frde a=$f -o $b.out > $b.err 2>&1; e=$?
  if [ $k = refused ]; then ok=$([ $e = 1 ] && grep -qF -- "$what" $b.err && echo y)
  else ok=$([ $e = 0 ] && ! timeout 10 $b.out > $b.err 2>&1 && grep -qF -- "$what" $b.err && echo y); fi
  [ "$ok" ] || { bad=$((bad+1)); echo "$(basename $b): $k $what"; head -4 $b.err; }
done
echo "$n programs, $bad not as they should be"; [ $bad = 0 ]
