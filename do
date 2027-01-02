#!/bin/sh
# Everything that one does with this repo: ./do says what there is. It needs frde-lang inside this folder or next to it.
cd -P "$(dirname "$0")" || exit
# What runs for real is made by tools that no other checkout made. Only the database then takes what a landing made of the same files.
case $1 in build|site|publish|database) export FRDE_MAKES_ITS_OWN=yes;; esac
for L in frde-lang ../frde-lang; do [ -f $L/do ] && exec env FRDE_FOR="$PWD" $L/do "$@"; done
echo "clone frde-lang next to this folder" >&2; exit 1
