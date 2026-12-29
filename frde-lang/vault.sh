#!/bin/sh
# Builds the vault as one piece that only needs to be put somewhere: target/vault.elf. With exactly the versions
# that the rest of the project has, which `./os check` looks over for known holes. With --if-older, only if something in it has changed.
export LC_ALL=C
cd "$(dirname "$0")"; mkdir -p target
[ "$1" = --if-older ] && [ -z "$(find vault/src vault/Cargo.toml vault.sh ../Cargo.lock ../crates/net/src/tls.rs ../crates/net/src/quantum.rs -newer target/vault.elf 2>&1)" ] && exit
cd vault; cp ../../Cargo.lock Cargo.lock
B="soft"; F="--cfg=getrandom_backend=\"rdrand\" --cfg=curve25519_dalek_backend=\"serial\""
for x in aes polyval poly1305 chacha20 sha2 keccak; do F="$F --cfg=${x}_backend=\"$B\""; done
RUSTFLAGS="$F -Crelocation-model=pic --remap-path-prefix=$HOME=~" ~/.cargo/bin/cargo build --quiet --release --target x86_64-unknown-none --target-dir ../target/vault || exit 1
# Cargo takes out what isn't used, and could add what isn't there.
all() { grep -A1 '^name = ' "$1" | grep -v '^--' | paste -d' ' - - | sort; }
new=$(all ../../Cargo.lock > ../target/lock; all Cargo.lock | grep -v '^name = "vault"' | comm -23 - ../target/lock)
[ -z "$new" ] || { echo "the vault needs what the project's Cargo.lock doesn't have: $new"; exit 1; }
L=$(ls ~/.rustup/toolchains/1.101.0-*/lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld)
U=; for f in start config open send step close random; do U="$U -u vault_$f"; done
$L -flavor gnu -pie --no-dynamic-linker --gc-sections -z norelro -z noexecstack -z separate-code -e vault_random $U -o ../target/vault.elf ../target/vault/x86_64-unknown-none/release/libvault.a
