#!/bin/sh
# Compiles the layers of the database: d.sh <layer|path of a program> [words for the compiler].
cd "$(dirname "$0")"; L=../frde-lang; want=$1; shift
mini=$(ls -d ~/.cargo/registry/src/*/miniz_oxide-0.9.*/src/lib.rs | tail -1); adler=$(ls -d ~/.cargo/registry/src/*/adler2-*/src/lib.rs | tail -1)
a="adler2=$adler miniz_oxide=$mini:with-alloc db_disk=$PWD/disk/src/lib.frde db_wal=$PWD/wal/src/lib.frde::db_disk db_runs=$PWD/runs/src/lib.frde::db_disk,db_wal,miniz_oxide"
[ -f facts/src/lib.frde ] && a="$a db_facts=$PWD/facts/src/lib.frde::db_disk,db_runs"
[ -f access/src/lib.frde ] && a="$a frde_db=$PWD/access/src/lib.frde::db_disk,db_facts"
a="$a db_sim=$PWD/sim/src/lib.frde::db_disk"
a="$a fos_json_derive=$L/std/json_derive.frde fos_json=$L/../crates/json/src/lib.frde::fos_json_derive db_client=$PWD/client/src/lib.frde::fos_json db_server=$PWD/server/src/lib.frde::db_client,fos_json,frde_db"
a="$a db_finance=$PWD/finance/src/lib.frde::db_sim,frde_db"
case $want in
  /*|*/*) a="$a $(basename "$want" .frde)=$(realpath "$want"):${TEST:+test}:db_disk,db_wal,db_runs,db_sim$([ -f facts/src/lib.frde ] && echo ,db_facts)$([ -f access/src/lib.frde ] && echo ,frde_db),db_finance,db_client,db_server,fos_json";;
  *) a=$(echo "$a" | tr ' ' '\n' | sed "/_$want=/q" | paste -sd' ');;
esac
exec ${FRDE:-$L/target/frde} $a "$@"
