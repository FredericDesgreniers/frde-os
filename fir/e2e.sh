#!/bin/sh
# The system's own tests on real virtual machines, with the kernel that k.sh made: e2e.sh [names]
# The copy of the repository in ~/.cache/fir-e2e takes the kernel that it's given, and nothing else differs.
cp /tmp/fir-run/kernel.efi /tmp/fir-run/k1.efi; cd ~/.cache/fir-e2e && FIR_KERNEL=/tmp/fir-run/k1.efi timeout 900 ~/.cache/fir-e2e-target/debug/xtask e2e "$@"
