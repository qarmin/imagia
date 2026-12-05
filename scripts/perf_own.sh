#!/usr/bin/env bash
# Preliminary speed table of our own decoders against offline references, one run at a time.
# Usage: scripts/perf_own.sh [corpus dir] > table; the corpus is made by scripts/perf_own_corpus.sh.
set -euo pipefail
cd "$(dirname "$0")/.."
C=${1:-tmp/bench_corpus}
BIN=bench/target/release/perf_own
[ -x "$BIN" ] || BIN=target/release/perf_own
REPS=5
OUT=$(mktemp -d tmp/test_out/perf.XXXXXX 2>/dev/null || { mkdir -p tmp/test_out; mktemp -d tmp/test_out/perf.XXXXXX; })
trap 'rm -rf "$OUT"' EXIT

own() { printf '%-34s %-10s %-3s ' "$1" "$2" "$4"; "$BIN" "$2" "$C/$3" "$4" $REPS; }
wall() { # label file command...: median wall ms of the whole process, includes file output
  local label=$1; shift; local ts=()
  "$@" >/dev/null 2>&1 || true
  for _ in $(seq $REPS); do
    local s=$(date +%s%N); "$@" >/dev/null 2>&1; local e=$(date +%s%N); ts+=($(( (e - s) / 1000000 )))
  done
  printf '%-34s %-10s %-3s %s\n' "$label" "ref" "${THREADS:-1}" "$(printf '%s\n' "${ts[@]}" | sort -n | sed -n "$(( (REPS + 1) / 2 ))p") (process wall, with output)"
}

echo "label kind threads median_ms best_ms"
for f in ll_e3 ll_e7 vd_d1 mod_d1; do
  for t in 1 24; do own "jxl $f" jxl-own $f.jxl $t; done
  for t in 1 24; do own "jxl $f" jxl-oxide $f.jxl $t; done
  for t in 1 24; do
    s=$(djxl "$C/$f.jxl" --num_reps=$REPS --num_threads=$t --disable_output 2>&1 | awk '/MP\/s/ { w = $1; h = $3; for (i = 1; i <= NF; i++) if ($i == "MP/s") r = $(i - 1); printf "%.1f", w * h / 1e6 / r * 1000 }' || true)
    printf '%-34s %-10s %-3s %s (djxl, no output)\n' "jxl $f" djxl $t "$s"
  done
done
for f in ll lossy tiled; do
  for t in 1 24; do own "j2k $f" j2k-own $f.j2k $t; done
  for t in 1 24; do THREADS=$t wall "j2k $f opj_decompress -threads $t" opj_decompress -i "$C/$f.j2k" -o "$OUT/o.ppm" -threads $t; done
done
for f in photo prog rst; do
  for t in 1 24; do own "jpeg $f" jpeg-own $f.jpg $t; done
  own "jpeg $f" jpeg-zune $f.jpg 1
  own "jpeg $f" jpeg-decoder $f.jpg 1
  THREADS=1 wall "jpeg $f djpeg" djpeg -outfile "$OUT/o.ppm" "$C/$f.jpg"
done
