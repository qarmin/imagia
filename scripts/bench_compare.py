"""Compares two benchmark runs written with BENCH_JSON (one JSON line per case): bench_compare.py old.json new.json

Prints the median of every case present in both files and the change; cases that got more than 5% slower are marked.
"""
import json
import sys


def load(path: str) -> dict[str, float]:
    out = {}
    with open(path) as f:
        for line in f:
            row = json.loads(line)
            out[row["name"]] = row["median"]
    return out


def main(old_path: str, new_path: str) -> None:
    old, new = load(old_path), load(new_path)
    for name in sorted(old.keys() & new.keys()):
        before, after = old[name], new[name]
        change = (after / before - 1.0) * 100.0 if before else 0.0
        mark = "  SLOWER" if change > 5.0 else ""
        print(f"{name:<60} {before * 1e3:>10.3f} ms -> {after * 1e3:>10.3f} ms  {change:>+7.1f}%{mark}")
    for name in sorted(new.keys() - old.keys()):
        print(f"{name:<60} (new)")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
