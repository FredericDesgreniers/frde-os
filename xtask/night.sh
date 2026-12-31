#!/bin/sh
# Every test of what is in main and every rule, with all rounds, also those that a landing skips because they would do the same as
# when they passed. So whatever is skipped wrongly shows within a day. `night.sh on`, once in the main folder, does it every night.
cd "$(dirname "$0")/.." || exit
to=~/.cache/frde-night; units=~/.config/systemd/user
if [ "$1" = on ]; then
  mkdir -p $units
  printf '[Unit]\nDescription=Run every test of frde_os\n\n[Service]\nType=oneshot\nExecStart="%s/xtask/night.sh"\nEnvironment="PATH=%s"\nNice=10\nCPUWeight=20\nCPUQuota=1000%%\nMemoryHigh=9G\nTimeoutStartSec=2h\n' "$PWD" "$PATH" > $units/frde-os-night.service
  printf '[Unit]\nDescription=Run every test of frde_os every night\n\n[Timer]\nOnCalendar=05:00\nPersistent=true\n\n[Install]\nWantedBy=timers.target\n' > $units/frde-os-night.timer
  systemctl --user daemon-reload && systemctl --user enable --now frde-os-night.timer
  exit
fi
# `./os land` says so while this file is there.
failed=$(git rev-parse --path-format=absolute --git-common-dir)/frde-os-night-failed; mkdir -p $to
{
  if [ -e $to/repo ]; then git -C $to/repo checkout -q --detach ${1:-main}; else git worktree add -qf --detach $to/repo ${1:-main}; fi &&
  git -C $to/repo log -1 --format='%h, %cd' && timeout 6600 $to/repo/os check --all
} > $to/last 2>&1 && rm -f "$failed" && exit
cp $to/last "$failed"; exit 1
