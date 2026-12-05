#!/usr/bin/env python3
"""Markdown report of a benchmark CSV: per format and operation, imgalifier against the best reference with the same thread situation.

Usage: python3 -I scripts/bench_report.py [csv ...] [--out file.md] [--format jpeg,png]   (default CSV: every file of benchmark-results/)
"""
import argparse
import math
import sys
from collections import Counter, defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from benchlib import results  # noqa: E402
from benchlib.impls import ROOT  # noqa: E402

OURS = ("own", "wrapper")
TIMED = ("ok", "limit_hit", "mismatch")


def geomean(values):
    return math.exp(sum(math.log(max(v, 1e-6)) for v in values) / len(values))


def fmt_ms(v):
    return f"{v:.1f}" if v < 1000 else f"{v:.0f}"


def load(paths):
    rows = []
    for p in paths:
        rows += results.read_rows(p)
    return rows


def best_reference(file_rows, ours, threads):
    """Fastest non-own row comparable with `ours` at `threads`: same thread count, or a one-thread row of an implementation without threads."""
    best = None
    for r in file_rows:
        if r["kind"] in OURS or r["status"] not in TIMED or not r["median_ms"]:
            continue
        t = int(r["threads_requested"])
        if t == threads or (t == 1 and r["mt_capable"] == "no"):
            if best is None or float(r["median_ms"]) < float(best["median_ms"]):
                best = r
    return best


def section(title, rows):
    out = [f"### {title}", ""]
    impls = defaultdict(list)
    for r in rows:
        impls[(r["implementation"], r["kind"], r["mt_capable"], int(r["threads_requested"]))].append(r)
    out += ["| implementation | kind | mt_capable | threads | files | geomean ms | cpu/wall | not ok |", "|---|---|---|---|---|---|---|---|"]
    for (name, kind, mt, t), rs in sorted(impls.items(), key=lambda kv: (kv[0][3], kv[0][1] not in OURS, kv[0][0])):
        timed = [float(r["median_ms"]) for r in rs if r["median_ms"] and r["status"] in TIMED]
        ratios = [float(r["cpu_wall_ratio"]) for r in rs if r["cpu_wall_ratio"]]
        bad = Counter(r["status"] for r in rs if r["status"] != "ok")
        out.append(f"| {name} | {kind} | {mt} | {t} | {len(timed)} | {fmt_ms(geomean(timed)) if timed else '-'} | {sum(ratios) / len(ratios):.2f} | {', '.join(f'{s} {c}' for s, c in sorted(bad.items())) or '-'} |"
                   if ratios else f"| {name} | {kind} | {mt} | {t} | {len(timed)} | {fmt_ms(geomean(timed)) if timed else '-'} | - | {', '.join(f'{s} {c}' for s, c in sorted(bad.items())) or '-'} |")
    by_file = defaultdict(list)
    for r in rows:
        by_file[r["file"]].append(r)
    cmp_rows = []
    for (name, kind, mt, t), rs in impls.items():
        if kind not in OURS:
            continue
        ratios, ours_ms, ref_ms, winners = [], [], [], Counter()
        for r in rs:
            if r["status"] not in TIMED or not r["median_ms"]:
                continue
            ref = best_reference(by_file[r["file"]], name, t)
            if ref:
                ratios.append(float(r["median_ms"]) / float(ref["median_ms"]))
                ours_ms.append(float(r["median_ms"]))
                ref_ms.append(float(ref["median_ms"]))
                winners[f"{ref['implementation']} ({'1t' if ref['threads_requested'] == '1' else str(ref['threads_requested']) + 't'})"] += 1
        if ratios:
            cmp_rows.append((name, t, len(ratios), geomean(ours_ms), winners.most_common(1)[0][0], geomean(ref_ms), geomean(ratios), sum(1 for x in ratios if x > 2)))
    if cmp_rows:
        out += ["", "Ours against the fastest comparable reference per file (ratio above 1 = ours slower):", "",
                "| ours | threads | files | ours geomean ms | usual winner | best reference geomean ms | ratio | files over 2x slower | flag |", "|---|---|---|---|---|---|---|---|---|"]
        for name, t, n, om, winner, rm, ratio, over in sorted(cmp_rows, key=lambda c: (c[1], c[0])):
            flag = "**SLOWER over 2x**" if ratio > 2 else ("slower" if ratio > 1.1 else "")
            out.append(f"| {name} | {t} | {n} | {fmt_ms(om)} | {winner} | {fmt_ms(rm)} | {ratio:.2f} | {over} | {flag} |")
    skipped = sorted({f"{r['implementation']} (threads_requested {r['threads_requested']}, mt_capable {r['mt_capable']})" for r in rows
                      if r["kind"] not in OURS and r["mt_capable"] != "no" and r["threads_requested"] == "1"} - {f"{r['implementation']} (threads_requested {r['threads_requested']}, mt_capable {r['mt_capable']})" for r in rows if r["threads_requested"] != "1"})
    if skipped:
        out += ["", "Not comparable with the multi-thread rows of ours (only a one-thread row exists): " + "; ".join(skipped) + "."]
    return out + [""]


def problems_section(rows):
    bad = sorted((r for r in rows if r["status"] in results.RETRY_STATUSES | {"mismatch"} and r["status"] != "tool_missing"),
                 key=lambda r: (r["mode"], r["status"], r["format"], r["file"], r["implementation"], r["threads_requested"]))
    if not bad:
        return []
    out = ["## Problems", "", f"{len(bad)} rows with status error, limit_hit, timeout or mismatch.", "",
           "| status | mode | format | file | operation | implementation | threads | note |", "|---|---|---|---|---|---|---|---|"]
    for r in bad:
        note = (r["note"] or r["check"]).replace("|", "\\|").replace("\n", " ")
        out.append(f"| {r['status']} | {r['mode']} | {r['format']} | {r['file']} | {r['operation']} | {r['implementation']} [{r['group']}] | {r['threads_requested']} | {note} |")
    return out + [""]


def build(paths, formats=None, modes=None):
    rows = [r for r in load(paths) if (not formats or r["format"] in formats) and (not modes or r["mode"] in modes)]
    lines = ["# Benchmark report", "", f"Source: {', '.join(Path(p).name for p in map(Path, paths))}, {len(rows)} rows. Thread columns: `threads` is what was requested (1 = single-thread variant pinned to one core), `cpu/wall` is the measured parallelism of the whole item (about 1 = one thread, above 1.3 = really threaded). "
             "Times are medians in milliseconds (geometric mean over the files of the group); external tools include process start and writing the output file. Rows with status mismatch are included in timings and listed in the `not ok` column.", ""]
    lines += problems_section(rows)
    for mode in sorted({r["mode"] for r in rows}):
        lines += [f"## Mode {mode}", ""]
        tree = defaultdict(list)
        for r in rows:
            if r["mode"] == mode:
                tree[(r["format"], r["operation"], r["group"])].append(r)
        for (fmt, op, group), rs in sorted(tree.items()):
            lines += section(f"{fmt} {op}" + ("" if group == "decode" else f" ({group})"), rs)
        missing = sorted({(r["implementation"], r["format"]) for r in rows if r["mode"] == mode and r["status"] == "tool_missing"})
        if missing:
            lines += ["Tool missing: " + ", ".join(f"{n} ({f})" for n, f in missing) + ".", ""]
        if mode == "ultrafast":
            lines += ["Ultrafast timings were taken with several jobs running at once (shared caches, memory bandwidth, turbo clocks): use them to find crashes, mismatches and large gaps, not for exact ratios.", ""]
    return "\n".join(lines) + "\n"


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("csv", nargs="*")
    ap.add_argument("--out")
    ap.add_argument("--format")
    a = ap.parse_args()
    paths = a.csv or sorted((ROOT / "benchmark-results").glob("*.csv"))
    text = build(paths, a.format.split(",") if a.format else None)
    if a.out:
        Path(a.out).write_text(text)
    else:
        sys.stdout.write(text)


if __name__ == "__main__":
    main()
