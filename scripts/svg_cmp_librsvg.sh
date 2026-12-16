#!/bin/bash
# Compares imagia and librsvg (rsvg-convert) against resvg 0.51 (tmp/resvg051-target) for every suite SVG outside text/. Setup in docs/TODO.md (SVG section): needs tmp/librsvg-target and tmp/imagia_cmp.
# Output: tmp/test_out/rsvg_cmp/result.tsv (file, ours_bad, librsvg_bad; fraction of pixels differing by >16% in any channel, -1 = failed to render)
cd "$(dirname "$0")/.."
ROOT=$PWD
SUITE=$ROOT/tmp/resvg-src/crates/resvg/tests/tests
OUT=$ROOT/tmp/test_out/rsvg_cmp
one() {
  svg=$1; ROOT=$2; OUT=$3; SUITE=$4
    id=$(echo "${svg#$SUITE/}" | tr '/' '_'); id=${id%.svg}
  ref=$OUT/$id.ref.png; timeout 20 $ROOT/tmp/resvg051-target/release/resvg "$svg" "$ref" >/dev/null 2>&1; [ -s "$ref" ] || exit 0
  W=$(magick identify -format %w "$ref"); H=$(magick identify -format %h "$ref")
  ours=$OUT/$id.ours.png; lib=$OUT/$id.lib.png
  timeout 20 $ROOT/tmp/imagia_cmp convert "$svg" "$ours" >/dev/null 2>&1
  timeout 20 $ROOT/tmp/librsvg-target/release/rsvg-convert -w "$W" -h "$H" -o "$lib" "$svg" >/dev/null 2>&1
  m() { [ -s "$1" ] || { echo -1; return; }
        magick compare -metric AE -fuzz 16% "$ref" "$1" null: 2>&1 | awk -v t=$((W*H)) '{printf "%.5f", $1/t}'; }
  printf '%s\t%s\t%s\n' "${svg#$SUITE/}" "$(m "$ours")" "$(m "$lib")"
}
export -f one
find "$SUITE" -name '*.svg' -not -path '*/text/*' | sort | xargs -P 12 -I{} bash -c 'one {} '"$ROOT $OUT $SUITE" > "$OUT/result.raw"
sort "$OUT/result.raw" > "$OUT/result.tsv"; rm "$OUT/result.raw"
awk -F'\t' '$2>=0 && $3>=0 { n++; if ($2<=0.001) a++; if ($3<=0.001) b++; if ($2<$3-0.001) w++; if ($3<$2-0.001) l++ }
  $2<0 {fo++} $3<0 {fl++}
  END { printf "compared %d (both rendered)\nclose (<=0.1%% pixels off): imagia %d, librsvg %d\nimagia clearly closer to resvg: %d, librsvg clearly closer: %d\nfailed to render: imagia %d, librsvg %d\n", n,a,b,w,l,fo,fl }' "$OUT/result.tsv"
