#!/bin/sh
# Builds what a web page needs of the vault: page.sh file. With exactly the versions that the rest of the project has,
# which `./os check` looks over for known holes.
export LC_ALL=C
to=$(realpath -m "$1"); cd "$(dirname "$0")/page"; target=$(realpath -m ../../../target/vault-page); mkdir -p "$target"
exec 8> "$target/lock"; flock 8
cp ../../../Cargo.lock Cargo.lock
RUSTFLAGS="--remap-path-prefix=$HOME=~" ~/.cargo/bin/cargo build --quiet --release --target wasm32-unknown-unknown --target-dir "$target" || exit 1
# Cargo takes out what isn't used, and could add what isn't there.
all() { grep -A1 '^name = ' "$1" | grep -v '^--' | paste -d' ' - - | sort; }
all ../../../Cargo.lock > "$target/ours"
new=$(all Cargo.lock | grep -v '^name = "vault-page"' | comm -23 - "$target/ours")
[ -z "$new" ] || { echo "the page's vault needs what the project's Cargo.lock doesn't have: $new"; exit 1; }
cp "$target/wasm32-unknown-unknown/release/vault_page.wasm" "$to.new" && mv "$to.new" "$to"
