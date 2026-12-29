#!/bin/sh
# How much of the system is shown to never fail: where each function is, and what isn't clear about the others.
cd "$(dirname "$0")"; mkdir -p /tmp/fir-run
FRDE_OS_EDITION=$PWD/../extensions/computer.rs CARGO_PKG_VERSION=0.1.0 ./target/release/fir check --sure $(V=1 ./l.sh kernel | head -1) 2>/dev/null > /tmp/fir-run/sure; tail -1 /tmp/fir-run/sure
grep "isn't clear" /tmp/fir-run/sure | sed "s/.*it isn/isn/;s|$PWD/||" | sort | uniq -c | sort -rn | head -${1:-20}
