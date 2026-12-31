#!/bin/sh
# Makes the compiler, target/frde, if it's older than its source. The last one that `./os check` approved makes a new
# one, and that makes itself. Without one, or if it doesn't understand the new source, rustc makes the first.
cd "$(dirname "$0")"; mkdir -p target; export CARGO_MANIFEST_DIR=$PWD FRDE_STD=$PWD/std/lib.frde FRDE_KEEP=
exec 9> target/making; flock 9
# It knows where its std is, so one in another folder is another one.
of="$PWD $(find src layers own.sh std ../crates/json-derive/src -type f | LC_ALL=C sort | xargs sha256sum Cargo.toml | sha256sum)"
[ -x target/frde ] && [ -f target/frde.used ] && [ "$(cat target/frde.of 2> /dev/null)" = "$of" ] && exit
once() { from=$1; to=$2; shift 2; rm -f "$to"; timeout -s KILL 300 "$from" $(./own.sh) -o "$to" "$@"; }
both() { once "$1" target/frde.first && once target/frde.first target/frde.new --all --used target/frde.new.used; }
both ~/.cache/frde-lang/frde 2> /dev/null > /dev/null || { echo "frde-lang: rustc makes the compiler, because the last approved one is missing or can't" >&2; ~/.cargo/bin/cargo build --quiet --release && both target/release/frde; } || exit 1
rm -f target/frde.of; mv target/frde.new.used target/frde.used && mv target/frde.new target/frde && echo "$of" > target/frde.of
