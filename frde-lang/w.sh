#!/bin/sh
# What is wrong has to be refused, and what is right has to be accepted. rustc has to agree on both.
# `//# name more` is something that rustc refuses and frde-lang takes on purpose.
cd "$(dirname "$0")"; d=target/run/wrong; mkdir -p target/run/wrong ~/.cache/frde-wrong; rm -f target/run/wrong/*
n=0
for f in ${@:-tests/wrong/*.rs}; do
  k=$(basename $f .rs)
  awk -v d=$d/$k 'sub(/^\/\/# /, "") { o = d "-" $1 ($2 ? "+more" : "") ".rs"; next } { print > o }' $f
done
one() {
  f=$1; b=${f%.rs}; grep -q 'fn main' $f || echo 'fn main() {}' >> $f
  h=$(md5sum < $f | cut -c1-20); c=~/.cache/frde-wrong
  [ -f $c/$h ] || { ~/.cargo/bin/rustc -A warnings --edition 2021 --emit=metadata -o $b.m $f 2> $b.rerr && echo right > $c/$h || echo wrong > $c/$h; }
  r=$(cat $c/$h)
  timeout -s KILL 10 ${FRDE:-./target/release/frde} a=$f -o $b.out > $b.err 2>&1; e=$?
  [ $e = 0 ] && w=right || w=wrong
  case $b in *+more) [ $w = right ] || { echo "$(basename $b): frde-lang refuses it now"; head -4 $b.err; }; return;; esac
  [ $e -gt 1 ] && w="crash"
  [ $w = $r ] || { echo "$(basename $b): rustc says $r, and frde-lang says $w"; [ $w = wrong ] && head -4 $b.err; }
  # And what is right does the same.
  case $b in *right-*) [ $w$r = rightright ] && { [ -f $c/$h.out ] || { ~/.cargo/bin/rustc -A warnings --edition 2021 -o $b.r $f 2> /dev/null; $b.r > $c/$h.out 2>&1; }
    timeout -s KILL 10 $b.out 2>&1 | cmp -s - $c/$h.out || echo "$(basename $b): prints something else"; };; esac
  case $b in *right-*) [ $r = right ] || echo "$(basename $b): rustc refuses it";; *) [ $r = wrong ] || echo "$(basename $b): rustc accepts it";; esac
}
for f in $d/*.rs; do one $f > ${f%.rs}.say & n=$((n+1)); [ $((n%16)) = 0 ] && wait; done; wait
cat $d/*.say; bad=$(cat $d/*.say | grep -c '^[a-z]*-[a-z_0-9+]*: '); echo "$n programs, $bad not as they should be"; [ $bad = 0 ]
