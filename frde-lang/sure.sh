#!/bin/sh
# How much of the system is shown to never fail: where each function is, and what isn't clear about the others.
cd "$(dirname "$0")"; mkdir -p target/run
FRDE_OS_EDITION=$PWD/../extensions/computer.rs CARGO_PKG_VERSION=0.1.0 ./target/release/frde check --sure $(V=1 ./l.sh kernel | head -1) 2>/dev/null > target/run/sure; tail -1 target/run/sure
grep "isn't clear" target/run/sure | sed "s/.*it isn/isn/;s|$PWD/||" | sort | uniq -c | sort -rn | head -${1:-20}
