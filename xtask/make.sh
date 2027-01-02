#!/bin/sh
# Makes the tool behind `./os`, target/xtask, if it's older than its source. Always with the released compiler, and with the std that is
# in that: the tool says whether the compiler here works, so a mistake in that one mustn't be able to make it say so.
cd "$(dirname "$0")/../frde-lang" || exit
. ./mac.sh; ./vault.sh --if-older || exit 1
mkdir -p ../target; exec 9> ../target/xtask.lock; flock 9
of="$(find ../xtask ../assets ../crates ../frde-db layers std/json_derive.frde std/hashbrown.frde own.sh l.sh released.sh target/vault.elf -type f ! -path '*/tests/*' ! -path '*/target/*' | LC_ALL=C sort | xargs sha256sum ../Cargo.lock | sha256sum)"
[ -x ../target/xtask ] && [ "$(cat ../target/xtask.of 2> /dev/null)" = "$of" ] && exit
. ./released.sh; released_std "$(realpath ../target)/xtask.std" || exit 1; rm -f ../target/xtask.of; export FRDE_STD=$std/lib.frde
V= TEST= FEATURES= FRDE_KEEP= FRDE=$released USED=$(realpath ../target)/xtask ./l.sh xtask -o ../target/xtask.new --with target/vault.elf >&2 || exit 1
mv ../target/xtask.new ../target/xtask && echo "$of" > ../target/xtask.of
