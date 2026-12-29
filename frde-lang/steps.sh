#!/bin/sh
# What a step of the app language takes in some of the tests of os.sh, against what it took by rustc: steps.sh [name,name]. After os.sh with BUILD=1.
# With LIVE=n, both take turns n times, as in cmp.sh.
cd "$(dirname "$0")"; o=$PWD/target/run; export ONLY="$1"
r() { ./alone.sh "$@" | grep '| ' | sed 's/| */|/'; }
least() { sort -t'|' -k1,1 -k2n | sort -t'|' -u -k1,1; }
base=$o/steps.base
if [ -n "$LIVE" ]; then
  base=$o/steps.live; rm -f $o/steps.1 $o/steps.2
  for i in $(seq $LIVE); do r $o/steps.r nothing_runs_away --nocapture --test-threads=1 >> $o/steps.1; r $o/steps.f --one nothing_runs_away >> $o/steps.2; done
  least < $o/steps.1 > $base; least < $o/steps.2 > $o/steps.now
else
[ -n "$ONLY" ] || [ -f $o/steps.base ] && [ -z "$BASE" ] || for i in 1 2 3; do r $o/steps.r nothing_runs_away --nocapture --test-threads=1; done | sort -t'|' -k1,1 -k2n | sort -t'|' -u -k1,1 > $o/steps.base
for i in 1 2; do r $o/steps.f --one nothing_runs_away; done | sort -t'|' -k1,1 -k2n | sort -t'|' -u -k1,1 > $o/steps.now
fi
join -t'|' $base $o/steps.now | awk -F'|' '{ x = $3 / $2; printf "%-20s rust %7d  frde %7d  %5.2fx\n", $1, $2, $3, x; s += log(x); n++ } END { printf "%d together %.3fx\n", n, exp(s/n) }' | sort -t'x' -k1 | sort -k1,1 | awk '{ print }' | sort -r -n -k 1
