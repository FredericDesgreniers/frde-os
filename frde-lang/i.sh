#!/bin/sh
cd "$(dirname "$0")"; . ./mac.sh; mkdir -p target/run; export CARGO_MANIFEST_DIR=$PWD FRDE_STD=$PWD/std/lib.frde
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
  }' tests/$2.frde
}
# both keep dir [NAME=value]: makes the program in this folder in full and with what was kept.
both() {
  (cd $2 && env $3 $frde $1.frde -o full > full.txt 2>&1) &
  (cd $2 && env $3 FRDE_TIMES=1 FRDE_KEEP=../kept $frde $1.frde -o again > again.txt 2>&1); wait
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
  d=$o/$2; mkdir -p $d; step $1 keep > $d/keep.frde; both keep $d; same $d
  set -- $2 $3 $(sed -n 's/.* keep: \([0-9]*\) kept, \([0-9]*\) new$/\1 \2/p' $d/again.txt)
  case $2 in all) ok=$(($3 == 0 && $4 > 0));; none) ok=$(($3 > 0 && $4 == 0));; some) ok=$(($3 > $4 && $4 > 0));; esac
  [ "$ok" = 1 ] || { echo "keep: in step $1 $2 should be new, but $3 were kept and $4 are new"; exit 1; }
}
all_fast() {
  o=target/run/keep/fast; last=$(grep -o '^//[0-9]* ' tests/keep.frde | tr -dc '0-9\n' | sort -n | tail -1)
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
  cp $kept $o/right; size=$(($(wc -c < $kept)))
  for i in $(seq 0 9); do damage $((size - 1 - (size / 3) * i / 10)); fast $last damaged some; done
  head -c $((size / 3 * 2)) $o/right > $kept; fast $last short some
}

# The first half. The program says what has to be kept of it in each step.
half() {
  d=$o/$2; mkdir -p $d; step $1 $prog > $d/$prog.frde
  { echo "some words"; [ $1 -lt 10 ] || echo "and more"; } > $d/words.txt
  echo 'pub struct Twin(pub u32);' > $d/twin.frde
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
  sed -n 's,^//= \([0-9]* [a-z]*\) .*,\1,p' tests/$prog.frde > $o/steps
  while read -r last how; do half $last $last $how; done < $o/steps
}
all_half() {
  all_steps again
  # Damaged in who wrote it, in the list, in a function, or without its end.
  last=$(tail -1 $o/steps | cut -d' ' -f1); kept=$(echo $o/kept/*.front); cp $kept $o/right; size=$(($(wc -c < $kept)))
  damage 5; half $last who anew; damage 400; half $last list anew
  damage $(seq $((size / 2)) $((size / 100)) $((size - 1))); half $last damaged half
  head -c $((size * 9 / 10)) $o/right > $kept; half $last short half
}
# Which libraries it may name counts too.
libraries() {
  o=target/run/keep/may; mkdir -p $o; cd $o
  echo 'pub fn x() -> u32 { 5 }' > lib.frde; echo 'fn b() -> u32 { lib::x() } fn main() { println!("{}", b()) }' > prog.frde
  FRDE_KEEP=kept $frde lib=lib.frde prog=prog.frde -o out && ! FRDE_KEEP=kept $frde lib=lib.frde prog=prog.frde::std -o out 2> /dev/null && return
  echo "keep: a library is named that it may not name"; exit 1
}

# What a library has wrong only counts for who uses it, or with `--all`. It's the same with what was kept, and what comes before a change.
says() { # yes or no, whether it's right, and with yes also what the program prints
  for keep in "" kept; do
    FRDE_KEEP=$keep $frde lib=lib.frde prog=prog.frde -o out > say 2>&1; e=$?
    [ $e = $([ $1 = yes ] && echo 0 || echo 1) ] || { echo "unused: ${3:-$2} (kept: ${keep:-nothing}) should be $1"; head -4 say; exit 1; }
    [ $1 = yes ] || ! $frde --all lib=lib.frde prog=prog.frde -o all > /dev/null 2>&1 || { echo "unused: ${3:-$2} is right with --all"; exit 1; }
    [ $1 = no ] || [ "$(./out)" = "$2" ] || { echo "unused: ${3:-$2} (kept: ${keep:-nothing}) prints something else"; exit 1; }
  done
}
unused() {
  o=target/run/keep/unused; mkdir -p $o; cd $o
  echo 'fn main() { println!("{}", lib::five()) }' > five.frde
  main() { echo "fn main() { println!(\"{}\", $1) }" > prog.frde; }
  lib() { printf '%s\n' 'pub fn five() -> u32 { 5 }' "$@" > lib.frde; }
  wrong='pub fn wrong() -> u32 { "five" }'; right='pub fn wrong() -> u32 { 6 }'
  lib "$right"; main 'lib::five()'; says yes 5
  lib "$wrong"; says yes 5
  $frde --all lib=lib.frde prog=prog.frde -o out 2> /dev/null && { echo "unused: --all doesn't find it"; exit 1; }
  main 'lib::five() + 0 * lib::wrong()'; says no "a wrong one that is used"
  lib "$right"; says yes 5; main 'lib::wrong()'; says yes 6; lib "$wrong"; says no "one that was right"
  # Who gives something away twice is found later than who has the wrong type.
  lib 'pub fn twice(s: String) -> u32 { drop(s); drop(s); 1 }'; main 'lib::five()'; says yes 5; main 'lib::twice(String::new())'; says no "one that uses what is gone"
  lib 'const HOW_MANY: usize = "5"; pub fn many() -> usize { [0u8; 3].len() + HOW_MANY }'; main 'lib::five()'; says yes 5; main 'lib::many()'; says no "a constant that a used one needs"
  lib 'const _: () = assert!(five_too() == 6); const fn five_too() -> u32 { 5 }'; main 'lib::five()'; says no "a check of the library"
  # What is only read as a number, for a type or a pattern.
  number() { lib "$1"; main 'lib::five()'; says yes 5; main "$2"; says no "a constant that is only read as a number: $1, $2"; }
  number 'pub const W: usize = 3u32;' '[0u8; lib::W].len()'
  number 'const W: usize = 3u32; pub fn w() -> usize { [0u8; W].len() }' 'lib::w()'
  number 'pub const W: u8 = 256;' '[0u8; lib::W as usize].len()'
  number 'const V: usize = 3u8; pub const W: usize = V + 1;' '[0u8; lib::W].len()'
  number 'pub const W: char = 4294967295; pub fn w<const N: char>() -> char { N }' 'lib::w::<{ lib::W }>()'
  number 'pub const W: u32 = 3usize;' 'match 3u32 { lib::W => 1, _ => 2 }'
  number 'pub const W: u32 = 3usize;' 'match 3u32 { 0..=lib::W => 1, _ => 2 }'
  number 'pub const W: [u32; 3] = "x";' '[0u8; lib::W.len()].len()'
  number 'pub const W: &[u32] = &["x", "y"];' '[0u8; lib::W.len()].len()'
  number 'pub trait Bad { fn new() -> Self; } const L: [usize; 1] = [size_of::<&dyn Bad>()]; pub fn w() -> usize { [0u8; L.len()].len() }' 'lib::w()'
  number 'const W: isize = 3u32; pub mod m { macro_rules! e { () => { #[repr(isize)] pub enum E { A = super::W } } } pub fn w() -> isize { e!(); E::A as isize } }' 'lib::m::w()'
  # These change what others mean, so they are always looked at.
  is='pub trait Is { fn is(&self) -> u32 { 1 } } impl Is for &u32 {} macro_rules! is { ($t:ty) => { impl Is for $t { fn is(&self) -> u32 { 2 } } } } macro_rules! more { ($($t:tt)*) => { is!($($t)*); } }'
  main '{ use lib::Is; (&5u32).is() }'
  lib "$is"; says yes 1; lib "$is pub fn unused() { more!(u32); }"; says yes 2; lib "$is"; says yes 1
  lib "$is pub fn unused() { fn inside() { more!(u32); } }"; says yes 2
  lib "$is mod m { pub(crate) use is as other; } use m::other; pub fn unused() { other!(u32); }" 'pub fn hides() -> impl Fn() -> u32 { || 3 }'; says yes 2; main 'lib::hides()()'; says yes 3
  main '{ use lib::Is; (&5u32).is() }'; lib "$is" 'macro_rules! does { ($e:expr) => { pub fn unused() { $e } } } does!({ impl Is for u32 { fn is(&self) -> u32 { 4 } } });'; says yes 4
  # What a macro makes can declare more by itself, and others that declare something can look for it too.
  for more in 'macro_rules! f { () => { fn q() { is!(u32); } } } pub fn unused() { f!{} }' 'macro_rules! f { () => { const Q: u32 = { is!(u32); 3 }; } } pub fn unused() { f!{} }' \
      'macro_rules! f { () => { fn q() { g!{} } } } macro_rules! g { () => { fn r() { more!(u32); } } } pub fn unused() { f!{} }'; do lib "$is" "$more"; says yes 2; done
  main 'lib::looks()'; looks='pub fn looks() -> u32 { is!(u8); (&5u32).is() }'
  lib "$is" "$looks" 'pub fn unused() { is!(u32); }'; says yes 2; lib "$is" "$looks" 'macro_rules! f { () => { fn q() { is!(u32); } } } pub fn unused() { f!{} }'; says yes 2
  lib "$is" 'pub fn looks() -> u32 { is!(u8); 5u16.is() }' 'pub fn unused() { is!(u16); }'; says no "one that declares something before another declares what it needs"
  lib "$is" 'pub fn unused() { is!(u16); }' 'pub fn looks() -> u32 { is!(u8); 5u16.is() }'; says yes 2
  main 'lib::text()'; lib 'macro_rules! f { () => { fn q() { f!{} } } } pub fn text() -> u32 { f!{} 5 }'; says no "a macro that makes functions that call it"
  lib 'macro_rules! f { () => { fn q() { f!{} } fn r() { f!{} } } } pub fn text() -> u32 { f!{} 5 }'; says no "a macro that makes two functions that call it"
  # Many threads find one of these each.
  lib $(awk 'BEGIN { for (i = 0; i < 40; i++) printf "macro_rules! m%d { () => { fn q%d() { m%d!{} } fn r%d() { m%d!{} } } } fn a%d() { m%d!{} } ", i, i, i, i, i, i, i }') 'pub fn text() -> u32 { 5 }'
  for n in 1 2 3 4 5 6 7 8; do $frde --all lib=lib.frde prog=prog.frde -o out 2>&1 | grep '^error: a macro makes'; done | sort | uniq -c | grep -q '^ *8 ' || { echo "unused: it's luck which function a macro makes over and over"; exit 1; }
  lib $(awk 'BEGIN { printf "macro_rules! endless { () => { "; for (i = 0; i < 300; i++) printf "fn q%d() { endless!{} } ", i; print "} } pub fn text() -> u32 { endless!{} 5 }" }')
  timeout 10 $frde lib=lib.frde prog=prog.frde -o out > /dev/null 2>&1; [ $? = 1 ] || { echo "unused: many functions that a macro makes over and over aren't stopped soon"; exit 1; }
  # A macro that a macro makes is only known once a body that calls that is checked.
  ends='macro_rules! ends { () => { fn z() {} } }'
  lib "$ends" $(awk 'BEGIN { printf "macro_rules! endless { () => { macro_rules! again { () => { endless!{} } } fn g() { again!{} } "; for (i = 0; i < 100; i++) printf "fn q%d() { ends!{} } ", i; print "} } pub fn text() -> u32 { endless!{} 5 }" }')
  timeout 10 $frde lib=lib.frde prog=prog.frde -o out 2>&1 | grep -q 'a macro makes `g`' || { echo "unused: many functions that a macro in a macro makes over and over aren't stopped soon"; exit 1; }
  lib 'macro_rules! endless { () => { macro_rules! again { () => { endless!{} } } fn g() { again!{} } fn h() { again!{} } } } pub fn text() -> u32 { endless!{} 5 }'
  $frde lib=lib.frde prog=prog.frde -o out 2>&1 | grep -q 'a macro makes `g`' || { echo "unused: a macro in a macro makes two functions over and over, and nobody says which"; exit 1; }
  main '{ use lib::Is; (&5u32).is() }'; lib "$is" 'macro_rules! f { () => { macro_rules! again { () => { is!(u32); } } fn q() { again!{} } } } pub fn unused() { f!{} }'; says yes 2; main 'lib::text()'
  # Functions that others make while the last ones are checked, after a trait was declared.
  late='macro_rules! e { () => { fn z() {} } } macro_rules! f { () => { fn q() { e!{} } } } macro_rules! t { () => { trait T {} } } pub fn text() -> u32 { f!{} 5 }'
  lib "$late" 'pub fn other() { t!{} }'; says yes 5
  lib "$late" 'pub fn other() -> usize { t!{} let s; { let x = String::from("x"); s = &x; } s.len() }'; says no "one that uses what is gone, in what declares a trait"
  # What is found out before all is declared doesn't stay: the type behind an `impl Trait`, and that something has no `Drop`.
  of='use std::fmt::Display; pub trait Of { type O: Display; fn of(&self) -> Self::O; } impl Of for &u32 { type O = String; fn of(&self) -> String { "first".to_string() } }
    macro_rules! of { ($t:ty, $n:expr) => { impl Of for $t { type O = u64; fn of(&self) -> u64 { $n } } } }'
  lib "$of" 'pub fn text() -> impl Display { of!(u8, 3); (&5u32).of() } pub fn unused() { of!(u32, 81985529216486895); }'; says yes 81985529216486895
  lib "$of" 'pub fn text() -> impl Display { let v = (&5u32).of(); { of!(u32, 81985529216486895); } v }'; says yes 81985529216486895
  lib "$of" 'pub fn text() -> u64 { all().sum() } pub fn all() -> impl Iterator<Item = u64> { of!(u8, 3); let n = (&5u32).of(); [1u64, 2].into_iter().map(move |x| x + n.to_string().len() as u64) } pub fn unused() { of!(u32, 1234567); }'; says yes 17
  lib 'macro_rules! t { () => { trait T { fn t(&self) {} } } } pub fn text() -> impl std::fmt::Display { t!{} 5u32 } pub fn also() -> String { text().to_string() } pub fn unused() { t!{} }'; says yes 5; main 'lib::also()'; says yes 5; main 'lib::text()'
  dropped='macro_rules! d { () => { impl Drop for S<'"'_"'> { fn drop(&mut self) { assert!(!self.0.is_empty()) } } } } pub struct S<'"'a>(pub &'a str);"
  lib "$dropped" 'pub fn text() -> u32 { d!{} let s; let x = String::from("x"); s = S(&x); 3 }'; says no "one that is dropped after what it has in it"
  lib "$dropped" 'pub fn text() -> u32 { d!{} let x = String::from("x"); let _s = S(&x); 3 }'; says yes 3
  # What nobody needs isn't even parsed.
  main 'lib::five()'; lib 'pub fn no_words() -> u32 { 5 5 }'; says yes 5
  $frde --all lib=lib.frde prog=prog.frde -o out 2> /dev/null && { echo "unused: --all doesn't parse it"; exit 1; }
  main 'lib::no_words()'; says no "one that isn't in our language"
  lib 'pub fn no_end() -> u32 { ('; main 'lib::five()'; says no "a brace without an end"
  lib 'pub fn items() -> u32 { const TWO: u32 = 2; fn three() -> u32 { 3 } struct S(u32); S(TWO + three()).0 }'; main 'lib::items()'; says yes 5
  lib 'pub fn of_each() -> u32 { thread_local! { static N: std::cell::Cell<u32> = std::cell::Cell::new(7) } N.get() }'; main 'lib::of_each()'; says yes 7
  lib 'impl Clone for std::net::Ipv4Addr { fn clone(&self) -> Self { *self } }'; main 'lib::five()'; says no "a second impl for something of std"
  # Each kind of item in a body that nothing uses, also in a block in the middle of something.
  main '{ use lib::Is; (&5u32).is() }'; is='pub trait Is { fn is(&self) -> u32 { 1 } } impl Is for &u32 {}'; two='impl Is for u32 { fn is(&self) -> u32 { 2 } }'
  for in in "$two" "let _ = 2 * const { $two 3 };" "let _ = 2 * { $two 3 };" "unsafe { $two }" "let _ = || { $two };" "mod m { use crate::Is; $two }"; do lib "$is pub fn unused() { $in }"; says yes 2; done
  # Where our language doesn't take one, it says so.
  with='macro_rules! ty { ($t:ty) => { let _: $t; } } macro_rules! item { ($t:item) => { $t } } macro_rules! path { ($t:path) => { let _: $t; } } macro_rules! expr { ($t:expr) => { let _ = $t; } }
    macro_rules! length { ($t:expr) => { let _ = [0u8; $t]; } } macro_rules! arg { ($t:expr) => { g::<$t>() } } macro_rules! block { ($t:block) => { let _ = [0u8; if true { 3 } else $t]; } }
    macro_rules! call { ($t:path) => { let _: [u8; if true { 3 } else { $t!() }]; } } macro_rules! words { ($($t:tt)*) => { let _ = [0u8; $($t)*]; } } pub struct G<const N: usize>; fn g<const N: usize>() {}'
  all=; for number in "{ $two 3 }" "if true { 3 } else { $two 4 }" "if true { 3 } else { m!() }" "if true { 3 } else { let _x: Option<usize>= None; $two 4 }" "if true { 3 } else { size_of::<<u32 as Tr>::A>(); $two 4 }" \
      "if true { 3 } else { use m as n; n!() }" "if true { 3 } else { macro_rules! n { (\$a:tt) => { m!\$a } } n!(()) }" "if true { 3 } else { #[path = \"im.frde\"] mod f; 4 }"; do
   n=$((${n:-0} + 1)); (mkdir -p number$n; cd number$n; echo "use crate::Is; $two" > im.frde; cp ../prog.frde .
    for in in "enum E { A = $number }" "let _: [u8; $number];" "let _ = g::<{ $number }>();" "fn f(_: [u8; $number]) {}" "let _ = [0u8; $number];" "assert!([0u8; $number].len() == 3);" \
        "ty!([u8; $number]);" "item!(enum E { A = $number });" "path!(G<{ $number }>);" "expr!(g::<{ $number }>());" "length!($number);" "arg!($number);" "block!({ $number });" "words!($number);" "made!();" "call!(m);"; do
      lib "$is macro_rules! m { () => { { $two 4 } } } $with macro_rules! made { () => { let _ = [0u8; $number]; } } pub fn unused() { $in }"
      ! $frde lib=lib.frde prog=prog.frde -o out 2> say && grep -q "nothing can be declared in a number" say || { echo "unused: an impl in a number is lost: $in"; head -4 say; exit 1; }
    done) & all="$all $!"
  done
  for one in $all; do wait $one || exit 1; done
  lib 'pub trait Tr { type A; } impl Tr for u32 { type A = u8; } pub fn w() -> usize { let a: [u8; if true { 3 } else { let _x: Option<usize>= None; size_of::<<u32 as Tr>::A>() }] = [0; 3]; a.len() }'; main 'lib::w()'; says yes 3
  lib "$is" 'macro_rules! file { () => { #[path = "im.frde"] mod f; } } pub fn unused() { file!(); }'; echo "use crate::Is; $two" > im.frde; says no "a file that a macro in a function brings in"
  lib 'pub enum E { A = if true { 3 } else { panic!() } } pub fn w() -> isize { let _: [u8; if true { 3 } else { panic!("no {}", 1) }] = [0; if true { 3 } else { unreachable!() }]; E::A as isize }'; main 'lib::w()'; says yes 3
  for in in 'fn f() {}' 'struct S;' 'enum E { A }' 'trait T {}' 'const C: u8 = 1;' 'static S: u8 = 1;' 'type T = u8;' 'use std::fmt;' 'mod m {}' 'extern "C" { fn g(); }' 'macro_rules! m { () => {} }' 'unsafe fn f() {}' 'const fn f() {}' 'extern "C" fn f() {}' '#[derive(Clone)] struct S;'; do
    lib "pub fn unused() { $in }"; $frde --all lib=lib.frde prog=five.frde -o out > say 2>&1 || { echo "unused: $in"; head -3 say; exit 1; }
  done
  # An impl can make two of std clash that it doesn't name.
  main 'lib::five()'; lib 'use std::collections::HashMap; impl Iterator for HashMap<u64, u64> { type Item = u8; fn next(&mut self) -> Option<u8> { None } }'; says no "a map that is an iterator"
  lib 'use std::collections::HashMap; pub fn f() { impl Iterator for HashMap<u64, u64> { type Item = u8; fn next(&mut self) -> Option<u8> { None } } }'; says no "a map that is an iterator, in a function"
  lib 'use std::collections::HashMap; macro_rules! m { () => { impl Iterator for HashMap<u64, u64> { type Item = u8; fn next(&mut self) -> Option<u8> { None } } } } pub fn f() { m!() }'; says no "a map that is an iterator, by a macro"
  lib 'impl std::error::Error for Box<dyn std::error::Error> {}'; says no "a box of errors that is an error"
  lib 'impl !Sync for u32 {}'; says no "a number that threads can't share"
  lib 'impl Drop for std::time::Duration { fn drop(&mut self) {} }'; says no "a time that does something when it's dropped, and can be copied"
  lib 'pub fn f() { impl !Sync for u32 {} }'; says no "a number that threads can't share, in a function"
  lib 'macro_rules! m { () => { impl !Sync for u32 {} } } pub fn f() { m!() }'; says no "a number that threads can't share, by a macro"
  # The library that is read last has other features than the one whose body is parsed then.
  echo 'pub fn six() -> u32 { 6 }' > other.frde; main 'lib::which() + other::six()'
  lib '#[cfg(feature = "a")] const A: u32 = 1; #[cfg(not(feature = "a"))] const B: u32 = 2; pub fn which() -> u32 { #[cfg(feature = "a")] { return A; } #[cfg(not(feature = "a"))] { return B; } }'
  for f in a:7 b:8; do
    $frde lib=lib.frde:${f%:*} other=other.frde:c prog=prog.frde -o out && [ "$(./out)" = ${f#*:} ] || { echo "unused: a body is read with the features of another library"; exit 1; }
  done
  # A macro can put a call together from pieces.
  main '{ use lib::Is; (&5u32).is() }'
  is='pub trait Is { fn is(&self) -> u32 { 1 } } impl Is for &u32 {} macro_rules! c { () => { impl Is for u32 { fn is(&self) -> u32 { 2 } } } }'
  lib "$is" 'macro_rules! call { ($($m:ident)::+) => { $($m)::+!(); } } pub fn unused() { call!(c); }'; says yes 2
  lib "$is" 'macro_rules! call { ($a:tt $b:tt $c:tt) => { $a $c $b } } pub fn unused() { call!(c () !); }'; says yes 2
  lib "$is" 'macro_rules! call { ($a:tt $($b:tt)*) => { c $a () } } pub fn unused() { call!(!); }'; says yes 2
  lib 'pub struct A; macro_rules! c { () => { impl Drop for A { fn drop(&mut self) { println!("dropped") } } } } macro_rules! call { ($($m:ident)::+) => { $($m)::+!(); } }' 'pub fn unused() -> u32 { call!(c); 5 }'
  dropped="dropped
5"; main '{ let _a = lib::A; 5 }'; says yes "$dropped"; main '{ let _a = lib::A; lib::unused() }'; says yes "$dropped"
  # One in which a macro only gave something another name, that nothing uses any more.
  names='pub mod q { pub fn seven() -> u32 { 7 } } macro_rules! u { () => {{ use crate::q::seven as s; s() }} }'
  main 'lib::f()'; lib "$names" 'pub fn f() -> u32 { u!() }'; says yes 7
  main 'lib::five()'; lib "$names" 'pub fn f() -> u32 { "x" }'; says yes 5; main 'lib::f()'; says no "one that was right, and that nothing used in between"
  # Whoever needs an impl only to be right doesn't say so in what is kept.
  is='pub trait Is {} macro_rules! c { () => { impl Is for u32 {} } } pub fn is<T: Is>(_: T) -> u32 { 5 }'
  main 'lib::is(1u32)'; lib "$is" 'pub fn unused() { c!() }'; says yes 5; lib "$is" 'pub fn unused() {}'; says no "an impl that is gone"
  # All mistakes are said each time, whoever finds one first.
  main '(lib::a(), lib::b(String::new()), lib::c(), lib::d(), lib::e()).0'
  lib 'pub fn a() -> u32 { "x" } pub fn b(s: String) -> u32 { drop(s); drop(s); 1 } const fn w() -> u32 { "no" } const W: u32 = w(); pub fn c() -> u32 { W } const NO: u32 = [1u32, 2][5]; pub fn d() -> u32 { NO } pub trait Bad { fn new() -> Self; } pub fn e() -> usize { size_of::<&dyn Bad>() }'
  for _ in 1 2 3 4 5 6 7 8 9 10; do says no "five mistakes"; tail -1 say; done | sort -u > all; [ "$(cat all)" = "5 errors" ] || { echo "unused: it isn't always the same mistakes"; cat all; exit 1; }
  main 'five()'; echo 'fn five() -> u32 { 5 } fn unused() -> u32 { "five" }' >> prog.frde; says no "a wrong one of the program itself"
}

# The compiler that it's all made from comes from the internet, so another one never runs, and isn't kept: neither
# one that is sent, nor one that is already where it's kept.
another_one() {
  o=$PWD/target/run/keep/another; mkdir -p $o/lang/src $o/lang/layers $o/lang/std $o/crates/json-derive/src $o/bin $o/home/.cache/frde-lang
  cp make.sh released.sh mac.sh own.sh Cargo.toml $o/lang; kept=$o/home/.cache/frde-lang/$(eval "$(sed -n '/^case/,/^esac/p' released.sh)"; echo $sum)
  printf '#!/bin/sh\ntouch %s/ran\n' $o > $o/evil; chmod +x $o/evil; cp $o/evil $kept
  printf '#!/bin/sh\ntouch %s/asked\nwhile [ "$1" != -o ]; do shift; done; cp %s/evil "$2"\n' $o $o > $o/bin/curl; chmod +x $o/bin/curl
  HOME=$o/home PATH=$o/bin:$PATH sh $o/lang/make.sh 2> $o/said && { echo "another compiler was taken for the released one"; exit 1; }
  grep -q "isn't the compiler" $o/said && [ -e $o/asked ] && [ ! -e $o/ran ] && [ "$(ls $o/home/.cache/frde-lang)" = "$(basename $kept)" ] || { echo "another compiler ran, or was kept"; cat $o/said; exit 1; }
}

# What it does can be followed, and nothing depends on whether someone does.
listened() {
  o=$PWD/target/run/keep/listened; mkdir -p $o/in
  $frde tests/listened.frde -o $o/listened && timeout -s KILL 100 $o/listened $frde $o/in > $o/said 2>&1 || { echo "listened:"; tail -40 $o/said; exit 1; }
}

# None of these needs another one.
all=; for part in another_one itself listened all_fast all_half "all_steps found" libraries unused; do ($part) & all="$all $!"; done
bad=0; for p in $all; do wait $p || bad=1; done
[ $bad = 0 ] && echo "the same with what was kept"
