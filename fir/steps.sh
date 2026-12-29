#!/bin/sh
# What a step of the app language takes in some of the tests of os.sh, against what it took by rustc: steps.sh [name,name]. After os.sh with BUILD=1.
cd "$(dirname "$0")"; o=/tmp/fir-run; export ONLY="$1"
r() { sudo ONLY="$ONLY" nice -n -20 taskset -c 2 "$@" | grep '| ' | sed 's/| */|/'; }
[ -n "$ONLY" ] || [ -f $o/steps.base ] && [ -z "$BASE" ] || for i in 1 2 3; do r $o/steps.r nothing_runs_away --nocapture --test-threads=1; done | sort -t'|' -k1,1 -k2n | sort -t'|' -u -k1,1 > $o/steps.base
for i in 1 2; do r $o/steps.f --one nothing_runs_away; done | sort -t'|' -k1,1 -k2n | sort -t'|' -u -k1,1 > $o/steps.now
join -t'|' $o/steps.base $o/steps.now | awk -F'|' '{ x = $3 / $2; printf "%-20s rust %7d  fir %7d  %5.2fx\n", $1, $2, $3, x; s += log(x); n++ } END { printf "%d together %.3fx\n", n, exp(s/n) }' | sort -t'x' -k1 | sort -k1,1 | awk '{ print }' | sort -r -n -k 1
