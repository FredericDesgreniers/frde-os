#!/bin/sh
# The system's own tests on real virtual machines, with the kernel that k.sh made: e2e.sh [names]
# They run from a copy of the last commit that takes the kernel it's given. Nothing else differs, except that this kernel
# may use the vector registers: it saves them when an interrupt comes, and the one by rustc doesn't.
cd "$(dirname "$0")/.."; set -e
c=~/.cache/fir-e2e; n=$c.new; rm -rf "${n:?}"; mkdir -p $n $c
git archive HEAD $(git ls-tree --name-only HEAD | grep -v '^fir$') | tar x -C $n
python3 -I - $n <<'P'
import sys
def change(file, old, new):
    p = f"{sys.argv[1]}/xtask/src/{file}"; s = open(p).read(); assert s.count(old) == 1, (file, old); open(p, "w").write(s.replace(old, new))
change("e2e.rs", "    no_vector_registers(&efi);", "    let _ = no_vector_registers;")
change("e2e.rs", "vm::build(None)", 'std::env::var("FIR_KERNEL").unwrap()')
P
rsync -rlpc --delete --exclude /run --exclude /target --exclude /.git $n/ $c/; cp /tmp/fir-run/kernel.efi /tmp/fir-run/k1.efi; cd $c
CARGO_TARGET_DIR=$c-target nice ~/.cargo/bin/cargo build -q -p xtask
FIR_KERNEL=/tmp/fir-run/k1.efi exec timeout 900 $c-target/debug/xtask e2e "$@"
