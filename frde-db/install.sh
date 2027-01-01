#!/bin/sh
# Makes the database of this computer, or updates it, and starts it as a service of yours: install.sh [--only-make <full path>].
set -e; unset FRDE_DB
cd "$(dirname "$0")"; here=$PWD; L=$here/../frde-lang; to=$here/target/frde-db; mkdir -p target
[ "${1:-}" != --only-make ] || to=$2
"$L/make.sh"
all=$(cd "$L" && V=1 ./l.sh db_server)
(cd "$L" && CARGO_MANIFEST_DIR=$here/server FRDE_STD=$L/std/lib.frde ./target/frde $all "main=$here/server/src/main.frde::db_client,db_server" -o "$to.new")
mv "$to.new" "$to"
[ "${1:-}" != --only-make ] || exit 0
bin=$HOME/.local/bin units=$HOME/.config/systemd/user; mkdir -p "$bin" "$units"
cp "$to" "$bin/frde-db.new"; mv "$bin/frde-db.new" "$bin/frde-db"
# The system holds the socket, so whoever asks while the database starts again waits at it and isn't turned away.
cat > "$units/frde-db.socket" <<'UNIT'
[Unit]
Description=Where programs ask the database of this computer

[Socket]
ListenStream=%h/.local/share/frde-db/socket
SocketMode=0600
DirectoryMode=0700

[Install]
WantedBy=sockets.target
UNIT
cat > "$units/frde-db.service" <<'UNIT'
[Unit]
Description=The database of this computer
Requires=frde-db.socket
StartLimitIntervalSec=0

[Service]
ExecStart=%h/.local/bin/frde-db serve --on-stdin
StandardInput=socket
StandardOutput=journal
StandardError=journal
Restart=always
RestartSec=500ms

[Install]
WantedBy=default.target
UNIT
systemctl --user daemon-reload; systemctl --user enable --quiet frde-db.socket frde-db.service
# One from before made its socket itself, and has to let go of it first.
systemctl --user is-active --quiet frde-db.socket || systemctl --user stop frde-db.service
systemctl --user start frde-db.socket; systemctl --user restart frde-db.service
"$bin/frde-db" look nothing > /dev/null && { echo "the database is at work, in ~/.local/share/frde-db"; exit; }
echo "the database doesn't answer: journalctl --user -u frde-db" >&2; exit 1
