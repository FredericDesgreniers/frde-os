#!/bin/sh
# The machine code of one function: dis.sh file name
cd "$(dirname "$0")"; mkdir -p target/run; FRDE_MAP=target/run/dmap ./target/release/frde a=$1 -o target/run/d.out || exit 1
set -- $(grep " $2\$" target/run/dmap | head -1); a=0x$1; e=$(printf '0x%x' $((a + $2)))
objdump -D -b binary -mi386:x86-64 -Mintel --adjust-vma=0x400000 --start-address=$a --stop-address=$e target/run/d.out | cut -f 1,3 | tail -n +8
