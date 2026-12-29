#!/bin/sh
# Checks the layers up to the one that is named.
cd "$(dirname "$0")"; C=../crates
# The versions that `Cargo.lock` names, which `./os check` looks over for known holes.
lib() {
  v=$(grep -A1 "^name = \"$1\"$" ../Cargo.lock | sed -n 's/^version = "\(.*\)"$/\1/p')
  look() { ls -d ~/.cargo/registry/src/*/$1-$v/src/lib.rs 2> /dev/null; }
  d=$(look $1); [ -n "$d" ] || { (cd .. && ~/.cargo/bin/cargo fetch --quiet --locked >&2); d=$(look $1); }
  [ "$(echo "$v" | wc -w)" = 1 ] && [ -f "$d" ] || { echo "Cargo.lock doesn't name one $1 that is here (${v:-none}). Try cargo fetch" >&2; kill $$; }
  echo $d
}
a="fos_json_derive=std/json_derive.frde"
want=$1; shift
for l in json log:adler2,miniz_oxide map:libm picture:zune_core,zune_jpeg ui:core_maths,ttf_parser,hashbrown,fontdue app harness net:rustls,getrandom effects link t3 shell kernel; do
  d=${l#*:}; n=${l%%:*}
  [ "$d" != "$l" ] && for x in $(echo $d | tr , ' '); do
    case $x in
      hashbrown) a="$a hashbrown=std/hashbrown.frde";;
      adler2) a="$a adler2=$(lib adler2)";;
      miniz_oxide) a="$a miniz_oxide=$(lib miniz_oxide):with-alloc";;
      rustls|getrandom) a="$a $x=shims/$x.frde";;
      zune_core) a="$a zune_core=$(lib zune-core)";;
      zune_jpeg) a="$a zune_jpeg=$(lib zune-jpeg):scaled";;
      core_maths) a="$a core_maths=$(lib core_maths)";;
      libm) a="$a libm=$(lib libm)";;
      ttf_parser) a="$a ttf_parser=$(lib ttf-parser):no-std-float,opentype-layout,apple-layout,variable-fonts,glyph-names";;
      fontdue) a="$a fontdue=$(lib fontdue):hashbrown";;
    esac; done
  f=lib; [ $n = kernel ] && f=main
  a="$a fos_$n=$C/$n/src/$f.rs"
  [ $n = $want ] && a="$a${FEATURES:+:$FEATURES}" && break
done
[ -n "$V" ] && echo $a
[ $want = kernel ] && export FRDE_OS_EDITION=${FRDE_OS_EDITION:-$PWD/../extensions/computer.rs} CARGO_PKG_VERSION=0.1.0
# With TEST=name, the tests of this file of the layer. With TEST=1, those inside it.
if [ "$TEST" = 1 ]; then a="$a:test"; o=target/run/$want.t
elif [ -n "$TEST" ]; then a="$a $TEST=$C/$want/tests/$TEST.rs:test"; o=target/run/$TEST.t; fi
if [ -n "$TEST" ]; then mkdir -p target/run; rm -f $o; ./t.sh $a -o $o || exit; timeout 600 $o "$@"; exit; fi
./t.sh $a "$@"
