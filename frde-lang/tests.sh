#!/bin/sh
# The layers' own tests, as `./os check` runs them: tests.sh [layer [file, or 1 for those inside it [names]]].
cd "$(dirname "$0")"; mkdir -p target/run
# Encryption and other people's internet stay Rust and C, in pieces of their own.
./vault.sh --if-older || exit 1
(cd .. && ~/.cargo/bin/cargo build -q --release -p fos-far) || exit 1
export FAR=$PWD/../target/release/fos-far
one() {
  l=$1; t=$2; shift 2; echo "== $l $t"; o=$PWD/target/run/$l-$t.t; rm -f "$o"
  T=60 TEST=$t ./l.sh $l -o $o --with target/vault.elf && (cd ../crates/$l; CARGO_MANIFEST_DIR=$PWD timeout 900 $o "$@" 2>&1 | tail -${N:-8})
}
[ -n "$2" ] && { one "$@"; exit; }
for l in ${1:-json log map picture ui app harness effects link t3 shell sim web}; do
  grep -rq '#\[test\]' ../crates/$l/src && one $l 1
  for f in ../crates/$l/tests/*.frde; do [ -f $f ] && one $l $(basename $f .frde); done
done
