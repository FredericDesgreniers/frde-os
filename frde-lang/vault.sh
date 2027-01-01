#!/bin/sh
# Builds the vault as one piece that only needs to be put somewhere: target/vault.elf. With exactly the versions
# that the rest of the project has, which `./os check` looks over for known holes. With --if-older, only if something in it has changed.
export LC_ALL=C
cd "$(dirname "$0")"; mkdir -p target
# One at a time, and the file is there in one moment, because someone could be using it.
exec 8> target/vault.lock; flock 8
[ "$1" = --if-older ] && [ -z "$(find ../crates/vault vault.sh ../Cargo.lock -newer target/vault.elf 2>&1)" ] && exit
here=$PWD; cd ../crates/vault/piece; cp ../../../Cargo.lock Cargo.lock
B="soft"; F="--cfg=getrandom_backend=\"rdrand\" --cfg=curve25519_dalek_backend=\"serial\""
for x in aes polyval poly1305 chacha20 sha2 keccak; do F="$F --cfg=${x}_backend=\"$B\""; done
RUSTFLAGS="$F -Crelocation-model=pic --remap-path-prefix=$HOME=~" ~/.cargo/bin/cargo build --quiet --release --target x86_64-unknown-none --target-dir $here/target/vault || exit 1
# Cargo takes out what isn't used, and could add what isn't there.
all() { grep -A1 '^name = ' "$1" | grep -v '^--' | paste -d' ' - - | sort; }
new=$(all ../../../Cargo.lock > $here/target/lock; all Cargo.lock | grep -v '^name = "vault"' | comm -23 - $here/target/lock)
[ -z "$new" ] || { echo "the vault needs what the project's Cargo.lock doesn't have: $new"; exit 1; }
L=$(~/.cargo/bin/rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld
U=; for f in start config open send step close random hash new_key public_point sign is_key signed; do U="$U -u vault_$f"; done
$L -flavor gnu -pie --no-dynamic-linker --gc-sections -z norelro -z noexecstack -z separate-code -e vault_random $U -o $here/target/vault.new $here/target/vault/x86_64-unknown-none/release/libvault.a && mv $here/target/vault.new $here/target/vault.elf
