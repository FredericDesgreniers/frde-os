#!/bin/sh
# The layers' own tests, as `./os check` runs them: tests.sh [layer [file, or 1 for those inside it [names]]].
# With the whole path of another file, its tests, as if they were some of that layer: an edition of your own has them.
cd "$(dirname "$0")"; . ./turn.sh; mkdir -p target/run
# Encryption and other people's internet stay Rust and C, in pieces of their own.
./vault.sh --if-older || exit 1
sh ../xtask/copy.sh
./make.sh && (cd .. && ~/.cargo/bin/cargo build -q --release -p fos-far) || exit 1
export FAR=$PWD/../target/release/fos-far
one() {
  l=$1; t=$2; shift 2
  # A few tests by name are quick, unless they are to run many times. For each file by itself, so that others can go in between.
  [ -n "$1" ] && [ -z "$CHAOS_RUNS" ] || turn tests
  echo "== $l $t"; o=$PWD/target/run/$l-$(basename $t).t; rm -f "$o"
  TEST=$t ./l.sh $l -o $o --with target/vault.elf && (cd ../crates/$l; CARGO_MANIFEST_DIR=$PWD timeout 900 $o "$@")
  ok=$?; turn_over; return $ok
}
[ -n "$2" ] && { one "$@"; exit; }
for l in ${1:-json log map picture ui app layout harness effects link t3 shell run sim web vault}; do
  grep -rq '#\[test\]' ../crates/$l/src && { one $l 1 || bad=1; }
  for f in ../crates/$l/tests/*.frde; do [ -f $f ] && { one $l $(basename $f .frde) || bad=1; }; done
done
exit ${bad:-0}
