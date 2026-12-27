#!/bin/sh
# Shortcut for `cargo xtask`, using the Rust toolchain this repo pins.
cd "$(dirname "$0")" && PATH="$HOME/.cargo/bin:$PATH" exec cargo xtask "$@"
