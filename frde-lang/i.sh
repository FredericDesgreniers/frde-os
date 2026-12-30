#!/bin/sh
# The compiler that made itself has to make the same one again, to the last byte.
cd "$(dirname "$0")"; mkdir -p target/run; export CARGO_MANIFEST_DIR=$PWD FRDE_STD=$PWD/std/lib.frde
rm -f target/run/by-itself
frde=$(realpath "$(which "${FRDE:-./target/frde}")"); unset FRDE_KEEP
$frde $(./own.sh) -o target/run/by-itself && cmp target/run/by-itself target/frde || exit 1

# And with what it kept from the last time, it has to make the same as without. In `tests/keep.rs`, a line that starts with
# `//3 ` is only there from the third step on, and one that ends with `//-3` only until then. In each step some functions
# are made again, but not all.
o=target/run/keep; rm -rf $o; mkdir -p $o
step() { awk -v n=$1 '{ if (match($0, /^\/\/[0-9]+ /)) { if (substr($0, 3, RLENGTH - 3) + 0 > n) next; sub(/^\/\/[0-9]+ /, "") } else if (match($0, /\/\/-[0-9]+$/) && substr($0, RSTART + 3) + 0 <= n) next; print }' tests/keep.rs; }
last=$(grep -o '^//[0-9]* ' tests/keep.rs | tr -dc '0-9\n' | sort -n | tail -1)
same() {
  mkdir -p $o/$2; step $1 > $o/$2/keep.rs
  (cd $o/$2 && $frde keep.rs -o full > full.txt 2>&1) &
  (cd $o/$2 && FRDE_TIMES=1 FRDE_KEEP=../kept $frde keep.rs -o again > again.txt 2>&1); wait $!
  cmp $o/$2/full $o/$2/again || { echo "keep: step $2 is another program with what was kept"; tail -3 $o/$2/again.txt; exit 1; }
  set -- $2 $3 $(sed -n 's/.* keep: \([0-9]*\) kept, \([0-9]*\) new$/\1 \2/p' $o/$2/again.txt)
  case $2 in all) ok=$(($3 == 0 && $4 > 0));; none) ok=$(($3 > 0 && $4 == 0));; some) ok=$(($3 > $4 && $4 > 0));; esac
  [ "$ok" = 1 ] || { echo "keep: in step $1 $2 should be new, but $3 were kept and $4 are new"; exit 1; }
}
same 0 0 all; same 0 same none
# One more line moves everything after it, and that alone changes no function.
same 1 1 none
for i in $(seq 2 $last); do same $i $i some; done
# What was there before the last step is still kept.
same $((last - 1)) back none
# Something that was damaged doesn't count: in the list, in a function, or because the end is missing.
kept=$(echo $o/kept/*); cp $kept $o/right; size=$(stat -c %s $kept)
# It gets another last bit, so it's never what it was.
damage() {
  cp $o/right $kept; b=$(od -An -tu1 -j$1 -N1 $o/right)
  printf "\\$(printf %03o $((b ^ 1)))" | dd of=$kept bs=1 seek=$1 conv=notrunc 2> /dev/null
}
damage 100; same $last list all
# Now there is only what is needed.
cp $kept $o/right; size=$(stat -c %s $kept)
for i in $(seq 0 9); do damage $((size - 1 - (size / 3) * i / 10)); same $last damaged some; done
head -c $((size / 3 * 2)) $o/right > $kept; same $last short some
echo "the same with what was kept"
