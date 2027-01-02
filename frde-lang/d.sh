#!/bin/sh
# Runs each program and compares what it says with the .out next to it. Each can read its own source. The programs are those given, or all, and then also what `install.sh` installs, with the examples.
cd "$(dirname "$0")"; . ./mac.sh; mkdir -p target/run
one() {
  f=$1; n=$(basename ${f%.*}); o=target/run/$n
  rm -f $o.f
  timeout -s KILL 300 ${FRDE:-./target/frde} a=$f:told -o $o.f > $o.err 2>&1 || { echo "$n: doesn't compile"; head -${N:-12} $o.err; return 1; }
  # It can be made here for a computer that isn't this one. What it says there, only that one can tell.
  timeout -s KILL 300 ${FRDE:-./target/frde} --mac a=$f:told -o $o.mac > $o.err 2>&1 || { echo "$n: doesn't compile for a Mac"; head -${N:-12} $o.err; return 1; }
  rm -f $o.mac; timeout -s KILL 300 $o.f < $f > $o.frde 2>$o.frdeerr; echo "exit $?" >> $o.frde
  cmp -s ${f%.*}.out $o.frde || { echo "$n: differs"; diff ${f%.*}.out $o.frde | head -${N:-12}; head -3 $o.frdeerr; return 1; }
}
if [ "$ONE" ]; then one "$1"; exit; fi
only=$1; [ -n "$1" ] || set -- tests/run/*.frde tests/run/*.rs
good=$(printf '%s\n' "$@" | ONE=1 xargs -P 6 -I{} sh -c 'sh ./d.sh {} 1>&2 && echo right' | grep -c right); bad=$(($# - good))
# What is installed has to work with its own `std`, and the examples with it.
installed() {
  to=$PWD/target/run/installed; rm -rf "$to"; ./install.sh "$to" > /dev/null || return
  (
    unset FRDE_STD FRDE_KEEP; frde=$to/bin/frde
    is() { [ "$2" = "$3" ] || { echo "$1: '$2' instead of '$3'"; exit 1; }; }
    is version "$($frde --version)" "frde $(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)"
    $frde --help | grep -q '^Usage:' || { echo "help: isn't there"; exit 1; }
    is hello "$($frde run examples/hello.frde you)" "Hello, you!"
    is search "$($frde run examples/search.frde)" "5 is at 2"
    $frde test examples/search.frde > "$to/said" || { cat "$to/said"; exit 1; }
    echo "one two, Two" > "$to/text"; is words "$($frde run examples/words.frde "$to/text" | tr -s ' \n' ' ')" " 2 two 1 one "
    $frde build --web examples/web/circle.frde -o "$to/circle.wasm" || exit 1
    is circle "$(node -e 'WebAssembly.instantiate(require("fs").readFileSync(process.argv[1])).then(({ instance: { exports: e } }) => console.log(e.pixel(0, 0, 0), e.pixel(1, 1, 0)))' "$to/circle.wasm")" "255 0"
    # And not with the `std` that is here.
    mv "$to/lib/frde/std" "$to/lib/frde/gone"; ! $frde check examples/hello.frde > /dev/null 2>&1 || { echo "it doesn't use its own std"; exit 1; }
  )
}
[ -n "$only" ] || if installed; then good=$((good+1)); else echo "what is installed: isn't right"; bad=$((bad+1)); fi
echo "$good right, $bad wrong"; [ $bad = 0 ]
