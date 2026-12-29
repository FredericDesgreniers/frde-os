#!/bin/sh
# Random input for each layer that has a test for it: r.sh [how many] [first seed]. What a function does has to be the same before and after.
cd "$(dirname "$0")"; mkdir -p target/run; n=${1:-60000}; from=${2:-1}; k=4
rm -f target/run/random target/run/random.?
${FRDE:-./target/frde} $(./own.sh sound | head -n 3) random=layers/fast/tests/random.rs -o target/run/random || exit 1
for i in $(seq 0 $((k-1))); do target/run/random $((n/k)) $((from+i*n/k)) > target/run/random.$i 2>&1 & done; wait
cat target/run/random.?; [ "$(cat target/run/random.? | grep -c '^[0-9]* seeds')" = $k ]
