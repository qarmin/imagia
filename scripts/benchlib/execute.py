"""Running one item: in-process Rust implementations through bench_item, external tools as child processes."""

import contextlib
import json
import os
import signal
import subprocess
import tempfile
import threading
import time
from dataclasses import dataclass
from datetime import datetime

from . import known
from .impls import DECODE_REF, ROOT, version_of
from .plan import TMP, Item, size_of

BIN = ROOT / "target" / "release" / "bench_item"
WORK = TMP / "test_out" / "bench_work"
SINGLE_THREAD_ENV = {"RAYON_NUM_THREADS": "1", "OMP_NUM_THREADS": "1", "MAGICK_THREAD_LIMIT": "1"}


@dataclass
class Config:
    mode: str
    warmup: int
    iters: int
    limit_s: float
    hard_cap_s: float
    ncpu: int
    machine: str


def run_proc(argv: list[str], env_extra: dict[str, str], core: int | None, hard_cap_s: float) -> tuple:
    """(wall seconds, cpu seconds, exit code, stdout, stderr, timed out); the whole process group dies at the cap."""
    full = (["taskset", "-c", str(core)] if core is not None else []) + argv
    env = {**os.environ, **env_extra}
    timed_out = []
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        start = time.perf_counter()
        proc = subprocess.Popen(full, stdout=out, stderr=err, env=env, start_new_session=True)

        def kill() -> None:
            timed_out.append(True)
            with contextlib.suppress(ProcessLookupError):
                os.killpg(proc.pid, signal.SIGKILL)

        timer = threading.Timer(hard_cap_s, kill)
        timer.start()
        _, status, usage = os.wait4(proc.pid, 0)
        wall = time.perf_counter() - start
        timer.cancel()
        proc.returncode = os.waitstatus_to_exitcode(status)
        with contextlib.suppress(ProcessLookupError, PermissionError):
            os.killpg(proc.pid, signal.SIGKILL)
        out.seek(0)
        err.seek(0)
        return (
            wall,
            usage.ru_utime + usage.ru_stime,
            proc.returncode,
            out.read().decode(errors="replace"),
            err.read().decode(errors="replace"),
            bool(timed_out),
        )


def last_line(text: str) -> str:
    lines = [line.strip() for line in text.splitlines() if line.strip() and not line.startswith("> ")]
    errors = [line for line in lines if "error" in line.lower()]
    return (errors or lines or [""])[-1][:200]


def base_row(cfg: Config, item: Item) -> dict:
    impl = item.impl
    return {
        "timestamp": datetime.now().astimezone().isoformat(timespec="seconds"),
        "mode": cfg.mode,
        "machine": cfg.machine,
        "format": item.format,
        "file": item.file,
        "size": size_of(item.file),
        "operation": impl.op,
        "group": impl.group,
        "implementation": impl.name,
        "kind": impl.kind_for(item.format),
        "version": version_of(impl),
        "mt_capable": impl.mt,
        "threads_requested": item.threads,
        "threads_effective": "",
        "cpu_wall_ratio": "",
        "iterations": "",
        "median_ms": "",
        "min_ms": "",
        "status": "",
        "output_bytes": "",
        "check": "",
        "note": "",
    }


def finish_ratio(row: dict, wall: float, cpu: float) -> None:
    if wall > 0:
        ratio = cpu / wall
        row["cpu_wall_ratio"] = f"{ratio:.2f}"
        row["threads_effective"] = max(1, round(ratio))


def decode_ref(fmt: str) -> str:
    return DECODE_REF.get(fmt, "imagia")


def pnm_source(rel: str) -> str:
    """Binary PNM of an encode source for tools that cannot read PNG."""
    cache = WORK / "pnm"
    cache.mkdir(parents=True, exist_ok=True)
    out = cache / (rel.replace("/", "_") + ".pnm")
    if not out.exists():
        # jobs run concurrently: a half written cache file must never be visible
        partial = out.with_name(f"{out.name}.{os.getpid()}.{threading.get_ident()}")
        subprocess.run([str(BIN), "to-pnm", str(TMP / rel), str(partial)], check=True, capture_output=True)
        os.replace(partial, out)
    with out.open("rb") as f:
        suffix = ".pgm" if f.read(2) == b"P5" else ".ppm"
    named = out.with_suffix(suffix)
    with contextlib.suppress(FileExistsError):
        named.symlink_to(out)
    return str(named)


def run_rust(cfg: Config, item: Item, core: int | None) -> dict:
    row = base_row(cfg, item)
    impl, t = item.impl, item.threads
    src = str(TMP / item.file)
    args = [
        str(BIN),
        impl.op.split("-")[0],
        impl.rust_id,
        src,
        "--threads",
        str(t),
        "--warmup",
        str(cfg.warmup),
        "--iters",
        str(cfg.iters),
        "--limit-ms",
        str(cfg.limit_s * 1000),
    ]
    args += ["--ref", decode_ref(item.format)] if impl.op == "decode" else ["--fmt", impl.rust_fmt]
    env = SINGLE_THREAD_ENV if t == 1 else {}
    wall, cpu, rc, out, err, timed_out = run_proc(args, env, core if t == 1 else None, cfg.hard_cap_s)
    finish_ratio(row, wall, cpu)
    if timed_out:
        row.update(status="timeout", note=f"killed after {cfg.hard_cap_s:.0f} s hard cap")
        return row
    try:
        data = json.loads(out.strip().splitlines()[-1])
    except (ValueError, IndexError):
        row.update(status="error", note=f"exit {rc}: {last_line(err) or 'no output'}")
        return row
    row["status"] = data.get("status", "error")
    for src_key, col in [
        ("iterations", "iterations"),
        ("median_ms", "median_ms"),
        ("min_ms", "min_ms"),
        ("output_bytes", "output_bytes"),
        ("check", "check"),
        ("note", "note"),
    ]:
        if src_key in data:
            v = data[src_key]
            row[col] = f"{v:.2f}" if isinstance(v, float) else v
    if not row["size"] and "width" in data:
        row["size"] = f"{data['width']}x{data['height']}"
    return row


def run_tool(cfg: Config, item: Item, core: int | None, slot: int) -> dict:
    row = base_row(cfg, item)
    impl, t = item.impl, item.threads
    workdir = WORK / f"slot{slot}"
    workdir.mkdir(parents=True, exist_ok=True)
    out = workdir / f"out.{impl.out_ext}"
    src = str(TMP / item.file)
    ctx = {"pnm": pnm_source(item.file)} if impl.op != "decode" else {}
    argv, env = impl.build(src, str(out), t, ctx)
    alt = impl.alt_ext.split(",")[::-1] if impl.alt_ext else []
    env = {**(SINGLE_THREAD_ENV if t == 1 else {}), **env}
    pin = core if t == 1 else None
    start = time.perf_counter()
    times, wall_sum, cpu_sum, limit_hit = [], 0.0, 0.0, False
    for i in range(cfg.warmup + cfg.iters):
        for stale in workdir.glob("out*"):
            stale.unlink()
        wall, cpu, rc, _, err, timed_out = run_proc(argv, env, pin, cfg.hard_cap_s)
        wall_sum += wall
        cpu_sum += cpu
        if timed_out:
            row.update(status="timeout", note=f"killed after {cfg.hard_cap_s:.0f} s hard cap")
            finish_ratio(row, wall_sum, cpu_sum)
            return row
        while rc != 0 and alt:
            out = workdir / f"out.{alt.pop()}"
            argv, env2 = impl.build(src, str(out), t, ctx)
            wall, cpu, rc, _, err, timed_out = run_proc(argv, env2 if not env else {**env, **env2}, pin, cfg.hard_cap_s)
            wall_sum += wall
            cpu_sum += cpu
        if rc != 0:
            row.update(status="error", note=f"exit {rc}: {last_line(err) or 'no message'}")
            finish_ratio(row, wall_sum, cpu_sum)
            return row
        measured = i >= cfg.warmup
        if measured:
            times.append(wall * 1000)
        elapsed = time.perf_counter() - start
        if elapsed > cfg.limit_s and (i + 1 < cfg.warmup + cfg.iters):
            if not measured:
                times.append(wall * 1000)
            limit_hit = True
            break
    times.sort()
    finish_ratio(row, wall_sum, cpu_sum)
    row.update(
        iterations=len(times),
        median_ms=f"{times[len(times) // 2]:.2f}",
        min_ms=f"{times[0]:.2f}",
        status="limit_hit" if limit_hit else "ok",
        note=f"limit hit, {len(times)} iteration(s)" if limit_hit else "",
    )
    produced = next(iter(sorted(workdir.glob("out*"))), None)
    if impl.op != "decode" and produced:
        row["output_bytes"] = produced.stat().st_size
    check_argv = None
    if produced and impl.op == "decode":
        check_argv = [str(BIN), "check", decode_ref(item.format), src, str(produced)]
    elif produced:
        check_argv = [str(BIN), "check-enc", src, str(produced)]
    if check_argv:
        _, _, _, cout, cerr, _ = run_proc(check_argv, {}, None, 120)
        try:
            data = json.loads(cout.strip().splitlines()[-1])
            row["check"] = data.get("check", data.get("note", ""))
            if data["status"] == "mismatch" and row["status"] == "ok":
                row["status"] = "mismatch"
        except (ValueError, IndexError, KeyError):
            row["check"] = "check failed: " + last_line(cerr)
    else:
        row["check"] = "no output file"
    return row


def run_item(cfg: Config, item: Item, core: int | None, slot: int) -> dict:
    if not item.impl.available():
        row = base_row(cfg, item)
        row.update(
            status="tool_missing", note=f"tool missing: {item.impl.tool}", threads_requested=1, version="tool missing"
        )
        return row
    row = run_rust(cfg, item, core) if item.impl.rust_id else run_tool(cfg, item, core, slot)
    return known.reclassify(row)
