#!/bin/sh
# Builds what runs in a web page with frde-lang: web.sh [file [layer]]. The layer is `web`, or `run` for what runs the apps, which pages load later.
to=$(realpath -m "${1:-$(dirname "$0")/target/run/web.wasm}"); layer=${2:-web}; cd "$(dirname "$0")"; mkdir -p target/run "$(dirname "$to")"
exec 9> target/lock; flock 9
# The browser itself never lets an app have more memory than this.
[ $layer = run ] && room="--room 2048"
./l.sh $layer --web $room -o "$to.new" && mv "$to.new" "$to"
