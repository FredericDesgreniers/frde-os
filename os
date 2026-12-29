#!/bin/sh
# Shortcut for `cargo xtask`, using the Rust toolchain this repo pins.
cd "$(dirname "$0")" || exit
sh xtask/copy.sh
PATH="$HOME/.cargo/bin:$PATH" exec cargo xtask "$@"
