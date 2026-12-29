#!/bin/sh
# Runs the compiler for at most a few seconds; if it hangs, says where.
cd "$(dirname "$0")"
timeout -s KILL ${T:-20} ${FIR:-./target/release/fir} "$@" > /tmp/fe 2>&1 &
p=$!
wait $p; r=$?
[ $r = 137 ] && echo HANGS; [ $r -gt 1 ] && { echo "exit $r"; grep -m1 -A1 panicked /tmp/fe | cut -c1-300; }
grep '^error' /tmp/fe | sed -E 's/`[^`]*`/_/g' | sort | uniq -c | sort -rn | head -${N:-40}
tail -3 /tmp/fe
exit $r
