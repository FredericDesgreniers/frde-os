#!/bin/sh
# Makes the compilers that others start from, one file in target for each system, and one with the std of the last commit, and prints their sums. They are the same to the
# last byte wherever they are made, because they are told of one folder for their std, and not of the one that they are made in.
cd "$(dirname "$0")"; git diff --quiet HEAD -- . ../crates || { echo "not everything here is committed"; exit 1; }
./make.sh || exit 1
export CARGO_MANIFEST_DIR=/usr/local/lib/frde FRDE_STD=$PWD/std/lib.frde FRDE_KEEP=
all() { "$1" $(./own.sh) --linux -o "$2frde-x86_64-linux" && "$1" $(./own.sh) --mac -o "$2frde-arm64-mac"; }
case "$(uname)" in Darwin) here=frde-arm64-mac;; *) here=frde-x86_64-linux;; esac
mkdir -p target/again; all target/frde target/ && all target/$here target/again/ || exit 1
git -c tar.umask=0022 -C .. archive --format=tar --mtime='2000-01-01 00:00:00 +0000' HEAD:frde-lang/std > target/frde-std.tar && sha256sum target/frde-std.tar || exit 1
cd target; for f in frde-x86_64-linux frde-arm64-mac; do cmp $f again/$f && sha256sum $f || exit 1; done
