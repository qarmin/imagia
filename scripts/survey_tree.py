#!/usr/bin/env python3
"""Decodes every image file below the given roots with examples/survey (deduplicated by content) and writes a TSV report.

Usage: python3 -I scripts/survey_tree.py OUT.tsv ROOT [ROOT...]
Build first: cargo build --release --example survey --features all
"""

import hashlib
import os
import queue
import subprocess
import sys
import threading
from pathlib import Path

EXT = set(
    [
        "png",
        "jpg",
        "jpeg",
        "webp",
        "gif",
        "bmp",
        "tif",
        "tiff",
        "jxl",
        "jp2",
        "j2k",
        "jpf",
        "exr",
        "qoi",
        "ico",
        "avif",
        "heic",
        "heif",
        "pnm",
        "ppm",
        "pgm",
        "pbm",
        "pam",
        "tga",
        "sun",
        "ras",
        "pix",
        "xpm",
        "hdr",
        "jls",
        "dds",
        "psd",
    ]
)
SKIP_DIRS = {"target", "node_modules", ".git"}
MAX_SIZE = 64 << 20
TIMEOUT = 60
WORKERS = 16
BIN = Path(__file__).resolve().parent.parent / "target/release/examples/survey"


def collect(roots):
    seen = {}
    for root in roots:
        for dirpath, dirs, files in os.walk(root):
            dirs[:] = [d for d in dirs if d not in SKIP_DIRS]
            for name in files:
                if name.rsplit(".", 1)[-1].lower() not in EXT:
                    continue
                path = os.path.join(dirpath, name)
                try:
                    if os.path.getsize(path) > MAX_SIZE:
                        continue
                    digest = hashlib.sha1(Path(path).read_bytes()).digest()
                except OSError:
                    continue
                seen.setdefault(digest, path)
    return sorted(seen.values())


def spawn():
    return subprocess.Popen([str(BIN)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)


def worker(jobs, results):
    proc = spawn()
    lines = queue.Queue()

    def pump(p):
        for line in p.stdout:
            lines.put(line.rstrip("\n"))
        lines.put(None)

    threading.Thread(target=pump, args=(proc,), daemon=True).start()
    while True:
        try:
            path = jobs.get_nowait()
        except queue.Empty:
            break
        try:
            proc.stdin.write(path + "\n")
            proc.stdin.flush()
            line = lines.get(timeout=TIMEOUT)
            results.append(line if line is not None else f"{path}\tCRASH")
        except queue.Empty:
            results.append(f"{path}\tTIMEOUT")
            line = None
        except BrokenPipeError:
            results.append(f"{path}\tCRASH")
            line = None
        if line is None:
            proc.kill()
            proc.wait()
            proc = spawn()
            lines = queue.Queue()
            threading.Thread(target=pump, args=(proc,), daemon=True).start()
    proc.stdin.close()


def main():
    out, roots = sys.argv[1], sys.argv[2:]
    files = collect(roots)
    print(f"{len(files)} unique files", file=sys.stderr)
    jobs = queue.Queue()
    for f in files:
        jobs.put(f)
    results = []
    threads = [threading.Thread(target=worker, args=(jobs, results)) for _ in range(WORKERS)]
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    Path(out).write_text("\n".join(sorted(results)) + "\n")
    kinds = {}
    for r in results:
        k = r.split("\t")[1] if "\t" in r else "?"
        kinds[k] = kinds.get(k, 0) + 1
    print(kinds, file=sys.stderr)


main()
