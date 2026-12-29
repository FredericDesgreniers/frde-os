#!/bin/sh
# Shortcut for `cargo xtask`, using the Rust toolchain this repo pins.
cd "$(dirname "$0")" || exit
# The tools are Rust and use some of the layers, which are written in frde-lang. Rust understands
# them too, but not the ending of their names, so it gets a copy. Only what changed is written.
mkdir -p target/rust; ln -sfn ../../assets target/rust/assets; ln -sfn ../../extensions target/rust/extensions
find crates -type f -path 'crates/*/src/*' -o -type f -path 'crates/web/page/*' | while read -r f; do
  to=target/rust/$f; case $f in *.frde) [ -e "${f%.frde}.rs" ] && continue; to=${to%.frde}.rs;; esac
  cmp -s "$f" "$to" || { mkdir -p "${to%/*}"; cp "$f" "$to.$$" && mv "$to.$$" "$to"; }
done
PATH="$HOME/.cargo/bin:$PATH" exec cargo xtask "$@"
