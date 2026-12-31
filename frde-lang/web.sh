#!/bin/sh
# Builds what runs in a web page with frde-lang: web.sh [file [layer]]. The layer is `web`, or `run` for what runs the apps, which pages load later.
# `web` ends up in two files: what ran in the first seconds of some visits, and the rest as file.rest, which pages load after it.
to=$(realpath -m "${1:-$(dirname "$0")/target/run/web.wasm}"); layer=${2:-web}; cd "$(dirname "$0")"; mkdir -p target/run "$(dirname "$to")"
exec 9> target/lock; flock 9
# The browser itself never lets an app have more memory than this.
if [ $layer = run ]; then ./l.sh run --web --room 2048 -o "$to.new" && mv "$to.new" "$to"; exit; fi
./l.sh web --web --tells -o "$to.tells" && node ../crates/web/tests/first.mjs "$to.tells" "$to.first" &&
./l.sh web --web --first "$to.first" -o "$to.new" && mv "$to.new.rest" "$to.rest" && mv "$to.new" "$to" && rm "$to.tells"
