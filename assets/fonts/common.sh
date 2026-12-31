#!/bin/sh
# Makes the small fonts from the whole ones: the letters of most first screens, drawn exactly the same. Needs `python3-fonttools`.
cd "$(dirname "$0")"
for n in regular semibold; do
  python3 -m fontTools.subset ui-$n.otf --output-file=ui-$n-common.otf --legacy-kern --layout-features= --name-IDs= --notdef-outline --no-hinting \
    --unicodes=U+20-7E,U+B7,U+2013,U+2014,U+2018,U+2019,U+201C,U+201D,U+2026
done
