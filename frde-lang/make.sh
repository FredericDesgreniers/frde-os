#!/bin/sh
# Makes the compiler, target/frde, if it's older than its source. The released one that is named here makes a new one,
# and that makes itself. So the source can only use what that release understands: see "A new release" in REFERENCE.md.
release=compiler-2 sum=b4a46664dd141c9c16a4c615c68a9de45cf869d41cc6ffa496fa9588da79ac46
cd "$(dirname "$0")"; mkdir -p target; export CARGO_MANIFEST_DIR=$PWD FRDE_STD=$PWD/std/lib.frde FRDE_KEEP=
exec 9> target/making; flock 9
# It knows where its std is, so one in another folder is another one.
of="$PWD $(find src layers own.sh make.sh std ../crates/json-derive/src -type f | LC_ALL=C sort | xargs sha256sum Cargo.toml | sha256sum)"
[ -x target/frde ] && [ -f target/frde.used ] && [ "$(cat target/frde.of 2> /dev/null)" = "$of" ] && exit
released=$HOME/.cache/frde-lang/$sum
is_it() { echo "$sum  $1" | sha256sum --check --status > /dev/null 2>&1; }
is_it "$released" || {
  new=$released.$$; mkdir -p "${released%/*}"
  curl -fsSL --retry 3 -o "$new" "https://github.com/FredericDesgreniers/frde-os/releases/download/$release/frde-x86_64-linux" || { rm -f "$new"; echo "frde-lang: can't download the compiler $release" >&2; exit 1; }
  is_it "$new" || { rm -f "$new"; echo "frde-lang: what was downloaded isn't the compiler $release" >&2; exit 1; }
  chmod +x "$new" && mv "$new" "$released" || exit 1
}
once() { from=$1; to=$2; shift 2; rm -f "$to"; timeout -s KILL 300 "$from" $(./own.sh) -o "$to" "$@"; }
once "$released" target/frde.first || { echo "frde-lang: $release can't make the compiler" >&2; exit 1; }
once target/frde.first target/frde.new --all --used target/frde.new.used || exit 1
rm -f target/frde.of; mv target/frde.new.used target/frde.used && mv target/frde.new target/frde && echo "$of" > target/frde.of
