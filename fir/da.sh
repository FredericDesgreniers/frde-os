#!/bin/sh
# The machine code of functions in what os.sh made, with where its time went if pf.sh ran before: da.sh name
cd "$(dirname "$0")"; o=/tmp/fir-run
set -- $(grep -E " $1\$" $o/os.map | head -1); a=0x$1; e=$(printf '0x%x' $((a + $2)))
sort /tmp/fir-run/ips | uniq -c > /tmp/fir-run/hits
objdump -D -b binary -mi386:x86-64 -Mintel --adjust-vma=0x400000 --start-address=$a --stop-address=$e $o/os.f | cut -f 1,3 | tail -n +8 | awk 'BEGIN { while ((getline l < "/tmp/fir-run/hits") > 0) { split(l, p, " "); h[p[2]] = p[1] } } { a = $1; sub(/:.*/, "", a); printf "%6s %s\n", h[a], $0 }'
