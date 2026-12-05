#!/usr/bin/env python3
"""Benchmark runner: `bench_run.py run <slow|fast|ultrafast> [filters]` and `bench_run.py status <mode> [filters]`; see doc/benchmarks.md."""
import argparse
import os
import queue
import signal
import socket
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from benchlib import execute, plan, results  # noqa: E402
from benchlib.impls import ROOT  # noqa: E402

MODES = {
    # warm-up runs, measured iterations, per-item limit in seconds
    "slow": dict(warmup=1, iters=5, limit_s=20.0),
    "fast": dict(warmup=0, iters=1, limit_s=20.0),
    "ultrafast": dict(warmup=0, iters=1, limit_s=10.0),
}


def split(value):
    return [v for v in value.split(",") if v] if value else None


def parse():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("command", choices=["run", "status"])
    ap.add_argument("mode", choices=list(MODES))
    ap.add_argument("--format", help="comma separated formats (corpus folder names, e.g. jpeg,png)")
    ap.add_argument("--file", help="comma separated substrings of the file path")
    ap.add_argument("--impl", help="comma separated substrings of the implementation name")
    ap.add_argument("--op", choices=["decode", "encode"])
    ap.add_argument("--smoke", action="store_true", help="2 images per format; results go to tmp/test_out/bench_smoke instead of benchmark-results")
    ap.add_argument("--csv", help="result file (default benchmark-results/<mode>.csv)")
    ap.add_argument("--rerun", choices=["all", "failed"], help="all: ignore the CSV; failed: redo error, limit_hit, timeout and tool_missing rows")
    ap.add_argument("--limit", type=float, help="per item time limit in seconds (default depends on the mode)")
    ap.add_argument("--hard-cap", type=float, default=120.0, help="seconds after which a process is killed (default 120)")
    ap.add_argument("--iters", type=int, help="measured iterations (default depends on the mode)")
    ap.add_argument("--jobs", type=int, default=6, help="ultrafast: concurrent single-threaded jobs (default 6)")
    ap.add_argument("--summary-every", type=int, default=50, help="print the summary every N items (SIGUSR1 prints it at any time)")
    ap.add_argument("--dry-run", action="store_true", help="only count the planned items")
    return ap.parse_args()


def main():
    a = parse()
    ncpu = os.cpu_count() or 1
    machine = f"{socket.gethostname()}/{ncpu}c"
    cfg = execute.Config(mode=a.mode, hard_cap_s=a.hard_cap, ncpu=ncpu, machine=machine, **MODES[a.mode])
    if a.limit:
        cfg.limit_s = a.limit
    if a.iters:
        cfg.iters = a.iters
    csv_path = Path(a.csv) if a.csv else (plan.TMP / "test_out" / "bench_smoke" if a.smoke else ROOT / "benchmark-results") / f"{a.mode}.csv"
    items = plan.build_plan(a.mode, ncpu, split(a.format), split(a.file), split(a.impl), a.op, a.smoke)
    keys = [(results.key_of(execute.base_row(cfg, it, None)), it.format) for it in items]
    rows = results.read_rows(csv_path)
    print(f"{a.mode}: {len(items)} planned items, {len(rows)} rows in {csv_path} (machine {machine})")
    if a.command == "status":
        results.print_status(keys, rows)
        return
    by_key = {results.key_of(r): r for r in rows}

    def pending(k):
        if a.rerun == "all" or k not in by_key:
            return True
        return a.rerun == "failed" and by_key[k]["status"] in results.RETRY_STATUSES

    todo = [(it, k) for it, (k, _) in zip(items, keys) if pending(k)]
    already = len(items) - len(todo)
    if a.dry_run or not todo:
        print(f"{len(todo)} items to run" if todo else "nothing to do, every item is in the CSV (use --rerun failed or --rerun all)")
        return
    if not execute.BIN.exists():
        sys.exit(f"{execute.BIN} is missing: cargo build --release -p imgalifier-bench --bin bench_item")
    writer = results.Writer(csv_path)
    allowed = sorted(os.sched_getaffinity(0))
    jobs = max(1, min(a.jobs, len(allowed))) if a.mode == "ultrafast" else 1
    state = {"done": already, "session": 0, "start": time.time(), "rows": list(rows)}
    lock = threading.Lock()
    slots = queue.Queue()
    for s in range(jobs):
        slots.put(s)

    def summary():
        with lock:
            latest = {results.key_of(r): r for r in state["rows"]}
            print("---- summary ----")
            results.print_status(keys, list(latest.values()))
            print("-----------------")

    signal.signal(signal.SIGUSR1, lambda *_: summary())

    def work(entry):
        item, _ = entry
        slot = slots.get()
        try:
            try:
                row = execute.run_item(cfg, item, allowed[-1 - slot], slot)
            except Exception as e:  # a harness bug must not stop the run
                row = execute.base_row(cfg, item, None)
                row.update(status="error", note=f"harness: {type(e).__name__}: {e}"[:200])
            report(row, item)
        finally:
            slots.put(slot)

    def report(row, item):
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
            print(f"[{state['done']:>5}/{len(items)} | {100 * state['done'] // len(items):>2}% | elapsed {results.hms(elapsed)} | eta {results.hms(eta)}] "
                  f"{item.label()} -> {ms} {row['status']}{note}", flush=True)
        if a.summary_every and state["session"] % a.summary_every == 0:
            summary()

    print(f"running {len(todo)} items{f' with {jobs} concurrent jobs on cores {allowed[-jobs:]}' if jobs > 1 else f' on core {allowed[-1]} (single-thread variants)'}; send SIGUSR1 (kill -USR1 {os.getpid()}) for a summary")
    try:
        with ThreadPoolExecutor(jobs) as pool:
            list(pool.map(work, todo))
    except KeyboardInterrupt:
        print("interrupted; finished items are in the CSV, run the same command to resume")
    summary()


if __name__ == "__main__":
    main()
