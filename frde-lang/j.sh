#!/bin/sh
# Like d.sh, but as JavaScript in Node. Leaves out what needs files, other programs or threads, and also `over`, which looks at the
# bytes of what isn't a number, and `moved`, which calls itself deeper than JavaScript lets it.
cd "$(dirname "$0")"; mkdir -p target/js
one() {
  n=$(basename $1 .rs); o=target/js/$n; rm -f $o.mjs $o.js
  timeout -s KILL 60 ${FRDE:-./target/frde} a=$1:told --js -o $o.js > $o.err 2>&1 || { echo "$n: doesn't compile"; head -${N:-6} $o.err; exit 1; }
  mv $o.js $o.mjs
  timeout -s KILL 200 node $o.mjs < $1 > $o.said 2> $o.nodeerr; echo "exit $?" >> $o.said
  cmp -s ${1%.rs}.out $o.said || { echo "$n: differs"; diff ${1%.rs}.out $o.said | head -${N:-6}; head -${N:-6} $o.nodeerr | cut -c1-200; exit 1; }
}
[ "$1" = --one ] && { one $2; exit; }
[ -n "$1" ] || set -- $(grep -L 'fs::\|process::\|thread::\(spawn\|scope\)\|net::\|x86_switch' tests/run/*.rs | grep -v "/\(over\|moved\)\.rs")
# WHY: this one takes most of a minute, so it has to begin first.
[ $# -gt 1 ] && set -- tests/run/decimal.rs $(echo "$@" | tr ' ' '\n' | grep -v /decimal.rs)
bad=$(echo "$@" | xargs -n 1 -P 6 sh -c './j.sh --one $0 1>&2 || echo bad' | grep -c bad)
good=$(($# - bad))
# And what pages run on, against working everything out from scratch.
node tests/web/live.mjs 3000 ${SEED:-1} > target/js/live.said || { head -20 target/js/live.said; bad=$((bad+1)); }
node tests/web/names.mjs || bad=$((bad+1))
# And pages made of tags, in Chrome.
page() {
  n=$(basename $1 .frde); o=target/js/$n; rm -f $o.js $o.html
  ${FRDE:-./target/frde} build --js $1 -o $o.js && node tests/web/page.mjs $o.html tests/web/$n.mjs || { echo "$n: isn't right"; return 1; }
}
for f in examples/web/card.frde tests/web/tags.frde tests/web/waits.frde; do page $f && good=$((good+1)) || bad=$((bad+1)); done
# And the same ones, begun on a server.
served() {
  n=$(basename $1 .frde); o=target/js/served; mkdir -p $o; rm -f $o/$n.js $o/$n.server.js
  ${FRDE:-./target/frde} build --server $1 -o $o/$n.js && node tests/web/page.mjs $o/$n.server.js tests/web/$n.mjs 2> $o/$n.err || { echo "$n from a server: isn't right"; head -${N:-9} $o/$n.err; return 1; }
}
for f in tests/web/tags.frde tests/web/waits.frde tests/web/served.frde examples/web/crate.frde; do served $f && good=$((good+1)) || bad=$((bad+1)); done
node tests/web/hosts.mjs target/js/served/served.server.js 2> target/js/served/hosts.err || { echo "serve.mjs lets someone in"; bad=$((bad+1)); }
# And what must not compile.
rm -f target/js/wrong-*
awk 'sub(/^\/\/# /, "") { n++; o = "target/js/wrong-" n; print > (o ".name"); print "use web::*;" > (o ".frde"); next } n { print > (o ".frde") }' tests/web/wrong.frde
for i in target/js/wrong-*.name; do
  o=${i%.name}; what=$(cat $i)
  if ${FRDE:-./target/frde} build --js $o.frde -o $o.js 2>&1 | grep -qF "${what#*: }"; then good=$((good+1)); else echo "$what: isn't said"; bad=$((bad+1)); fi
done
echo "$good right, $bad wrong"; [ $bad = 0 ]
