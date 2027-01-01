#!/bin/sh
# Random input for each layer that has a test for it: r.sh [how many] [first seed]. What a function does has to be the same before and
# after it's made fast, and then as instructions of this processor, and as WebAssembly, in Node. Those take longer for each, so there are fewer of them.
# And small programs, with `r.sh lives [how many] [first seed]` only those: none that the compiler accepts may look at something that is gone.
# With `r.sh rules`, the same for a compiler that forgets a rule, for each of those in `layers/lives/rules.txt`: that has to be noticed.
cd "$(dirname "$0")"; . ./mac.sh; . ./turn.sh; turn build
mkdir -p target/run; k=4
export FRDE_STD=$PWD/std/lib.frde; frde=$(realpath ${FRDE:-./target/frde})
fast() {
  n=${1:-60000}; from=${2:-1}; o=target/run/random; rm -f $o $o.* $o-web* $o-code*
  l="random=layers/fast/tests/random.frde::frde_base,frde_ir,frde_fast"
  CARGO_MANIFEST_DIR=$PWD $frde $(./own.sh sound | head -n 3) $l -o $o || return 1
  CARGO_MANIFEST_DIR=$PWD $frde $(./own.sh | head -n 4) $l code=layers/code/tests/random.frde::frde_base,frde_ir,frde_fast,frde_code,random -o $o-code || return 1
  CARGO_MANIFEST_DIR=$PWD $frde $(./own.sh) $l web=tests/web/random.frde::frde_base,frde_ir,frde_fast,random,frde -o $o-web || return 1
  for i in $(seq 0 $((k-1))); do
    { $o $((n/k)) $((from+i*n/k)); w=$o-web.$i; m=$((n/k/20)); $o-code $m $((from+i*m)) && $o-web $w $m $((from+i*m)) && node tests/web/random.mjs $w; } > $o.$i 2>&1 &
  done; wait
  cat $o.?; [ "$(cat $o.? | grep -c '^[0-9]* seeds')" = $k ] && [ "$(cat $o.? | grep -c ' on this processor, ')" = $k ] && [ "$(cat $o.? | grep -c 'as WebAssembly.$')" = $k ]
}
lives() {
  n=${1:-4000}; from=${2:-1}; rm -f target/run/lives target/run/lives.?.txt
  $frde a=layers/lives/tests/random.frde -o target/run/lives || return 1
  for i in $(seq 0 $((k-1))); do target/run/lives $frde target/run/lives.$i $((n/k)) $((from+i*n/k)) > target/run/lives.$i.txt 2>&1 & done; wait
  cat target/run/lives.?.txt; [ "$(cat target/run/lives.?.txt | grep -c ' 0 bad$')" = $k ]
}
each_rule_is_there_once() {
  perl -e '
    open R, "layers/lives/rules.txt"; my @rules = grep !/^#/, <R>; local $/;
    for (@rules) {
      my ($file, $old) = split / \| /; $old =~ s/\\n/\n/g; $file = "layers/lives/src/$file" if $file !~ m|/|;
      open F, $file; my $s = <F>; my $n = () = $s =~ /\Q$old\E/g;
      if ($n != 1) { print "layers/lives/rules.txt: this is there $n times in $file: $old\n"; $bad = 1 }
    }
    exit($bad || !@rules)'
}
# Without one of the rules in `layers/lives/rules.txt`, some of these have to be bad.
rules() {
  n=${1:-1000}; from=${2:-1}; all=target/run/rules; rm -rf $all; mkdir -p $all; ln -sfn "$(realpath ../crates)" $all/crates
  $frde a=layers/lives/tests/random.frde -o $all/lives || return 1
  grep -v '^#' layers/lives/rules.txt | {
    i=0; while IFS= read -r rule; do
      i=$((i+1)); one $((100+i)) "$rule" $n $from & [ $((i%k)) = 0 ] && wait
    done; wait; }
  cat $all/*.say; ! grep -qv '^noticed' $all/*.say
}
one() {
  # Without a folder, it's a file of `lives`.
  file=${2%% | *}; case $file in */*) from=${file%/*};; *) from=layers/lives/src;; esac
  d=$all/$1; mkdir $d; cp -r $from $d/src
  who=$(RULE=$2 D=$d perl -e '
    my ($file, $old, $new, $who, $why) = split / \| /, $ENV{RULE}; s/\\n/\n/g for $old, $new;
    $file =~ s|.*/||; my $f = "$ENV{D}/src/$file"; local $/; open F, $f; my $s = <F>; close F;
    my $n = () = $s =~ /\Q$old\E/g; $s =~ s/\Q$old\E/$new/; open F, ">$f"; print F $s; close F; print $n == 1 ? $who : "nobody"')
  why=${2##* | }; say() { echo "$1: $why" > $d.say; }
  [ $who = nobody ] && { say "ISN'T THERE ONCE"; return; }
  CARGO_MANIFEST_DIR=$PWD timeout -s KILL 60 $frde $(./own.sh | sed "s|=$from/|=$d/src/|") -o $d/frde > $d/err 2>&1 || { say "CAN'T BE COMPILED"; return; }
  if [ $who = random ]; then
    timeout -s KILL 100 $all/lives $d/frde $d/x $3 $4 > $d/out 2>&1
    bad=$(sed -n 's/^[0-9]* seeds.*, \([0-9]*\) bad$/\1/p' $d/out); [ "${bad:-0}" != 0 ]
  else
    awk -v n="$who" 'sub(/^\/\/# /, "") { on = $1 == n; next } on' tests/wrong/*.frde > $d/a.frde; grep -q 'fn main' $d/a.frde || echo 'fn main() {}' >> $d/a.frde
    # What is wrong is accepted without the rule, and what is right is refused.
    timeout -s KILL 60 $d/frde check a=$d/a.frde > $d/out 2>&1; e=$?
    case $who in right-*) [ $e = 1 ];; *) [ $e = 0 ];; esac
  fi && say "noticed by $who${bad:+, $bad times}" || say "NOT NOTICED by $who"
}
case $1 in lives) shift; lives "$@";; rules) shift; rules "$@";; "") each_rule_is_there_once && fast && lives;; *) fast "$@";; esac
