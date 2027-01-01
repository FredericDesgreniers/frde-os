#!/bin/sh
# Makes the compiler that others start from, target/frde-x86_64-linux, and prints its sum. It's the same to the last
# byte wherever it's made, because it's told of one folder for its std, and not of the one that it's made in.
cd "$(dirname "$0")"; ./make.sh || exit 1
export CARGO_MANIFEST_DIR=/usr/local/lib/frde FRDE_STD=$PWD/std/lib.frde FRDE_KEEP=
./target/frde $(./own.sh) -o target/frde-x86_64-linux && target/frde-x86_64-linux $(./own.sh) -o target/frde.again || exit 1
cmp target/frde-x86_64-linux target/frde.again && cd target && sha256sum frde-x86_64-linux
