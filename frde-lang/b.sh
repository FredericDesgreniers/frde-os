#!/bin/sh
# Broken functions, each of which the layer `ir` has to refuse, and one that has to come back from bytes as it was. And the sums of `base`, which are those of everyone.
cd "$(dirname "$0")"; mkdir -p target/run; rm -f target/run/broken
${FRDE:-./target/frde} $(./own.sh | head -n 2) broken=layers/ir/tests/broken.rs -o target/run/broken && target/run/broken && \
  ${FRDE:-./target/frde} $(./own.sh | head -n 1) sums=layers/base/tests/sums.rs -o target/run/sums && target/run/sums
