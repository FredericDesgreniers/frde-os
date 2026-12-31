#!/bin/sh
# All tests of the database, or those of one file: tests.sh [layer/tests/file.frde [names]].
cd "$(dirname "$0")"; mkdir -p target
one() {
  f=$1; shift; o=target/$(echo "${f%.frde}" | tr / _).t
  TEST=1 ./d.sh "$f" -o "$o" && timeout 900 "$o" "$@"
}
[ -n "$1" ] && { one "$@"; exit; }
all=$(ls */tests/*.frde)
for f in $all; do (one "$f" > "target/$(echo "${f%.frde}" | tr / _).log" 2>&1; echo $? > "target/$(echo "${f%.frde}" | tr / _).ok") & done; wait
for f in $all; do n=target/$(echo "${f%.frde}" | tr / _); echo "== $f"; grep "^test result\|panicked\|FAILED\|^error" -A3 "$n.log"; [ "$(cat "$n.ok")" = 0 ] || bad=1; done
exit ${bad:-0}
