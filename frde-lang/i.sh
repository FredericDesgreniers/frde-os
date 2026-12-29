#!/bin/sh
# The compiler that made itself has to make the same one again, to the last byte. Then it may make the ones after it
# from now on. `./os check` only asks this of one that all the other tests are fine with.
cd "$(dirname "$0")"; mkdir -p target/run ~/.cache/frde-lang; export CARGO_MANIFEST_DIR=$PWD FRDE_STD=$PWD/std/lib.frde
rm -f target/run/by-itself
${FRDE:-./target/frde} frde=src/main.rs -o target/run/by-itself && cmp target/run/by-itself target/frde || exit 1
cp target/run/by-itself ~/.cache/frde-lang/frde.$$ && mv ~/.cache/frde-lang/frde.$$ ~/.cache/frde-lang/frde
