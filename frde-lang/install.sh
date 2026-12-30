#!/bin/sh
# Installs `frde` and its standard library for you alone: install.sh [folder], or in ~/.local.
set -e
# What rustc would advise about the compiler is of no use to whoever installs it.
mkdir -p "${1:-$HOME/.local}"; to=$(realpath "${1:-$HOME/.local}"); cd "$(dirname "$0")"; RUSTFLAGS="-A warnings" ./make.sh
mkdir -p "$to/bin" "$to/lib/frde"
rm -rf "$to/lib/frde/std"; cp -r std "$to/lib/frde/std"
# It remembers the folder that it's made for, which is where it looks for `std`.
CARGO_MANIFEST_DIR="$to/lib/frde" FRDE_STD="$PWD/std/lib.frde" FRDE_KEEP= ./target/frde $(./own.sh) -o "$to/bin/frde.new"
mv "$to/bin/frde.new" "$to/bin/frde"
echo "installed $("$to/bin/frde" --version) as $to/bin/frde"
case ":$PATH:" in *":$to/bin:"*) ;; *) echo "add $to/bin to your PATH to use it from anywhere";; esac
