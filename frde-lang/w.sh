#!/bin/sh
# What is wrong has to be refused. What is in right.frde, or as `//# right-name`, has to be accepted, and to print what tests/wrong/right.out says.
# `//# name more` is something that Rust refuses and frde-lang takes on purpose.
cd "$(dirname "$0")"; . ./mac.sh; d=target/run/wrong; mkdir -p target/run/wrong; rm -f target/run/wrong/*
n=0
for f in ${@:-tests/wrong/*.frde}; do
  k=$(basename $f .frde)
  awk -v d=$d/$k 'sub(/^\/\/# /, "") { o = d "-" $1 ($2 ? "+more" : "") ".frde"; next } o { print > o }' $f
done
awk -v d=$d 'sub(/^\/\/# /, "") { o = d "/" $1 ".want"; printf "" > o; next } { print > o }' tests/wrong/right.out
one() {
  f=$1; b=${f%.frde}; k=$(basename $b); grep -q 'fn main' $f || echo 'fn main() {}' >> $f
  # Each takes less than a second. One without an end isn't refused, and nobody should wait long for it.
  with=; case $k in json-*) with="fos_json_derive=std/json_derive.frde fos_json=../crates/json/src/lib.frde::fos_json_derive";; esac
  timeout -s KILL 60 ${FRDE:-./target/frde} $with a=$f -o $b.out > $b.err 2>&1; e=$?
  case $k in
    *+more) [ $e = 0 ] || { echo "$k: frde-lang refuses it now"; head -4 $b.err; };;
    *right-*) [ $e = 0 ] || { echo "$k: is right, and is refused"; head -4 $b.err; return; }
      # This one waits for itself, so that is how it ends.
      case $k in *-race_rw_guard_ref) s=10;; *) s=300;; esac
      timeout -s KILL $s $b.out 2>&1 | cmp -s - $b.want || echo "$k: prints something else";;
    *) [ $e = 1 ] || echo "$k: is wrong, and isn't refused ($e)";;
  esac
}
for f in $d/*.frde; do one $f > ${f%.frde}.say & n=$((n+1)); [ $((n%16)) = 0 ] && wait; done; wait
cat $d/*.say; bad=$(cat $d/*.say | grep -c '^[a-z]*-[a-z_0-9+-]*: '); echo "$n programs, $bad not as they should be"; [ $bad = 0 ]
