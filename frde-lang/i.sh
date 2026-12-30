#!/bin/sh
cd "$(dirname "$0")"; mkdir -p target/run; export CARGO_MANIFEST_DIR=$PWD FRDE_STD=$PWD/std/lib.frde
rm -rf target/run/by-itself target/run/keep
frde=$(realpath "$(which "${FRDE:-./target/frde}")"); unset FRDE_KEEP

# The compiler that made itself has to make the same one again, to the last byte.
itself() { $frde $(./own.sh) -o target/run/by-itself && cmp target/run/by-itself target/frde; }

# And with what it kept from the last time, it has to make the same as without. In these programs, a line that starts with
# `//3 ` is only there from the third step on, and one that ends with `//-3` only until then.
step() {
  awk -v n=$1 '{
    if (match($0, /^\/\/[0-9]+ /)) { if (substr($0, 3, RLENGTH - 3) + 0 > n) next; sub(/^\/\/[0-9]+ /, "") }
    if (match($0, /\/\/-[0-9]+$/) && substr($0, RSTART + 3) + 0 <= n) next
    print
  }' tests/$2.rs
}
# both keep dir [NAME=value]: makes the program in this folder in full and with what was kept.
both() {
  (cd $2 && env $3 $frde $1.rs -o full > full.txt 2>&1) &
  (cd $2 && env $3 FRDE_TIMES=1 FRDE_KEEP=../kept $frde $1.rs -o again > again.txt 2>&1); wait
}
same() { cmp $1/full $1/again || { echo "keep: $1 is another program with what was kept"; tail -3 $1/again.txt; exit 1; }; }
# The bytes that are so far in what was kept get another last bit, so they're never what they were.
damage() {
  cp $o/right $kept
  for at in $@; do
    b=$(od -An -tu1 -j$at -N1 $o/right)
    printf "\\$(printf %03o $((b ^ 1)))" | dd of=$kept bs=1 seek=$at conv=notrunc 2> /dev/null
  done
}

# What was made fast. In each step some functions are made again, but not all.
fast() {
  d=$o/$2; mkdir -p $d; step $1 keep > $d/keep.rs; both keep $d; same $d
  set -- $2 $3 $(sed -n 's/.* keep: \([0-9]*\) kept, \([0-9]*\) new$/\1 \2/p' $d/again.txt)
  case $2 in all) ok=$(($3 == 0 && $4 > 0));; none) ok=$(($3 > 0 && $4 == 0));; some) ok=$(($3 > $4 && $4 > 0));; esac
  [ "$ok" = 1 ] || { echo "keep: in step $1 $2 should be new, but $3 were kept and $4 are new"; exit 1; }
}
all_fast() {
  o=target/run/keep/fast; last=$(grep -o '^//[0-9]* ' tests/keep.rs | tr -dc '0-9\n' | sort -n | tail -1)
  fast 0 0 all; fast 0 same none
  # One more line moves everything after it, and that alone changes no function.
  fast 1 1 none
  for i in $(seq 2 $last); do fast $i $i some; done
  # What was there before the last step is still kept.
  fast $((last - 1)) back none
  # Something that was damaged doesn't count: in the list, in a function, or because the end is missing.
  kept=$(ls $o/kept/* | grep -v front); cp $kept $o/right
  damage 100; fast $last list all
  # Now there is only what is needed.
  cp $kept $o/right; size=$(stat -c %s $kept)
  for i in $(seq 0 9); do damage $((size - 1 - (size / 3) * i / 10)); fast $last damaged some; done
  head -c $((size / 3 * 2)) $o/right > $kept; fast $last short some
}

# The first half. The program says what has to be kept of it in each step.
half() {
  d=$o/$2; mkdir -p $d; step $1 $prog > $d/$prog.rs
  { echo "some words"; [ $1 -lt 10 ] || echo "and more"; } > $d/words.txt
  echo 'pub struct Twin(pub u32);' > $d/twin.rs
  was=$(cat $o/kept/*.front 2> /dev/null | cksum); both $prog $d FRDE_WORDS=$(($1 < 11 ? 1 : 11))
  if [ $3 = wrong ]; then
    # Which number a closure has in a mistake is luck.
    for f in full again; do sed '/ ms  /d; s/closure#[0-9]*/closure/g' $d/$f.txt > $d/$f.said; done
    cmp $d/full.said $d/again.said && [ -s $d/full.txt ] && [ ! -e $d/full ] || { echo "keep: $d says that something else is wrong"; exit 1; }
    return
  fi
  same $d; got=half; grep -q ' ms  declarations' $d/again.txt && got=anew
  [ $got = half ] && [ "$was" != "$(cat $o/kept/*.front | cksum)" ] && got=much
  [ $got = $3 ] || { echo "keep: $d should be $3, but it's $got"; exit 1; }
}
all_steps() {
  prog=$1; o=target/run/keep/$prog; mkdir -p $o; half 0 0 anew; half 0 same half
  sed -n 's,^//= \([0-9]* [a-z]*\) .*,\1,p' tests/$prog.rs > $o/steps
  while read -r last how; do half $last $last $how; done < $o/steps
}
all_half() {
  all_steps again
  # Damaged in who wrote it, in the list, in a function, or without its end.
  last=$(tail -1 $o/steps | cut -d' ' -f1); kept=$(echo $o/kept/*.front); cp $kept $o/right; size=$(stat -c %s $kept)
  damage 5; half $last who anew; damage 400; half $last list anew
  damage $(seq $((size / 2)) $((size / 100)) $((size - 1))); half $last damaged half
  head -c $((size * 9 / 10)) $o/right > $kept; half $last short half
}
# Which libraries it may name counts too.
libraries() {
  o=target/run/keep/may; mkdir -p $o; cd $o
  echo 'pub fn x() -> u32 { 5 }' > lib.rs; echo 'fn b() -> u32 { lib::x() } fn main() { println!("{}", b()) }' > prog.rs
  FRDE_KEEP=kept $frde lib=lib.rs prog=prog.rs -o out && ! FRDE_KEEP=kept $frde lib=lib.rs prog=prog.rs::std -o out 2> /dev/null && return
  echo "keep: a library is named that it may not name"; exit 1
}

# None of these needs another one.
all=; for part in itself all_fast all_half "all_steps found" libraries; do ($part) & all="$all $!"; done
bad=0; for p in $all; do wait $p || bad=1; done
[ $bad = 0 ] && echo "the same with what was kept"
