#!/bin/sh
# Builds the whole kernel with frde-lang: k.sh [file]. What proven.txt names has to be proven.
to=$(realpath -m "${1:-$(dirname "$0")/target/run/kernel.efi}"); cd "$(dirname "$0")"; mkdir -p target/run
# One at a time, and the file is there in one moment, because someone could be using it.
exec 9> target/lock; flock 9
./vault.sh --if-older || exit 1
# What runs the apps is a program of its own, which goes into this one.
FEATURES=alone ./l.sh run --at 0x7f8000000000 -o target/run/space.new && { cmp -s target/run/space.new target/run/space.elf || mv target/run/space.new target/run/space.elf; } &&
FRDE_MAP=target/run/kmap ./l.sh kernel -o "$to.new" --efi --with target/vault.elf --proven proven.txt && mv "$to.new" "$to"
