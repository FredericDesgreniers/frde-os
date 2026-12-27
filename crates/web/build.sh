#!/bin/sh
# Builds the machine for a web page, into a checkout of the website:
#   crates/web/build.sh ~/Code/frde.me
# Needs `wasm-opt`, from the package `binaryen`.
set -eu
site=$(cd "$1" && pwd)
cd "$(dirname "$0")/../.."
PATH="$HOME/.cargo/bin:$PATH"
# Without the names of folders on this computer.
RUSTFLAGS="--remap-path-prefix=$HOME=~" cargo build --release -p fos-web --target wasm32-unknown-unknown --config profile.release.strip=true --config profile.release.lto=true
mkdir -p "$site/public/os" "$site/src/os"
wasm-opt -O3 --all-features -o "$site/public/os/os.wasm" "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/fos_web.wasm"
version=$(cat "$site/public/os/os.wasm" crates/web/page/* | sha256sum | cut -c1-12)
for f in index.html worker.js web.js; do
    sed "s/VERSION/$version/" "crates/web/page/$f" > "$site/public/os/$f"
done
# The server puts these in front of every question, so that nobody can change them.
cp crates/web/page/sites.json "$site/public/os/sites.json"
cp crates/web/page/sites.json "$site/src/os/sites.json"
cp crates/harness/src/instructions.md "$site/src/os/instructions.md"
ls -l "$site/public/os"
