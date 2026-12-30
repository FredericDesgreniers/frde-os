#!/bin/sh
# Contracts and proofs. `//# name stops what` has to compile, and to stop with these words.
# `//# name refused what` may not compile, and has to say this, and `//# name web what` not for a web page. What is right has to be proven and to work.
cd "$(dirname "$0")"; d=target/run/prove; mkdir -p $d; rm -f target/run/prove/*
frde=${FRDE:-./target/frde}
n=0; bad=0
for f in tests/prove/*.out; do
  b=$(basename $f .out); n=$((n+1))
  $frde a=tests/prove/$b.frde -o $d/$b > $d/$b.say 2>&1 && $d/$b 2>&1 | cmp - $f || { echo "$b: isn't right"; head -5 $d/$b.say; bad=$((bad+1)); }
done
awk -v d=$d 'sub(/^\/\/# /, "") { n = $1; k = $2; sub(/^[^ ]* [^ ]* ?/, ""); print k " " $0 > (d "/" n ".want"); o = d "/" n ".frde"; next } { print > o }' tests/prove/wrong.frde
for f in $d/*.frde; do
  b=${f%.frde}; n=$((n+1)); read -r k what < $b.want
  [ $k = web ] && w=--web && k=refused || w=
  timeout 300 $frde a=$f $w -o $b.out > $b.err 2>&1; e=$?
  if [ $k = refused ]; then ok=$([ $e = 1 ] && grep -qF -- "$what" $b.err && echo y)
  else ok=$([ $e = 0 ] && ! timeout 300 $b.out > $b.err 2>&1 && grep -qF -- "$what" $b.err && echo y); fi
  [ "$ok" ] || { bad=$((bad+1)); echo "$(basename $b): $k $what"; head -4 $b.err; }
done
# A crate only sees the others that it's said to use, and `std` only if it doesn't do without.
echo 'pub fn f() {}  #[macro_export] macro_rules! m { () => {} }' > $d/one.rs
use() { # yes or no, the crates it may name, and the program
  n=$((n+1)); echo "$3" > $d/two.rs
  timeout 300 $frde one=$d/one.rs:: two=$d/two.rs::$2 -o $d/two > $d/two.err 2>&1; e=$?
  [ $e = $([ $1 = yes ] && echo 0 || echo 1) ] || { bad=$((bad+1)); echo "a crate that may use '$2' ($1): $3"; head -4 $d/two.err; }
}
for p in 'fn main() { one::f() }' 'fn main() { ::one::f() }' 'use one::f; fn main() { f() }' 'use one as o; fn main() { o::f() }' 'extern crate one; fn main() { one::f() }' 'fn main() { one::m!() }'; do
  use yes one "$p"; use no "" "$p"
done
use yes "" 'fn main() { std::process::id(); }'
use no "" '#![no_std] fn main() { std::process::id(); }'
use yes "" '#![no_std] extern crate std; fn main() { std::process::id(); }'
# In a ring of functions that call each other, one that fails takes the others with it, whichever is looked at first.
printf '%s\n' '#[inline(never)] fn f(n: u32, a: &[u8]) -> u8 { let x = if n > 0 { g(n - 1, a) } else { 0 }; x ^ a[n as usize] }' \
  '#[inline(never)] fn g(n: u32, a: &[u8]) -> u8 { if n > 0 { f(n - 1, a) } else { 1 } }' \
  '#[inline(never)] fn even(n: u32) -> bool { n == 0 || odd(n - 1) }' '#[inline(never)] fn odd(n: u32) -> bool { n != 0 && even(n - 1) }' \
  'fn main() { println!("{} {}", f(1, &[1, 2]), even(9)); }' > $d/ring.rs
ring() { # yes or no, the function
  n=$((n+1)); echo "$2" > $d/ring.names
  timeout 10 $frde check --proven $d/ring.names $d/ring.rs > $d/ring.err 2>&1; e=$?
  [ $e = $([ $1 = yes ] && echo 0 || echo 1) ] || { bad=$((bad+1)); echo "$2 in a ring is proven, or not ($1)"; head -4 $d/ring.err; }
}
ring no f; ring no g; ring yes even; ring yes odd
echo "$n programs, $bad not as they should be"; [ $bad = 0 ]
