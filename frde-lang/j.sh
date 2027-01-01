#!/bin/sh
# Like d.sh, but as JavaScript in Node. Leaves out what needs files, other programs or threads, and also `over`, which looks at the
# bytes of what isn't a number, and `moved`, which calls itself deeper than JavaScript lets it.
cd "$(dirname "$0")"; . ./mac.sh; mkdir -p target/js
one() {
  n=$(basename ${1%.*}); o=target/js/$n; rm -f $o.mjs $o.js
  timeout -s KILL 60 ${FRDE:-./target/frde} a=$1:told --js -o $o.js > $o.err 2>&1 || { echo "$n: doesn't compile"; head -${N:-6} $o.err; exit 1; }
  mv $o.js $o.mjs
  timeout -s KILL 200 node $o.mjs < $1 > $o.said 2> $o.nodeerr; echo "exit $?" >> $o.said
  cmp -s ${1%.*}.out $o.said || { echo "$n: differs"; diff ${1%.*}.out $o.said | head -${N:-6}; head -${N:-6} $o.nodeerr | cut -c1-200; exit 1; }
}
# The components of the system, where a page is made of them.
made_of() { grep -q "^ *use fos_web_" $1 && echo fos_web_ui=../crates/web-ui/src/lib.frde; grep -q "^ *use fos_web_d" $1 && echo fos_web_data=../crates/web-data/src/lib.frde; grep -q "^ *use fos_web_db" $1 && echo fos_web_db=../crates/web-db/src/lib.frde; }
in_chrome() { for size in $(case $2 in (data) echo 780,580 1400,900;; (*) echo 780,580;; esac); do node tests/web/page.mjs $1 tests/web/$2.mjs $size || return 1; done; }
# A page made of tags, in Chrome.
page() {
  n=$(basename $1 .frde); o=target/js/$n; rm -f $o.js $o.html
  ${FRDE:-./target/frde} build --all --js $(made_of $1) $1 -o $o.js && in_chrome $o.html $n || { echo "$n: isn't right"; exit 1; }
}
# The same, begun on a server.
served() {
  n=$(basename $1 .frde); o=target/js/served; rm -f $o/$n.js $o/$n.server.js
  ${FRDE:-./target/frde} build --all --server $(made_of $1) $1 -o $o/$n.js && in_chrome $o/$n.server.js $n 2> $o/$n.err || { echo "$n from a server: isn't right"; head -${N:-9} $o/$n.err; exit 1; }
}
# The same page as an app without a browser, next to it in Chrome.
app() {
  n=${1%_*}; o=target/js/app-$1; f=tests/web/$n.frde; rm -rf $o $o.app
  ${FRDE:-./target/frde} build --all --app $(made_of $f) $f -o $o && ${FRDE:-./target/frde} build --js $(made_of $f) $f -o $o.js || exit 1
  style=$o.css; [ -f $o ] || { style=$o.app/Contents/Resources/page.css; o=$o.app/Contents/MacOS/app-$1; }
  # These two bring no letters, and not every system has some.
  case $1 in signs|attacks) printf '\n@font-face { font-family: own; src: url("data:font/ttf;base64,%s"); }\nbody { font-family: own; }\n' "$(base64 < ../assets/fonts/mono.ttf | tr -d '\n')" >> $style;; esac
  [ $1 = signs ] && { node tests/web/signs_app.mjs $o; exit; }
  [ $1 = attacks ] && { node tests/web/attacks_app.mjs ${FRDE:-./target/frde} $o; exit; }
  node tests/web/app.mjs $o target/js/app-$1.html $1 || { echo "$1 as an app: isn't right"; exit 1; }
}
# What must not compile.
wrong() {
  what=$(cat $1.name)
  how=--js; grep -q '^#\[\(shared\|change\|effect\)' $1.frde && how=--serve
  ${FRDE:-./target/frde} build $how $1.frde -o $1.js 2>&1 | grep -qF "${what#*: }" || { echo "$what: isn't said"; exit 1; }
  # The same as an app, which a program without a browser is made of.
  says=${what#*: }; [ $how = --js ] || says="an app has no server"
  ${FRDE:-./target/frde} build --app $1.frde -o $1.app > $1.said 2>&1; is=$?
  case "$says" in "in JavaScript"*) [ $is = 0 ];; "this page has no server"*) grep -qF "this app has no server" $1.said;; *) [ $is = 1 ] && grep -qF "$says" $1.said;; esac || { echo "$what: isn't said of an app"; head -4 $1.said; exit 1; }
}
# A library, of which only what a program uses is looked at. But not what it says can go between a server and a browser.
library() {
  o=target/js/library-$(echo "$1" | tr '<>' '--'); why=$(sed -n "s|^//# $1: ||p" tests/web/library.frde)
  awk -v t="//# $1:" 'BEGIN { is = 1 } /^\/\/# / { is = index($0, t) == 1; next } is' tests/web/library.frde > $o.library.frde
  { echo 'use library::*;'; echo "#[server] async fn f(p: $1) -> Result<u32, String> { Ok(1) }"; echo 'fn main() { web::start(|| <b>"a"</b>); let _ = f; }'; } > $o.frde
  ${FRDE:-./target/frde} library=$o.library.frde page=$o.frde --server -o $o.js > $o.err 2>&1; is=$?
  if [ -z "$why" ]; then [ $is = 0 ]; else grep -qF "$why" $o.err; fi || { echo "a library with $1:"; head -${N:-6} $o.err; exit 1; }
}
# What pages run on, against working everything out from scratch.
programs() { mkdir -p target/js/programs; node tests/web/programs.mjs ${FRDE:-./target/frde} target/js/programs 3 $1; }
live() { node tests/web/live.mjs 3000 $1 > target/js/live.said || { head -20 target/js/live.said; exit 1; }; }
pages() { mkdir -p target/js/pages; node tests/web/pages.mjs ${FRDE:-./target/frde} target/js/pages/$1 8 $1; }
# A page in a program that serves it, and what goes between the two.
program() { mkdir -p target/js/program; o=target/js/program/$1; ${FRDE:-./target/frde} build --all --serve $(made_of tests/web/$1.frde) tests/web/$1.frde -o $o && node tests/web/$1.mjs $o; }
# A page looks as its libraries say first, and what they name comes along.
styled() {
  o=target/js/styled; mkdir -p $o/of/pictures; rm -f $o/page.*
  echo 'pub fn Of() -> web::Html { <b>"of"</b> }' > $o/of/lib.frde; echo 'b { background: url("./pictures/a.svg"); }' > $o/of/lib.css; printf '<svg>ab</svg>' > $o/of/pictures/a.svg
  echo 'fn main() { web::start(|| <of::Of />) }' > $o/page.frde; echo 'b { color: red; }' > $o/page.css; cp $o/page.css $o/own.css
  ${FRDE:-./target/frde} build --js of=$o/of/lib.frde $o/page.frde -o $o/made.js && [ "$(cat $o/made.css)" = "$(printf 'b { background: url("data:image/svg+xml;base64,PHN2Zz5hYjwvc3ZnPg=="); }\nb { color: red; }')" ] || { echo "a style of a library is lost"; exit 1; }
  rm $o/of/pictures/a.svg; ${FRDE:-./target/frde} build --js of=$o/of/lib.frde $o/page.frde -o $o/made.js 2>&1 | grep -q "can't be read" || { echo "a missing picture isn't said"; exit 1; }
}
crossing() { node tests/web/crossing.mjs ${FRDE:-./target/frde} target/js/crossing 4 $1; }
names() { node tests/web/names.mjs && node tests/web/sums.mjs && node tests/web/rows.mjs; }
small() { o=target/js/small; ${FRDE:-./target/frde} build tests/web/small.frde -o $o && node tests/web/small.mjs $o 1000 $1; }
case $1 in one|page|app|served|wrong|library|styled|programs|program|crossing|live|names|small|pages) "$1" $2; exit;; esac
[ -n "$1" ] || set -- $(grep -L 'fs::\|process::\|thread::\(spawn\|scope\)\|net::\|x86_switch' tests/run/*.frde tests/run/*.rs | grep -v "/\(over\|moved\)\.frde")
mkdir -p target/js/served; rm -rf target/js/wrong-*
awk 'sub(/^\/\/# /, "") { n++; o = "target/js/wrong-" n; print > (o ".name"); print "use web::*;" > (o ".frde"); next } n { print > (o ".frde") }' tests/web/wrong.frde
all() {
  # WHY: this one takes most of a minute, so it has to begin first.
  echo "$@" | tr ' ' '\n' | grep /decimal.frde | sed 's/^/one /'
  echo program a-program; echo program shared; echo live ${SEED:-1}; echo names -; echo small ${SEED:-1}; echo styled -
  for p in look look_dark data data_narrow signs attacks; do echo app $p; done
  for n in 0 1; do echo crossing $((${SEED:-1} + n * 1000)); done
  for n in 0 1 2 3; do echo programs $((${SEED:-1} + n * 1000)); done
  for n in 0 1; do echo pages $((${SEED:-1} + n * 1000)); done
  for f in tests/web/tags.frde tests/web/waits.frde tests/web/frail.frde tests/web/holds.frde tests/web/uses.frde tests/web/look.frde tests/web/data.frde tests/web/places.frde tests/web/window.frde tests/web/signs.frde tests/web/again.frde tests/web/served.frde examples/web/crate.frde; do echo served $f; done
  for f in examples/web/card.frde tests/web/tags.frde tests/web/waits.frde tests/web/frail.frde tests/web/holds.frde tests/web/uses.frde tests/web/look.frde tests/web/data.frde tests/web/stored.frde tests/web/places.frde tests/web/window.frde tests/web/signs.frde tests/web/again.frde; do echo page $f; done
  echo "$@" | tr ' ' '\n' | grep -v /decimal.frde | sed 's/^/one /'
  for t in Fine 'Any<Fine>' Even Deep Admin Who 'Any<Proof>'; do echo library $t; done
  ls target/js/wrong-*.name | sed 's/\.name$//; s/^/wrong /'
}
all "$@" > target/js/all
bad=$(xargs -L 1 -P 6 sh -c './j.sh $0 $1 1>&2 || echo bad' < target/js/all | grep -c bad)
good=$(($(wc -l < target/js/all) - bad))
node tests/web/hosts.mjs target/js/served/served.server.js 2> target/js/served/hosts.err && good=$((good+1)) || { echo "serve.mjs lets someone in"; bad=$((bad+1)); }
echo "$good right, $bad wrong"; [ $bad = 0 ]
