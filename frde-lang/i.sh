#!/bin/sh
# The compiler that made itself has to make the same one again, to the last byte.
cd "$(dirname "$0")"; mkdir -p target/run; export CARGO_MANIFEST_DIR=$PWD FRDE_STD=$PWD/std/lib.frde
rm -f target/run/by-itself
${FRDE:-./target/frde} frde=src/main.rs -o target/run/by-itself && cmp target/run/by-itself target/frde
