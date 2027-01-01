# To be read by other scripts here: `turn tests` waits until no other checkout on this computer uses all of it for that.
# They are the turns of `xtask/src/passed.rs`, on the same locks. It's over with `turn_over`, or when the script and all that it started ended.
. ./mac.sh
turn() {
  # Whoever started this has the turn already, and would wait for us while we wait for it.
  [ -n "$TURN" ] && return
  # What isn't in a repo has no other checkouts.
  at=$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null) || return 0
  exec 6> "$at/frde-os-$1.first.lock" 7> "$at/frde-os-$1.lock"
  flock -n 7 || { echo "waiting for another checkout to finish: $1" >&2; flock 7; }
  # A landing that waits has the other lock until its turn comes, and goes first.
  until flock -ns 6; do flock -u 7; flock -s 6; flock -u 6; flock 7; done
  flock -u 6
}
# Closing isn't enough, because whatever still runs has the lock too.
turn_over() { flock -u 7 2>/dev/null; exec 6>&- 7>&-; }
