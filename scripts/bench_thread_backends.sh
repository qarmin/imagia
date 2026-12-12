#!/usr/bin/env bash
# Compares the scoped std threads with the rayon backend on the parallel paths for several thread counts (needs
# `cargo`, run from the repository root); prints one table, ms (median of 5), lower is better.
set -euo pipefail
counts=${COUNTS:-"1 2 4 8 $(nproc)"}
out=$(mktemp tmp/thread_bench.XXXXXX)
trap 'rm -f "$out"' EXIT
features="png,jpeg2000,jxl,dds,resize"
cargo build -q --release --example thread_backend_bench --features "$features"
cp target/release/examples/thread_backend_bench "$out.std"
cargo build -q --release --example thread_backend_bench --features "$features,rayon"
cp target/release/examples/thread_backend_bench "$out.rayon"
for n in $counts; do
    "$out.std" "$n" >> "$out"
    RAYON_NUM_THREADS=$n "$out.rayon" "$n" >> "$out"
done
rm -f "$out.std" "$out.rayon"
python3 -I - "$out" <<'PY'
import sys, collections
rows = collections.defaultdict(dict)
counts = []
for line in open(sys.argv[1]):
    backend, n, name, ms = line.rstrip("\n").split("\t")
    rows[name][(backend, int(n))] = float(ms)
    if int(n) not in counts:
        counts.append(int(n))
print("| test | " + " | ".join(f"{n} std | {n} rayon" for n in counts) + " |")
print("|---|" + "---|---|" * len(counts))
for name, cells in rows.items():
    print(f"| {name} | " + " | ".join(f"{cells[('std', n)]:.0f} | {cells[('rayon', n)]:.0f}" for n in counts) + " |")
PY
