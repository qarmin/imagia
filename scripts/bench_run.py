#!/usr/bin/env python3
"""Benchmark runner: `bench_run.py run <slow|fast|ultrafast> [filters]` and `bench_run.py status <mode> [filters]`; see docs/results/BENCHMARKS.md."""

import argparse
import os
import platform
import queue
import signal
import sys
import threading
import time
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import IO

from benchlib.plan import Item

sys.path.insert(0, str(Path(__file__).resolve().parent))

import bench_report
from benchlib import execute, known, plan, results
from benchlib.impls import ROOT

MODES = {
    # warm-up runs, measured iterations, per-item limit in seconds
    "slow": {"warmup": 1, "iters": 5, "limit_s": 20.0},
    "fast": {"warmup": 0, "iters": 1, "limit_s": 20.0},
    "ultrafast": {"warmup": 0, "iters": 1, "limit_s": 10.0},
}


def split(value: str | None) -> list[str] | None:
    return [v for v in value.split(",") if v] if value else None


def parse() -> argparse.Namespace:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("command", choices=["run", "status", "list"])
    ap.add_argument("mode", nargs="?", default="slow", choices=list(MODES))
    ap.add_argument("--format", help="comma separated formats (corpus folder names, e.g. jpeg,png)")
    ap.add_argument("--file", help="comma separated substrings of the file path")
    ap.add_argument("--impl", help="comma separated substrings of the implementation name")
    ap.add_argument("--op", choices=["decode", "encode"])
    ap.add_argument("--largest", action="store_true", help="decode: only the largest file of each format")
    ap.add_argument(
        "--smoke",
        action="store_true",
        help="2 images per format; results go to tmp/test_out/bench_smoke instead of benchmark-results",
    )
    ap.add_argument("--csv", help="result file (default benchmark-results/<mode>.csv)")
    ap.add_argument(
        "--rerun",
        choices=["all", "failed"],
        help="all: ignore the CSV; failed: redo error, mismatch, limit_hit, timeout and tool_missing rows",
    )
    ap.add_argument("--limit", type=float, help="per item time limit in seconds (default depends on the mode)")
    ap.add_argument(
        "--hard-cap", type=float, default=120.0, help="seconds after which a process is killed (default 120)"
    )
    ap.add_argument("--iters", type=int, help="measured iterations (default depends on the mode)")
    ap.add_argument(
        "--mt-threads",
        type=int,
        default=4,
        help="threads of the multi-thread variants (default 4: more threads cost start-up and resources for little gain)",
    )
    ap.add_argument("--jobs", type=int, default=6, help="ultrafast: concurrent single-threaded jobs (default 6)")
    ap.add_argument(
        "--summary-every",
        type=int,
        default=0,
        help="print the status summary every N items (default never; SIGUSR1 prints it at any time)",
    )
    ap.add_argument(
        "--no-known",
        action="store_true",
        help="also run and report the cases listed in scripts/benchlib/known.py as unsupported or known differences",
    )
    ap.add_argument("--dry-run", action="store_true", help="only count the planned items")
    return ap.parse_args()


def cpu_model() -> str:
    """The processor name instead of the host name, so results of equal machines share one key and no host is published."""
    try:
        for line in Path("/proc/cpuinfo").read_text().splitlines():
            if line.startswith("model name"):
                return " ".join(line.split(":", 1)[1].split())
    except OSError:
        pass
    return platform.processor() or platform.machine()


def list_impls() -> None:
    from benchlib.impls import REGISTRY, version_of

    print(
        "| operation | group | implementation | kind | formats | mt_capable | how threads are set | version |\n|---|---|---|---|---|---|---|---|"
    )
    for i in REGISTRY:
        formats = ", ".join(i.formats) if len(i.formats) < 6 else f"{len(i.formats)} formats"
        kind = i.kind + (
            " (" + ", ".join(f"{f}: {k}" for f, k in i.kind_by_format.items()) + ")" if i.kind_by_format else ""
        )
        print(f"| {i.op} | {i.group} | {i.name} | {kind} | {formats} | {i.mt} | {i.threads_how} | {version_of(i)} |")


class Tee:
    def __init__(self, *streams: IO[str]) -> None:
        self.streams = streams

    def write(self, text: str) -> None:
        for s in self.streams:
            s.write(text)
            s.flush()

    def flush(self) -> None:
        for s in self.streams:
            s.flush()


def start_log(mode: str) -> Path:
    log_dir = plan.TMP / "bench_logs"
    log_dir.mkdir(parents=True, exist_ok=True)
    path = log_dir / f"{mode}-{time.strftime('%Y%m%d-%H%M%S')}.log"
    sys.stdout = Tee(sys.__stdout__, path.open("w"))
    print(f"log: {path}")
    return path


def main() -> None:
    a = parse()
    known.ENABLED = not a.no_known
    if a.command == "list":
        return list_impls()
    if a.command == "run" and not a.dry_run:
        start_log(a.mode)
    ncpu = os.cpu_count() or 1
    machine = f"{cpu_model()}/{ncpu}c"
    cfg = execute.Config(mode=a.mode, hard_cap_s=a.hard_cap, ncpu=ncpu, machine=machine, **MODES[a.mode])
    if a.limit:
        cfg.limit_s = a.limit
    if a.iters:
        cfg.iters = a.iters
    csv_path = (
        Path(a.csv)
        if a.csv
        else (plan.TMP / "test_out" / "bench_smoke" if a.smoke else ROOT / "benchmark-results") / f"{a.mode}.csv"
    )
    if not any(r.is_dir() for r in plan.DEFAULT_CORPUS):
        sys.exit("no benchmark corpus: run `just corpus-bench` (tmp/bench_corpus) first")
    items = plan.build_plan(
        a.mode,
        max(2, min(a.mt_threads, ncpu)),
        split(a.format),
        split(a.file),
        split(a.impl),
        a.op,
        a.smoke,
        largest=a.largest,
    )
    keys = [(results.key_of(execute.base_row(cfg, it)), it.format) for it in items]
    rows = results.read_rows(csv_path)
    print(f"{a.mode}: {len(items)} planned items, {len(rows)} rows in {csv_path} (machine {machine})")
    if a.command == "status":
        results.print_status(keys, rows)
        return None
    by_key = {results.key_of(r): r for r in rows}

    def pending(k: tuple) -> bool:
        if a.rerun == "all" or k not in by_key:
            return True
        return a.rerun == "failed" and by_key[k]["status"] in results.RETRY_STATUSES | {"mismatch"}

    todo = [(it, k) for it, (k, _) in zip(items, keys, strict=False) if pending(k)]
    already = len(items) - len(todo)
    if a.dry_run or not todo:
        print(
            f"{len(todo)} items to run"
            if todo
            else "nothing to do, every item is in the CSV (use --rerun failed or --rerun all)"
        )
        return None
    if not execute.BIN.exists():
        sys.exit(f"{execute.BIN} is missing: cargo build --release -p imagia-bench --bin bench_item")
    if a.rerun == "all":
        filtered = any((a.format, a.file, a.impl, a.op))
        planned = {k[:7] + k[8:] for k, _ in keys}
        rows = [r for r in rows if filtered and results.slot_of(r) not in planned]
        results.rewrite(csv_path, rows)
    writer = results.Writer(csv_path)
    allowed = sorted(os.sched_getaffinity(0))
    jobs = max(1, min(a.jobs, len(allowed))) if a.mode == "ultrafast" else 1
    state = {"done": already, "session": 0, "start": time.time(), "rows": list(rows)}
    lock = threading.Lock()
    slots = queue.Queue()
    for s in range(jobs):
        slots.put(s)

    def summary() -> None:
        with lock:
            latest = {results.key_of(r): r for r in state["rows"]}
            print("---- summary ----")
            results.print_status(keys, list(latest.values()))
            print("-----------------")

    signal.signal(signal.SIGUSR1, lambda *_: summary())

    def work(entry: tuple[Item, tuple]) -> None:
        item, _ = entry
        slot = slots.get()
        try:
            try:
                row = execute.run_item(cfg, item, allowed[-1 - slot], slot)
            except Exception as e:  # a harness bug must not stop the run
                row = execute.base_row(cfg, item)
                row.update(status="error", note=f"harness: {type(e).__name__}: {e}"[:200])
            report(row, item)
        finally:
            slots.put(slot)

    def report(row: dict, item: Item) -> None:
        writer.append(row)
        with lock:
            state["done"] += 1
            state["session"] += 1
            state["rows"].append(row)
            elapsed = time.time() - state["start"]
            remaining = len(items) - state["done"]
            eta = elapsed / state["session"] * remaining
            ms = f"{float(row['median_ms']):.1f} ms" if row["median_ms"] else "-"
            note = f" ({row['note']})" if row["note"] and row["status"] != "ok" else ""
            print(
                f"[{state['done']:>5}/{len(items)} | {100 * state['done'] // len(items):>2}% | elapsed {results.hms(elapsed)} | eta {results.hms(eta)}] "
                f"{item.label()} -> {ms} {row['status']}{note}",
                flush=True,
            )
        if a.summary_every and state["session"] % a.summary_every == 0:
            summary()

    print(
        f"running {len(todo)} items{f' with {jobs} concurrent jobs on cores {allowed[-jobs:]}' if jobs > 1 else f' on core {allowed[-1]} (single-thread variants)'}; send SIGUSR1 (kill -USR1 {os.getpid()}) for a summary"
    )
    try:
        with ThreadPoolExecutor(jobs) as pool:
            list(pool.map(work, todo))
    except KeyboardInterrupt:
        print("interrupted; finished items are in the CSV, run the same command to resume")
    with lock:
        latest = list({results.key_of(r): r for r in state["rows"]}.values())
    stat = Counter(r["status"] for r in latest)
    print(f"finished: {', '.join(f'{s} {c}' for s, c in sorted(stat.items()))}")
    report_path = csv_path.with_suffix(".md")
    report_path.write_text(bench_report.build([csv_path]))
    print(f"report (all problems with notes included): {report_path}")
    return None


if __name__ == "__main__":
    main()
