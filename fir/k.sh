#!/bin/sh
# Builds the whole kernel with Fir: target/run/kernel.efi. What proven.txt names has to be proven.
cd "$(dirname "$0")"; mkdir -p target/run; rm -f target/run/kernel.efi
./vault.sh --if-older || exit 1
FIR_MAP=target/run/kmap ./l.sh kernel -o target/run/kernel.efi --efi --with target/vault.elf --proven proven.txt
