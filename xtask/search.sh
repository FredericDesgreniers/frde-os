#!/bin/sh
# Looks for what goes wrong when the screen is drawn in part, with `search` in crates/sim/tests/drawing.frde: one part after the
# other of what lands in main, for two hours at most, and the next time it goes on from there. `search.sh on` does it every
# night. It never takes a turn that a check or a landing waits for, and only gets the processor when nobody else wants it.
cd "$(dirname "$0")/.." || exit
to=~/.cache/frde-search; units=~/.config/systemd/user
if [ "$1" = on ]; then
  mkdir -p $units
  printf '[Unit]\nDescription=Search for mistakes in what frde_os draws\n\n[Service]\nType=oneshot\nExecStart="%s/xtask/search.sh"\nNice=19\nCPUWeight=1\nCPUQuota=100%%\nMemoryMax=3G\nTimeoutStartSec=2h\n' "$PWD" > $units/frde-os-search.service
  printf '[Unit]\nDescription=Search every night for mistakes in what frde_os draws\n\n[Timer]\nOnCalendar=03:00\n\n[Install]\nWantedBy=timers.target\n' > $units/frde-os-search.timer
  systemctl --user daemon-reload && systemctl --user enable --now frde-os-search.timer
  exit
fi
end=$(($(date +%s) + 5100)); mkdir -p $to
if [ -e $to/repo ]; then git -C $to/repo checkout -q --detach ${1:-main}; else git worktree add -qf --detach $to/repo ${1:-main}; fi || exit
cd $to/repo/frde-lang && ./vault.sh --if-older && ./make.sh && TEST=drawing ./l.sh sim -o $to/drawing --with target/vault.elf || exit
cd ../crates/sim || exit; export CARGO_MANIFEST_DIR=$PWD
n=$(cat $to/next 2> /dev/null || echo 0)
while [ $(date +%s) -lt $end ]; do
  SEARCH=$n timeout 1800 $to/drawing --exact search > $to/last 2>&1 || {
    how=$?; echo "== part $n of $(git rev-parse --short HEAD), $(date +%F), ended with $how"; grep -a ^FOUND $to/last; tail -n 4 $to/last
  } >> $to/found
  n=$((n + 1)); echo $n > $to/next
done
# Also what an earlier night found, until someone has looked and taken the file away.
[ ! -s $to/found ] || { echo "found something: $to/found"; exit 1; }
