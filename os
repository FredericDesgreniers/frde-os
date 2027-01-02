#!/bin/sh
# Everything that one does with this repo. Here is only what has to come before our own language: a released compiler, downloaded once and
# refused if it isn't the one that is named here. It makes `frde-lang/tools`, and that makes and does all the rest.
cd -P "$(dirname "$0")" || exit
release=compiler-4 std_sum=cd199865098b6cae2b7da4ac30a8068fb969c2e6d6fea555f54adf0a0e7b6f6f
case "$(uname -sm)" in
  "Darwin arm64") file=frde-arm64-mac sum=5a5142e09c1c64690cb1cfe401922e17991bc62f602574df4bcab2c2bc9f70ff;;
  *) file=frde-x86_64-linux sum=0071a8d1fa82c504e1b451ca5716ffee1576f208dad73c1efa1276ab62513ffb;;
esac
kept=$HOME/.cache/frde-lang tools=target/frde-tools
is_it() { [ -f "$1" ] && [ "$(sha256sum < "$1")" = "$2  -" ]; }
get() {
  is_it "$kept/$2" $2 && return
  new=$kept/$2.$$; mkdir -p "$kept"
  curl -fsSL --retry 3 -o "$new" "https://github.com/FredericDesgreniers/frde-os/releases/download/$release/$1" || { rm -f "$new"; echo "can't download $1 of $release" >&2; exit 1; }
  is_it "$new" $2 || { rm -f "$new"; echo "what was downloaded isn't $1 of $release" >&2; exit 1; }
  chmod +x "$new" && mv "$new" "$kept/$2" || exit 1
}
get $file $sum
export FRDE_RELEASED=$kept/$sum FRDE_RELEASED_STD=$PWD/target/std-$release
of="$(cat os frde-lang/tools/src/*.frde frde-lang/tools/src/*/*.frde | sha256sum)"
if ! [ -x $tools ] || ! [ -d "$FRDE_RELEASED_STD" ] || [ "$(cat $tools.of 2> /dev/null)" != "$of" ]; then
  get frde-std.tar $std_sum
  rm -rf "$FRDE_RELEASED_STD.$$"; mkdir -p "$FRDE_RELEASED_STD.$$" && tar -xf "$kept/$std_sum" -C "$FRDE_RELEASED_STD.$$" || exit 1
  [ -d "$FRDE_RELEASED_STD" ] || mv "$FRDE_RELEASED_STD.$$" "$FRDE_RELEASED_STD"; rm -rf "$FRDE_RELEASED_STD.$$"
  FRDE_KEEP= FRDE_STD=$FRDE_RELEASED_STD/lib.frde CARGO_MANIFEST_DIR=$PWD/frde-lang/tools "$FRDE_RELEASED" \
    "frde_tools=$PWD/frde-lang/tools/src/lib.frde::" "main=$PWD/frde-lang/tools/src/main.frde::frde_tools" --used $tools.$$.used -o $tools.$$ >&2 || { rm -f $tools.$$*; exit 1; }
  rm -f $tools.of; mv $tools.$$.used $tools.used && mv $tools.$$ $tools && echo "$of" > $tools.of
fi
# What runs for real is made by tools that no other checkout made. Only the database then takes what a landing made of the same files.
case $1 in build|site|publish|database) export FRDE_MAKES_ITS_OWN=yes;; esac
PATH="$HOME/.cargo/bin:$PATH" exec $tools "$@"
