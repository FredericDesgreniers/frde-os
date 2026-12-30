#!/bin/sh
# Builds what runs in a web page with frde-lang: web.sh [file].
to=$(realpath -m "${1:-$(dirname "$0")/target/run/web.wasm}"); cd "$(dirname "$0")"; mkdir -p target/run
exec 9> target/lock; flock 9
# What runs the apps is a program of its own, which goes into this one.
./l.sh run --web -o target/run/space.new && { cmp -s target/run/space.new target/run/space.wasm || mv target/run/space.new target/run/space.wasm; } &&
./l.sh web --web -o "$to.new" && mv "$to.new" "$to"
