#!/bin/sh
# Everything that one does with this repo. The tool behind it is in `xtask`.
cd "$(dirname "$0")" || exit
xtask/make.sh || exit 1
PATH="$HOME/.cargo/bin:$PATH" exec target/xtask "$@"
