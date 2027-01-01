#!/bin/sh
# What the compiler itself is made of: its layers, and which others each of them can name. own.sh [feature]
l() { echo "frde_$1=layers/$1/src/lib.frde:$3:$2"; }
l base "" "$1"; l ir frde_base "$1"; l fast frde_base,frde_ir "$1"; l code frde_base,frde_ir,frde_fast "$1"; l form frde_base,frde_ir "$1"; l lives frde_base,frde_form "$1"
echo "frde=src/main.frde:$1:frde_base,frde_ir,frde_fast,frde_code,frde_form,frde_lives"
