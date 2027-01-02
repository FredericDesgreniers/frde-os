#!/bin/sh
# Everything that one does with this repo: ./do says what there is.
cd -P "$(dirname "$0")" || exit
# What runs for real is made by tools that no other checkout made. Only the database then takes what a landing made of the same files.
case $1 in build|site|publish|database) export FRDE_MAKES_ITS_OWN=yes;; esac
# Each repo inside this one is put where this commit wants it, but for one that somebody worked in since. All checkouts share its clone: the one next to this repo, or else one in the .git of this repo.
git ls-files --stage 2> /dev/null | sed -n 's/^160000 \([0-9a-f]*\) 0\t/\1 /p' | while read -r wants at; do
  ours=$(git rev-parse --path-format=absolute --git-common-dir) clone=$ours/../../$at
  [ -e "$clone/.git" ] || clone=$ours/inside/$at
  if [ ! -e "$at/.git" ] && [ ! -e "$clone" ]; then git submodule --quiet init "$at" && git clone --quiet --bare "$(git config "submodule.$at.url")" "$clone" || exit; fi
  put() { git -C "$at" rev-parse --path-format=absolute --git-path put-here-by-do; }
  if [ ! -e "$at/.git" ]; then
    git -C "$clone" cat-file -e "$wants" 2> /dev/null || git -C "$clone" fetch --quiet origin main:main 2> /dev/null || git -C "$clone" fetch --quiet || exit
    before=target/before-$at; mkdir -p target; [ ! -d "$at" ] || rmdir "$at" 2> /dev/null || { mv "$at" "$before" && echo "what was in $at is in $before now" >&2; } || exit
    git -C "$clone" worktree add --quiet --force --detach "$PWD/$at" "$wants" && echo "$wants" > "$(put)" || exit
    [ ! -d "$before/target" ] || mv "$before/target" "$at/target"
  fi
  # Whoever was in a commit from before this was a repo took away all files that it had then.
  [ $((2 * $(git -C "$at" ls-files --deleted | wc -l))) -le "$(git -C "$at" ls-files | wc -l)" ] || git -C "$at" ls-files -z --deleted | git -C "$at" checkout-index -z --stdin || exit
  put=$(put) is=$(git -C "$at" rev-parse HEAD) was=$(cat "$put" 2> /dev/null)
  if [ "$was" = "$is" ] && [ "$is" != "$wants" ]; then
    git -C "$at" cat-file -e "$wants" 2> /dev/null || git -C "$at" fetch --quiet origin main:main 2> /dev/null || git -C "$at" fetch --quiet || exit
    git -C "$at" checkout --quiet --detach "$wants" && echo "$wants" > "$put" || exit
  # Only what is in a branch there can be moved on from later, or somebody's work would be lost.
  elif [ "$is" = "$wants" ] && [ "$was" != "$is" ] && [ -n "$(git -C "$at" for-each-ref --count=1 --contains "$is")" ]; then echo "$wants" > "$put"; fi
done || exit
[ "$1" != put ] || exit 0
for L in frde-lang ../frde-lang; do [ -f $L/do ] && exec env FRDE_FOR="$PWD" $L/do "$@"; done
echo "clone frde-lang next to this folder" >&2; exit 1
