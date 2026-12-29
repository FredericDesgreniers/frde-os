#!/bin/sh
# Random input for each layer that has a test for it: r.sh [how many] [first seed]. What a function does has to be the same before and after.
# With `r.sh lives [how many] [first seed]`, small programs: none that the compiler accepts may look at something that is gone.
cd "$(dirname "$0")"; mkdir -p target/run; k=4
export FRDE_STD=$PWD/std/lib.frde; frde=$(realpath ${FRDE:-./target/frde})
fast() {
  n=${1:-60000}; from=${2:-1}; rm -f target/run/random target/run/random.?
  $frde $(./own.sh sound | head -n 3) random=layers/fast/tests/random.rs -o target/run/random || return 1
  for i in $(seq 0 $((k-1))); do target/run/random $((n/k)) $((from+i*n/k)) > target/run/random.$i 2>&1 & done; wait
  cat target/run/random.?; [ "$(cat target/run/random.? | grep -c '^[0-9]* seeds')" = $k ]
}
lives() {
  n=${1:-4000}; from=${2:-1}; rm -f target/run/lives target/run/lives.?.txt
  $frde a=layers/lives/tests/random.rs -o target/run/lives || return 1
  for i in $(seq 0 $((k-1))); do target/run/lives $frde target/run/lives.$i $((n/k)) $((from+i*n/k)) > target/run/lives.$i.txt 2>&1 & done; wait
  cat target/run/lives.?.txt; [ "$(cat target/run/lives.?.txt | grep -c ' 0 bad$')" = $k ]
}
if [ "$1" = lives ]; then shift; lives "$@"; else fast "$@"; fi
