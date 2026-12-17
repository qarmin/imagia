"""The result CSV: append-only rows, resume keys and the status view."""

import csv
import threading
from collections import Counter, defaultdict
from collections.abc import Callable
from pathlib import Path

from . import known

ROOT = Path(__file__).resolve().parents[2]

COLUMNS = [
    "timestamp",
    "mode",
    "machine",
    "format",
    "file",
    "size",
    "operation",
    "group",
    "implementation",
    "kind",
    "version",
    "mt_capable",
    "threads_requested",
    "threads_effective",
    "cpu_wall_ratio",
    "iterations",
    "median_ms",
    "min_ms",
    "status",
    "output_bytes",
    "check",
    "note",
]
RETRY_STATUSES = {"error", "limit_hit", "timeout", "tool_missing"}


def key_of(row: dict) -> tuple:
    return (
        row["mode"],
        row["format"],
        row["file"],
        row["operation"],
        row["group"],
        row["implementation"],
        str(row["threads_requested"]),
        row["version"],
        row["machine"],
    )


def slot_of(row: dict) -> tuple:
    """The key without the version: a rerun replaces the rows of every older version."""
    key = key_of(row)
    return key[:7] + key[8:]


def read_rows(path: Path) -> list[dict]:
    """Rows of a CSV in file order; a later row of the same key replaces an earlier one."""
    path = Path(path)
    if not path.exists():
        return []
    with path.open(newline="") as f:
        rows = list(csv.DictReader(f))
    latest = {}
    for r in rows:
        latest[key_of(r)] = r
    return [r for r in map(known.reclassify, latest.values()) if r]


def rewrite(path: Path, rows: list[dict]) -> None:
    with Path(path).open("w", newline="") as f:
        w = csv.DictWriter(f, COLUMNS, extrasaction="ignore", lineterminator="\n")
        w.writeheader()
        w.writerows(rows)


class Writer:
    def __init__(self, path: Path) -> None:
        self.path = Path(path)
        self.lock = threading.Lock()
        self.path.parent.mkdir(parents=True, exist_ok=True)
        if not self.path.exists() or self.path.stat().st_size == 0:
            with self.path.open("w", newline="") as f:
                csv.writer(f, lineterminator="\n").writerow(COLUMNS)

    def append(self, row: dict) -> None:
        row = {
            k: v.replace(str(ROOT) + "/", "").replace(str(Path.home()), "~") if isinstance(v, str) else v
            for k, v in row.items()
        }
        with self.lock, self.path.open("a", newline="") as f:
            csv.DictWriter(f, COLUMNS, extrasaction="ignore", lineterminator="\n").writerow(row)
            f.flush()


def hms(seconds: float) -> str:
    seconds = int(max(0, seconds))
    return f"{seconds // 3600:02d}:{seconds % 3600 // 60:02d}:{seconds % 60:02d}"


def item_label(row: dict) -> str:
    return f"{row['format']} {row['file']} {row['operation']} {row['implementation']} [{row['group']}] {row['threads_requested']}t"


def print_status(plan_keys: list, rows: list[dict], out: Callable[[str], object] = print) -> None:
    """plan_keys: list of (key, format) in plan order; rows: result rows (latest per key)."""
    by_key = {key_of(r): r for r in rows}
    total = len(plan_keys)
    done = [(k, f) for k, f in plan_keys if k in by_key]
    finished_ok = [(k, f) for k, f in done if by_key[k]["status"] not in RETRY_STATUSES]
    out(
        f"planned {total}, in CSV {len(done)} ({100 * len(done) // max(total, 1)}%), remaining {total - len(done)}, to retry {len(done) - len(finished_ok)}"
    )
    stat = Counter(by_key[k]["status"] for k, _ in done)
    out("statuses: " + (", ".join(f"{s} {c}" for s, c in sorted(stat.items())) or "none"))
    per = defaultdict(Counter)
    for k, f in plan_keys:
        per[f]["planned"] += 1
        if k in by_key:
            per[f]["done"] += 1
            if by_key[k]["status"] in RETRY_STATUSES | {"mismatch"}:
                per[f]["problems"] += 1
    out(f"{'format':<16}{'planned':>8}{'done':>7}{'remaining':>10}{'problems':>9}")
    for f in sorted(per):
        c = per[f]
        out(f"{f:<16}{c['planned']:>8}{c['done']:>7}{c['planned'] - c['done']:>10}{c['problems']:>9}")
    bad = [
        by_key[k]
        for k, _ in done
        if by_key[k]["status"] in RETRY_STATUSES | {"mismatch"} and by_key[k]["status"] != "tool_missing"
    ]
    if bad:
        out("problems (first 15):")
        for r in bad[:15]:
            out(f"  {r['status']:<9} {item_label(r)}: {r['note'] or r['check']}")
    timed = [r for r in by_key.values() if r["median_ms"]]
    timed.sort(key=lambda r: -float(r["median_ms"]))
    if timed:
        out("slowest items:")
        for r in timed[:8]:
            out(f"  {float(r['median_ms']):>10.1f} ms  {item_label(r)}")
