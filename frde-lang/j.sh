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
# A page made of tags, in Chrome.
page() {
  n=$(basename $1 .frde); o=target/js/$n; rm -f $o.js $o.html
  ${FRDE:-./target/frde} build --all --js $1 -o $o.js && node tests/web/page.mjs $o.html tests/web/$n.mjs || { echo "$n: isn't right"; exit 1; }
}
# The same, begun on a server.
served() {
  n=$(basename $1 .frde); o=target/js/served; rm -f $o/$n.js $o/$n.server.js
  ${FRDE:-./target/frde} build --all --server $1 -o $o/$n.js && node tests/web/page.mjs $o/$n.server.js tests/web/$n.mjs 2> $o/$n.err || { echo "$n from a server: isn't right"; head -${N:-9} $o/$n.err; exit 1; }
}
# What must not compile.
wrong() {
  what=$(cat $1.name)
  ${FRDE:-./target/frde} build --js $1.frde -o $1.js 2>&1 | grep -qF "${what#*: }" || { echo "$what: isn't said"; exit 1; }
}
# A library is only looked at where a program uses it, so what goes between a server and a browser is looked at there.
library() {
  o=target/js/library-$1; cat > $o.frde <<END
use library::*;
#[server] async fn f(p: $1) -> Result<u32, String> { Ok(1) }
fn main() { web::start(|| <b>"a"</b>); let _ = f; }
END
  ${FRDE:-./target/frde} library=tests/web/library.frde page=$o.frde --server -o $o.js > $o.err 2>&1; is=$?
  case $1 in Fine) [ $is = 0 ];; *) grep -q 'Inner` is not `Crosses`' $o.err;; esac || { echo "a library with $1:"; head -${N:-6} $o.err; exit 1; }
}
# What pages run on, against working everything out from scratch.
live() { node tests/web/live.mjs 3000 $1 > target/js/live.said || { head -20 target/js/live.said; exit 1; }; }
names() { node tests/web/names.mjs; }
case $1 in one|page|served|wrong|library|live|names) "$1" $2; exit;; esac
[ -n "$1" ] || set -- $(grep -L 'fs::\|process::\|thread::\(spawn\|scope\)\|net::\|x86_switch' tests/run/*.rs | grep -v "/\(over\|moved\)\.rs")
mkdir -p target/js/served; rm -f target/js/wrong-*
awk 'sub(/^\/\/# /, "") { n++; o = "target/js/wrong-" n; print > (o ".name"); print "use web::*;" > (o ".frde"); next } n { print > (o ".frde") }' tests/web/wrong.frde
all() {
  # WHY: this one takes most of a minute, so it has to begin first.
  echo "$@" | tr ' ' '\n' | grep /decimal.rs | sed 's/^/one /'
  echo live ${SEED:-1}; echo names -
  for f in tests/web/tags.frde tests/web/waits.frde tests/web/frail.frde tests/web/served.frde examples/web/crate.frde; do echo served $f; done
  for f in examples/web/card.frde tests/web/tags.frde tests/web/waits.frde tests/web/frail.frde; do echo page $f; done
  echo "$@" | tr ' ' '\n' | grep -v /decimal.rs | sed 's/^/one /'
  for t in Fine Even Deep; do echo library $t; done
  ls target/js/wrong-*.name | sed 's/\.name$//; s/^/wrong /'
}
all "$@" > target/js/all
bad=$(xargs -L 1 -P 6 sh -c './j.sh $0 $1 1>&2 || echo bad' < target/js/all | grep -c bad)
good=$(($(wc -l < target/js/all) - bad))
node tests/web/hosts.mjs target/js/served/served.server.js 2> target/js/served/hosts.err && good=$((good+1)) || { echo "serve.mjs lets someone in"; bad=$((bad+1)); }
echo "$good right, $bad wrong"; [ $bad = 0 ]
