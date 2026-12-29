#!/bin/sh
# The layers' own tests, compiled by Fir. Those of `picture` that list a folder aren't here: there is no `std::path` yet.
cd "$(dirname "$0")"
./d.sh || exit 1
one() { echo "== $1 $2"; TEST=$2 ./l.sh $1 2>&1 | tail -${N:-8}; }
if [ -n "$1" ]; then one $1 $2; exit; fi
for t in hostile form types; do one json $t; done
one layout language; one log 1; one map 1; one map tiles; one picture 1; one ui 1; one app language; one harness 1; one t3 1; one shell 1
