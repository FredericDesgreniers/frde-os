#!/bin/sh
cd "$(dirname "$0")" && PATH=~/.cargo/bin:$PATH cargo build --release 2>&1 | grep -E '^error' -A9 | head -${1:-90}
