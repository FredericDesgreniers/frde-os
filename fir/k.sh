#!/bin/sh
# Builds the whole kernel with Fir: /tmp/fir-run/kernel.efi. The vault has to be there. What proven.txt names has to be proven.
cd "$(dirname "$0")"; rm -f /tmp/fir-run/kernel.efi
FIR_MAP=/tmp/f1/kmap ./l.sh kernel -o /tmp/fir-run/kernel.efi --efi --with target/vault.elf --proven proven.txt
