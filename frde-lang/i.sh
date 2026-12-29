#!/bin/sh
# The compiler that made itself has to be the one that rustc makes of the same source, to the last byte.
# Then no mistake can be handed on from one to the next. It may make the ones after it from now on.
# If not, the next one starts from rustc again.
cd "$(dirname "$0")"; mkdir -p target/run ~/.cache/frde-lang; export CARGO_MANIFEST_DIR=$PWD
same() {
  rm -f target/run/by-itself target/run/by-rust
  ${FRDE:-./target/frde} frde=src/main.rs -o target/run/by-itself && cmp target/run/by-itself target/frde &&
  ~/.cargo/bin/cargo build --quiet --release && ./target/release/frde frde=src/main.rs -o target/run/by-rust && cmp target/run/by-itself target/run/by-rust
}
same || { [ -n "$FRDE" ] || rm -f ~/.cache/frde-lang/frde target/frde.of; exit 1; }
cp target/run/by-itself ~/.cache/frde-lang/frde.$$ && mv ~/.cache/frde-lang/frde.$$ ~/.cache/frde-lang/frde
