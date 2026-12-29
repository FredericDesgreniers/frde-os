#!/bin/sh
# Checks the layers up to the one that is named.
cd "$(dirname "$0")"; C=../crates; R=$(ls -d ~/.cargo/registry/src/*/)
a="fos_json_derive=std/json_derive.fir"
want=$1; shift
for l in json log:adler2,miniz_oxide map:libm picture:zune_core,zune_jpeg ui:core_maths,ttf_parser,hashbrown,fontdue app harness net:rustls,getrandom effects link t3 shell kernel; do
  d=${l#*:}; n=${l%%:*}
  [ "$d" != "$l" ] && for x in $(echo $d | tr , ' '); do
    case $x in
      hashbrown) a="$a hashbrown=std/hashbrown.fir";;
      adler2) a="$a adler2=$R/adler2-2.0.1/src/lib.rs";;
      miniz_oxide) a="$a miniz_oxide=$R/miniz_oxide-0.9.1/src/lib.rs:with-alloc";;
      rustls|getrandom) a="$a $x=shims/$x.fir";;
      zune_core) a="$a zune_core=$R/zune-core-0.5.6/src/lib.rs";;
      zune_jpeg) a="$a zune_jpeg=$R/zune-jpeg-0.5.19/src/lib.rs:scaled";;
      core_maths) a="$a core_maths=$R/core_maths-0.1.1/src/lib.rs";;
      libm) a="$a libm=$R/libm-0.2.16/src/lib.rs";;
      ttf_parser) a="$a ttf_parser=$(ls -d $R/ttf-parser-*/ | tail -1)src/lib.rs:no-std-float,opentype-layout,apple-layout,variable-fonts,glyph-names";;
      fontdue) a="$a fontdue=$R/fontdue-0.9.5/src/lib.rs:hashbrown";;
    esac; done
  f=lib; [ $n = kernel ] && f=main
  a="$a fos_$n=$C/$n/src/$f.rs"
  [ $n = $want ] && break
done
[ -n "$V" ] && echo $a
[ $want = kernel ] && export FRDE_OS_EDITION=${FRDE_OS_EDITION:-$PWD/../extensions/computer.rs} CARGO_PKG_VERSION=0.1.0
# With TEST=name, the tests of this file of the layer. With TEST=1, those inside it.
if [ "$TEST" = 1 ]; then a="$a:test"; o=/tmp/fir-run/$want.t
elif [ -n "$TEST" ]; then a="$a $TEST=$C/$want/tests/$TEST.rs:test"; o=/tmp/fir-run/$TEST.t; fi
if [ -n "$TEST" ]; then mkdir -p /tmp/fir-run; rm -f $o; ./t.sh $a -o $o || exit; timeout 600 $o "$@"; exit; fi
./t.sh $a "$@"
