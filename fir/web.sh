#!/bin/sh
# Builds what runs in a web page with Fir: target/run/web.wasm.
cd "$(dirname "$0")"; mkdir -p target/run; rm -f target/run/web.wasm
T=60 ./t.sh $(V=1 ./l.sh shell | head -1) fos_web=../crates/web/src/lib.rs --web -o target/run/web.wasm || exit 1
