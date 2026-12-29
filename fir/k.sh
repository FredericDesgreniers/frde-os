#!/bin/sh
# Builds the whole kernel with Fir: /tmp/fir-run/kernel.efi. What proven.txt names has to be proven.
cd "$(dirname "$0")"; mkdir -p /tmp/fir-run; rm -f /tmp/fir-run/kernel.efi
# The vault, unless it's newer than everything that is in it.
[ -n "$(find vault/src vault/Cargo.toml vault.sh ../Cargo.lock ../crates/net/src/tls.rs ../crates/net/src/quantum.rs -newer target/vault.elf 2>&1)" ] && { ./vault.sh || exit 1; }
FIR_MAP=/tmp/fir-run/kmap ./l.sh kernel -o /tmp/fir-run/kernel.efi --efi --with target/vault.elf --proven proven.txt
