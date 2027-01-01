#!/bin/sh
# Makes the database of this computer, or updates it, and starts it as a service of yours: install.sh [--only-make <full path>].
set -e; unset FRDE_DB
cd "$(dirname "$0")"; here=$PWD; L=$here/../frde-lang; to=$here/target/frde-db; mkdir -p target
[ "${1:-}" != --only-make ] || to=$2
"$L/make.sh"
all=$(cd "$L" && V=1 ./l.sh db_server)
(cd "$L" && CARGO_MANIFEST_DIR=$here/server FRDE_STD=$L/std/lib.frde ./target/frde $all "main=$here/server/src/main.frde::db_server" -o "$to.new")
mv "$to.new" "$to"
[ "${1:-}" != --only-make ] || exit 0
bin=$HOME/.local/bin units=$HOME/.config/systemd/user; mkdir -p "$bin" "$units"
cp "$to" "$bin/frde-db.new"; mv "$bin/frde-db.new" "$bin/frde-db"
printf '[Unit]\nDescription=The database of this computer\n\n[Service]\nExecStart=%%h/.local/bin/frde-db serve\nRestart=always\nRestartSec=2\n\n[Install]\nWantedBy=default.target\n' > "$units/frde-db.service"
systemctl --user daemon-reload; systemctl --user enable --quiet frde-db; systemctl --user restart frde-db
for _ in $(seq 50); do "$bin/frde-db" look nothing > /dev/null 2>&1 && { echo "the database is at work, in ~/.local/share/frde-db"; exit; }; sleep 0.1; done
echo "the database doesn't answer: journalctl --user -u frde-db" >&2; exit 1
