#!/bin/sh
# Where the time goes: prof.sh bench/store.frde [args]
cd "$(dirname "$0")"; mkdir -p ../frde-lang/target/run; FRDE_MAP=$PWD/../frde-lang/target/run/map ./d.sh "$1" -o target/prof || exit 1; shift
sh ../frde-lang/prof.sh $PWD/target/prof "$@"
