#!/bin/sh
# Runs the compiler, and stops it if it hangs. It takes seconds, but many times that when the computer has much else to do.
cd "$(dirname "$0")"; . ./mac.sh; mkdir -p target/run
timeout -s KILL ${T:-300} ${FRDE:-./target/frde} "$@" > target/run/fe 2>&1 &
p=$!
wait $p; r=$?
[ $r = 137 ] || [ $r = 124 ] && echo HANGS; [ $r -gt 1 ] && { echo "exit $r"; grep -m1 -A1 panicked target/run/fe | cut -c1-300; }
grep '^error' target/run/fe | sed -E 's/`[^`]*`/_/g' | sort | uniq -c | sort -rn | head -${N:-40}
tail -3 target/run/fe
exit $r
