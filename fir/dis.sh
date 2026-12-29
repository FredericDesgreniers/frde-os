#!/bin/sh
# The machine code of one function: dis.sh file name
cd "$(dirname "$0")"; FIR_MAP=/tmp/f1/dmap ./target/release/fir a=$1 -o /tmp/f1/d.out || exit 1
set -- $(grep " $2\$" /tmp/f1/dmap | head -1); a=0x$1; e=$(printf '0x%x' $((a + $2)))
objdump -D -b binary -mi386:x86-64 -Mintel --adjust-vma=0x400000 --start-address=$a --stop-address=$e /tmp/f1/d.out | cut -f 1,3 | tail -n +8
