#!/bin/sh
# Builds what runs in a web page with frde-lang: web.sh [file].
to=$(realpath -m "${1:-$(dirname "$0")/target/run/web.wasm}"); cd "$(dirname "$0")"; mkdir -p target/run
exec 9> target/lock; flock 9
T=60 ./l.sh web --web -o "$to.new" && mv "$to.new" "$to"
