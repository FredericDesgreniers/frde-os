#!/bin/sh
# Runs something with half a core for itself, and the other half kept idle, so that what others do hardly matters: alone.sh program [args]
# Never at a real-time priority: that starves the kernel itself on those cores, and then everything on the machine waits.
q=/tmp/fir-run/quiet; [ -x $q ] || ~/.cargo/bin/rustc -O -o $q "$(dirname "$0")/speed/quiet.rs"
sudo nice -n -20 taskset -c 3 $q & p=$!
sudo ONLY="$ONLY" nice -n -20 taskset -c 2 "$@"; r=$?
sudo pkill -x quiet; wait $p 2>/dev/null; exit $r
