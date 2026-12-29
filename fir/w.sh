#!/bin/sh
# What is wrong has to be refused, and what is right has to be accepted. rustc has to agree on both.
cd "$(dirname "$0")"; d=/tmp/fir-run/wrong; mkdir -p /tmp/fir-run/wrong ~/.cache/fir-wrong; rm -f /tmp/fir-run/wrong/*
n=0
for f in ${@:-tests/wrong/*.rs}; do
  k=$(basename $f .rs)
  awk -v d=$d/$k 'sub(/^\/\/# /, "") { o = d "-" $0 ".rs"; next } { print > o }' $f
done
one() {
  f=$1; b=${f%.rs}; grep -q 'fn main' $f || echo 'fn main() {}' >> $f
  h=$(md5sum < $f | cut -c1-20); c=~/.cache/fir-wrong
  [ -f $c/$h ] || { ~/.cargo/bin/rustc -A warnings --edition 2021 --emit=metadata -o $b.m $f 2> $b.rerr && echo right > $c/$h || echo wrong > $c/$h; }
  r=$(cat $c/$h)
  timeout -s KILL 10 ${FIR:-./target/release/fir} a=$f -o $b.out > $b.err 2>&1; e=$?
  [ $e = 0 ] && w=right || w=wrong
  [ $e -gt 1 ] && w="crash"
  [ $w = $r ] || { echo "$(basename $b): rustc says $r, and Fir says $w"; [ $w = wrong ] && head -4 $b.err; }
  case $b in *right-*) [ $r = right ] || echo "$(basename $b): rustc refuses it";; *) [ $r = wrong ] || echo "$(basename $b): rustc accepts it";; esac
}
for f in $d/*.rs; do one $f > ${f%.rs}.say & n=$((n+1)); [ $((n%16)) = 0 ] && wait; done; wait
cat $d/*.say; echo "$n programs, $(cat $d/*.say | grep -c ': rustc') not as they should be"
