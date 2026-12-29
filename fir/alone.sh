#!/bin/sh
# Runs something with half a core for itself, and the other half kept idle, so that what others do hardly matters: alone.sh program [args]
q=/tmp/fir-run/quiet; [ -x $q ] || ~/.cargo/bin/rustc -O -o $q "$(dirname "$0")/speed/quiet.rs"
sudo chrt -f 40 taskset -c 3 $q & p=$!
sudo chrt -f 40 taskset -c 2 "$@"; r=$?
sudo pkill -x quiet; wait $p 2>/dev/null; exit $r
