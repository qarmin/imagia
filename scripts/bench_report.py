#!/usr/bin/env python3
"""Markdown report of a benchmark CSV: per format and operation, imagia against the best reference with the same thread situation.

Usage: python3 -I scripts/bench_report.py [csv ...] [--out file.md] [--format jpeg,png]   (default CSV: every file of benchmark-results/)
"""

import argparse
import math
import sys
from collections import Counter, defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from benchlib import results
from benchlib.impls import ROOT

OURS = ("own", "wrapper")
TIMED = ("ok", "limit_hit", "mismatch", "known_diff")


def geomean(values: list[float]) -> float:
    return math.exp(sum(math.log(max(v, 1e-6)) for v in values) / len(values))


def fmt_ms(v: float) -> str:
    return f"{v:.1f}" if v < 1000 else f"{v:.0f}"


def load(paths: list[Path]) -> list[dict]:
    """Rows of the CSVs; of several versions of an implementation (rows of older builds stay in the CSV) the last one counts."""
    latest = {}
    for p in paths:
        for r in results.read_rows(p):
            latest[
                (
                    r["mode"],
                    r["format"],
                    r["file"],
                    r["operation"],
                    r["group"],
                    r["implementation"],
                    r["threads_requested"],
                    r["machine"],
                )
            ] = r
    return list(latest.values())


def check_summary(rs: list[dict]) -> str:
    """`exact 28`, or `exact 20, psnr>=41.2 8` for decoders; encoders carry a PSNR/exact check of their output as well."""
    exact = sum(1 for r in rs if r["check"] == "exact")
    psnr = [float(r["check"].split()[1]) for r in rs if r["check"].startswith("psnr ")]
    parts = ([f"exact {exact}"] if exact else []) + ([f"psnr>={min(psnr):.1f} {len(psnr)}"] if psnr else [])
    return ", ".join(parts) or "-"


def sizes_of(rs: list[dict]) -> dict[str, float]:
    return {r["file"]: float(r["output_bytes"]) for r in rs if r["output_bytes"] and float(r["output_bytes"]) > 0}


def baseline_of(impls: dict) -> tuple:
    """Per-file times of the imagia single-thread row of a section (the 1.00 of the scale)."""
    ours = [
        (len(times), name, times) for (name, kind, _, t), times in impls.items() if kind in OURS and t == 1 and times
    ]
    return max(ours, key=lambda o: (o[0], o[1]))[1:] if ours else (None, {})


def section(title: str, rows: list[dict]) -> tuple[list[str], list]:
    """Returns (lines, rows without any timed result): those are reported at the end of the document, not here."""
    groups = defaultdict(list)
    for r in rows:
        groups[(r["implementation"], r["kind"], r["mt_capable"], int(r["threads_requested"]))].append(r)
    times = {
        k: {r["file"]: float(r["median_ms"]) for r in rs if r["median_ms"] and r["status"] in TIMED}
        for k, rs in groups.items()
    }
    no_result = [r for k, rs in groups.items() if not times[k] for r in rs]
    shown = sorted((k for k in groups if times[k]), key=lambda k: (k[3], k[1] not in OURS, k[0]))
    base_name, base = baseline_of({k: times[k] for k in shown})
    base_sizes = (
        sizes_of(groups[next((k for k in shown if k[0] == base_name and k[3] == 1 and times[k] == base), None)])
        if base_name
        else {}
    )
    out = [f"### {title}", ""]
    if not shown:
        return [*out, "No implementation produced a result.", ""], no_result
    out += [
        f"Scale: {base_name} with 1 thread = 1.00, below 1 is faster than it, above 1 slower (geometric mean over the common files)."
        if base
        else "No imagia single-thread result in this group, no scale.",
        "",
        "| implementation | kind | mt_capable | threads | files | geomean ms | ratio | cpu/wall | output KB | size ratio | check | not ok |",
        "|---|---|---|---|---|---|---|---|---|---|---|---|",
    ]
    for k in shown:
        name, kind, mt, t = k
        rs = groups[k]
        ratios = [times[k][f] / base[f] for f in times[k] if f in base]
        ratio = f"{geomean(ratios):.2f}" if ratios else "-"
        cpu = [float(r["cpu_wall_ratio"]) for r in rs if r["cpu_wall_ratio"]]
        bad = Counter(r["status"] for r in rs if r["status"] != "ok")
        own_sizes = sizes_of(rs)
        size_ratios = [own_sizes[f] / base_sizes[f] for f in own_sizes if f in base_sizes]
        size = f"{geomean(size_ratios):.3f}" if size_ratios else "-"
        kb = f"{geomean(list(own_sizes.values())) / 1024:.0f}" if own_sizes else "-"
        out.append(
            f"| {name} | {kind} | {mt} | {t} | {len(times[k])} | {fmt_ms(geomean(list(times[k].values())))} | {ratio} | {f'{sum(cpu) / len(cpu):.2f}' if cpu else '-'} | {kb} | {size} | {check_summary(rs)} | "
            f"{', '.join(f'{s} {c}' for s, c in sorted(bad.items())) or '-'} |"
        )
    if len({k[0] for k in shown}) == 1:
        out += ["", "Only one implementation has results in this group, nothing to compare with."]
    return [*out, ""], no_result


def no_result_section(rows: list[dict]) -> list[str]:
    groups = defaultdict(Counter)
    for r in rows:
        groups[(r["mode"], r["format"], r["operation"], r["implementation"], r["group"], r["threads_requested"])][
            r["status"]
        ] += 1
    if not groups:
        return []
    out = [
        "## No results",
        "",
        "Rows without a timing (tool not installed, error, timeout), kept out of the tables above.",
        "",
        "| mode | format | operation | implementation | threads | statuses |",
        "|---|---|---|---|---|---|",
    ]
    for (mode, fmt, op, impl, group, t), c in sorted(groups.items()):
        out.append(
            f"| {mode} | {fmt} | {op} | {impl} [{group}] | {t} | {', '.join(f'{s} {n}' for s, n in sorted(c.items()))} |"
        )
    return [*out, ""]


ON_PAR = (0.95, 1.05)
REFERENCE_OK = ("ok", "limit_hit")


def label_of(key: tuple[str, str, str]) -> str:
    fmt, op, group = key
    return f"{fmt} {op}" if group in ("decode", f"{fmt}-default") else f"{group} {op}"


def group_ratios(rows: list[dict]) -> dict:
    """{(ours name, threads): {group key: (ratio, winner, files)}}: ours divided by the fastest other implementation per file (geometric mean).

    The others are the rows with the same thread count, plus the one-thread rows of implementations that cannot use threads at all; rows with a mismatching output are not references."""
    tree = defaultdict(list)
    for r in rows:
        if r["median_ms"]:
            tree[(r["format"], r["operation"], r["group"])].append(r)
    out = defaultdict(dict)
    for key, rs in tree.items():
        for ours in {
            (r["implementation"], int(r["threads_requested"])) for r in rs if r["kind"] in OURS and r["status"] in TIMED
        }:
            name, t = ours
            others = defaultdict(list)
            for r in rs:
                if r["kind"] in OURS or r["status"] not in REFERENCE_OK:
                    continue
                rt = int(r["threads_requested"])
                if rt == t or (rt == 1 and r["mt_capable"] == "no"):
                    others[r["file"]].append(r)
            ratios, winners = [], Counter()
            for r in rs:
                if (
                    r["implementation"] == name
                    and int(r["threads_requested"]) == t
                    and r["status"] in TIMED
                    and others.get(r["file"])
                ):
                    best = min(others[r["file"]], key=lambda o: float(o["median_ms"]))
                    ratios.append(float(r["median_ms"]) / float(best["median_ms"]))
                    winners[best["implementation"]] += 1
            if ratios:
                out[ours][key] = (geomean(ratios), winners.most_common(1)[0][0], len(ratios))
    return out


def summary_lines(rows: list[dict], mode: str) -> list[str]:
    ratios = group_ratios([r for r in rows if r["mode"] == mode])
    out = [
        f"## Summary, mode {mode}",
        "",
        (
            "Ratio = time of imagia divided by the time of the fastest other implementation of the same file (geometric mean over the files), compared at the same thread count "
            "(an implementation without threads counts with its one-thread row). Below 1 imagia is faster, above 1 slower; the name is the usual fastest other. "
            f"On par means {ON_PAR[0]} to {ON_PAR[1]}. Other implementations with a mismatching output are not counted."
        ),
        "",
    ]
    for (name, t), groups in sorted(ratios.items(), key=lambda kv: (kv[0][1], kv[0][0] != "imagia", kv[0][0])):
        faster = sorted((v[0], k) for k, v in groups.items() if v[0] < ON_PAR[0])
        par = sorted((v[0], k) for k, v in groups.items() if ON_PAR[0] <= v[0] <= ON_PAR[1])
        slower = sorted((v[0], k) for k, v in groups.items() if v[0] > ON_PAR[1])

        def fmt_list(items: list[tuple[float, tuple]], groups: dict = groups) -> str:
            return ", ".join(f"{label_of(k)} {v:.2f} ({groups[k][1]})" for v, k in items) or "none"

        out += [
            f"### {name}, {t} thread{'s' if t != 1 else ''}",
            "",
            f"- **Faster** ({len(faster)}): {fmt_list(faster)}",
            f"- **On par** ({len(par)}): {fmt_list(par)}",
            f"- **Slower** ({len(slower)}): {fmt_list(slower)}",
            "",
        ]
    seen = {key for g in ratios.values() for key in g}
    ours_only = sorted(
        {
            (r["format"], r["operation"], r["group"])
            for r in rows
            if r["mode"] == mode and r["kind"] in OURS and r["median_ms"]
        }
        - seen
    )
    if ours_only:
        out += [
            "Without any other implementation with a result: " + ", ".join(label_of(k) for k in ours_only) + ".",
            "",
        ]
    return out


def problems_section(rows: list[dict]) -> list[str]:
    bad = sorted(
        (r for r in rows if r["status"] in results.RETRY_STATUSES | {"mismatch"} and r["status"] != "tool_missing"),
        key=lambda r: (r["mode"], r["status"], r["format"], r["file"], r["implementation"], r["threads_requested"]),
    )
    if not bad:
        return []
    out = [
        "## Problems",
        "",
        f"{len(bad)} rows with status error, limit_hit, timeout or mismatch.",
        "",
        "| status | mode | format | file | operation | implementation | threads | note |",
        "|---|---|---|---|---|---|---|---|",
    ]
    for r in bad:
        note = (r["note"] or r["check"]).replace("|", "\\|").replace("\n", " ")
        out.append(
            f"| {r['status']} | {r['mode']} | {r['format']} | {r['file']} | {r['operation']} | {r['implementation']} [{r['group']}] | {r['threads_requested']} | {note} |"
        )
    return [*out, ""]


def known_section(rows: list[dict]) -> list[str]:
    shown = Counter(
        (r["implementation"], r["format"], r["note"]) for r in rows if r["status"] in ("known_diff", "unsupported")
    )
    if not shown:
        return []
    out = [
        "## Known differences and limits",
        "",
        "Outputs that differ from the in-process reference for a known reason (`known_diff`, timed but not used as a speed reference) and files a tool reports as unsupported (`unsupported`, no timing); rules in `scripts/benchlib/known.py`. Cases known to fail are not run; `--no-known` runs everything.",
        "",
        "| implementation | format | rows | reason |",
        "|---|---|---|---|",
    ]
    for (impl, fmt, note), n in sorted(shown.items()):
        out.append(f"| {impl} | {fmt} | {n} | {note.removeprefix('known: ').replace('|', chr(92) + '|')} |")
    return [*out, ""]


def build(paths: list[Path], formats: list[str] | None = None, modes: list[str] | None = None) -> str:
    rows = [r for r in load(paths) if (not formats or r["format"] in formats) and (not modes or r["mode"] in modes)]
    lines = [
        "# Benchmark report",
        "",
        (
            f"Source: {', '.join(Path(p).name for p in map(Path, paths))}, {len(rows)} rows. Thread columns: `threads` is what was requested (1 = single-thread variant pinned to one core), `cpu/wall` is the measured parallelism of the whole item (about 1 = one thread, above 1.3 = really threaded). "
            "Times are medians in milliseconds (geometric mean over the files of the group); external tools include process start and writing the output file. Rows with status mismatch are included in timings and listed in the `not ok` column. Groups and rows without any timing, and the list of problems, are at the end."
        ),
        "",
    ]
    no_result = []
    modes_found = sorted({r["mode"] for r in rows})
    for mode in modes_found:
        lines += summary_lines(rows, mode)
    for mode in modes_found:
        lines += [f"## Mode {mode}", ""]
        tree = defaultdict(list)
        for r in rows:
            if r["mode"] == mode:
                tree[(r["format"], r["operation"], r["group"])].append(r)
        for (fmt, op, group), rs in sorted(tree.items()):
            sec, empty = section(f"{fmt} {op}" + ("" if group == "decode" else f" ({group})"), rs)
            lines += sec
            no_result += empty
        if mode == "ultrafast":
            lines += [
                "Ultrafast timings were taken with several jobs running at once (shared caches, memory bandwidth, turbo clocks): use them to find crashes, mismatches and large gaps, not for exact ratios.",
                "",
            ]
    lines += no_result_section(no_result) + known_section(rows) + problems_section(rows)
    return "\n".join(lines) + "\n"


def main() -> None:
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
