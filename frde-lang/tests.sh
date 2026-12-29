#!/bin/sh
# The layers' own tests, compiled by frde-lang.
cd "$(dirname "$0")"
./d.sh || exit 1
one() { echo "== $1 $2"; CARGO_MANIFEST_DIR=$PWD/../crates/$1 TEST=$2 ./l.sh $1 2>&1 | tail -${N:-8}; }
if [ -n "$1" ]; then one $1 $2; exit; fi
for t in hostile form types; do one json $t; done
one log 1; one map 1; one map tiles; one picture 1; one picture files; one ui 1; one app language; one harness 1; one t3 1; one shell 1
