#!/bin/sh
# Compiles the layers up to the one that is named, or only checks them: l.sh layer [words for the compiler].
# Each only sees the others that its Cargo.toml names, and layers.toml says which those can be.
# With FEATURES, that layer has these. With TEST=name, the tests in this file of the layer, or in
# any other file if it's a whole path. With TEST=1 those inside it. With V=1, it only shows what the compiler is given.
cd "$(dirname "$0")"; C=../crates
want=$1; shift
# The versions that `Cargo.lock` names, which `./os check` looks over for known holes.
lib() {
  v=$(grep -A1 "^name = \"$1\"$" ../Cargo.lock | sed -n 's/^version = "\(.*\)"$/\1/p')
  look() { ls -d ~/.cargo/registry/src/*/$1-$v/src/lib.rs 2> /dev/null; }
  d=$(look $1); [ -n "$d" ] || { (cd .. && ~/.cargo/bin/cargo fetch --quiet --locked >&2); d=$(look $1); }
  [ "$(echo "$v" | wc -w)" = 1 ] && [ -f "$d" ] || { echo "Cargo.lock doesn't name one $1 that is here (${v:-none}). Try cargo fetch" >&2; kill $$; }
  echo $d
}
# The database is a thing of its own, next to the system.
folder() { case $1 in frde_db) echo ../frde-db/access;; db_*) echo ../frde-db/${1#db_};; xtask) echo ../xtask;; *) echo $C/$1;; esac; }
name() { case $1 in *db*|xtask) echo $1;; *) echo fos_$1;; esac; }
# What a layer names in this part of its Cargo.toml.
uses() { sed -n "/^\[$2\]/,/^\[/s/^\([a-z][a-z0-9_-]*\)[. ].*/\1/p" $(folder $1)/Cargo.toml | tr - _ | paste -sd,; }
a="fos_json_derive=std/json_derive.frde"
for l in json db_client db_disk db_sim db_wal db_runs:adler2,miniz_oxide db_facts frde_db db_finance db_server map:libm picture:adler2,miniz_oxide,zune_core,zune_jpeg ui:core_maths,ttf_parser,hashbrown,fontdue app layout harness vault net effects link t3 shell far run sim web kernel xtask; do
  d=${l#*:}; n=${l%%:*}
  # The system has the database in itself, so only programs next to it have a use for the service.
  # The tests of the simulator are where all of it is checked, also what nothing uses.
  case $n$want in db_clientdb_client|db_clientdb_server|db_serverdb_server|db_clientsim|db_serversim) ;; db_client*|db_server*) continue;; esac
  # Only tests have a use for the simulator of the database, and for the firm that pushes it.
  case $n$want in db_simdb_*|db_simfrde_db|db_simsim|db_simxtask|db_financedb_finance) ;; db_sim*|db_finance*) continue;; esac
  # What starts the system has no use for the simulator.
  case $want$n in kernelt3|kernelfar|kernelsim|kernelweb|webt3|webfar|websim|xtaskkernel) continue;; esac
  # What runs the apps has the back half of the compiler, and only sees what the system shows of an app.
  case $want$n in rundb_*|runfrde_db|runlayout|runharness|runvault|runnet|runeffects|runlink|runt3|runshell|runfar|kernelrun|webrun) continue;; esac
  [ $n = run ] && a="$a $(sh own.sh | head -n 4 | paste -sd' ')"
  [ "$d" != "$l" ] && for x in $(echo $d | tr , ' '); do
    case "$a" in *" $x="*) continue;; esac
    case $x in
      hashbrown) a="$a hashbrown=std/hashbrown.frde";;
      adler2) a="$a adler2=$(lib adler2)";;
      miniz_oxide) a="$a miniz_oxide=$(lib miniz_oxide):with-alloc";;
      zune_core) a="$a zune_core=$(lib zune-core)";;
      zune_jpeg) a="$a zune_jpeg=$(lib zune-jpeg):scaled";;
      core_maths) a="$a core_maths=$(lib core_maths)";;
      libm) a="$a libm=$(lib libm)";;
      ttf_parser) a="$a ttf_parser=$(lib ttf-parser):no-std-float,opentype-layout,apple-layout,variable-fonts,glyph-names";;
      fontdue) a="$a fontdue=$(lib fontdue):hashbrown";;
    esac; done
  f=lib; case $n in kernel|xtask) f=main;; esac
  features=; [ $n = $want ] && features=$FEATURES
  # A machine under test can have its disk broken.
  case $n$want in harnesssim|harnessxtask) features=simulator;; esac
  [ $n = $want ] && [ "$TEST" = 1 ] && features=${features:+$features,}test
  a="$a $(name $n)=$(folder $n)/src/$f.frde:$features:$(uses $n dependencies)"
  # The tests of the simulator are about the web page too, and those of the lowest layer of the database need what comes after it.
  case $want$n in simsim|db_diskdb_disk) ;; simweb|db_diskdb_sim) break;; *) [ $n = $want ] && break;; esac
done
case $TEST in /*) t=$(basename $TEST .frde)=$TEST;; *) t=$TEST=$(folder $want)/tests/$TEST.frde;; esac
[ -n "$TEST" ] && [ "$TEST" != 1 ] && a="$a $t:test:$(name $want),$(uses $want dependencies),$(uses $want dev-dependencies)"
[ -n "$V" ] && { echo $a; exit; }
[ $want = kernel ] && export FRDE_OS_EDITION=${FRDE_OS_EDITION:-$PWD/../extensions/computer.frde} CARGO_PKG_VERSION=0.1.0
export CARGO_MANIFEST_DIR=$(realpath $(folder $want))
# Someone who tries things gets functions that didn't change from the last time. The checks make everything.
[ -n "$TURN" ] || export FRDE_KEEP=${FRDE_KEEP-$HOME/.cache/frde-lang/kept}
find ~/.cache/frde-lang/kept -maxdepth 1 -type f -mtime +14 -delete 2> /dev/null
# With USED=file, it also looks for mistakes in what nothing uses, and writes next to that file what is used.
[ -n "$USED" ] && set -- "$@" --all --used "$USED.$want.used"
exec ./t.sh $a "$@"
