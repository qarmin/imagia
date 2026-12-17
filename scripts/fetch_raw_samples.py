#!/usr/bin/env python3
"""Downloads camera raw samples from raw.pixls.us (CC0, https://raw.pixls.us/) into tmp/raw_samples/<ext>/.

Usage: scripts/fetch_raw_samples.py [--ext dng] [--max-bytes 16000000] [--per-model 1] [--limit 40] [--make Apple ...] [--model regex]
       scripts/fetch_raw_samples.py --url https://raw.pixls.us/data/<make>/<model>/<file> ...
       scripts/fetch_raw_samples.py --url $(sed -n 's/^- https/https/p' docs/results/RAW_UNSUPPORTED_SAMPLES.md)

The files are test inputs for the clean-room raw decoder (`src/codecs/raw_own/`) and never committed.
"""

import argparse
import re
import sys
import urllib.parse
import urllib.request
from collections.abc import Iterator
from pathlib import Path

BASE = "https://raw.pixls.us/data/"
ROW = re.compile(r'<a href="([^"?/][^"]*)">[^<]*</a></td><td[^>]*>[^<]*</td><td[^>]*>\s*([\d.]+[KMG]?|-)\s*</td>')
UNITS = {"": 1, "K": 1 << 10, "M": 1 << 20, "G": 1 << 30}


def listing(url: str) -> Iterator[tuple[str, int]]:
    with urllib.request.urlopen(url, timeout=60) as response:
        page = response.read().decode("utf-8", "replace")
    for name, size in ROW.findall(page):
        number = re.match(r"([\d.]+)([KMG]?)", size)
        yield name, int(float(number.group(1)) * UNITS[number.group(2)]) if number else 0


def local_name(make: str, model: str, name: str) -> str:
    return re.sub(r"[^A-Za-z0-9._-]+", "_", f"{make}_{model}") + "__" + re.sub(r"[^A-Za-z0-9._-]+", "_", name)


def fetch_urls(urls: list[str], out_root: Path) -> None:
    for url in urls:
        make, model, name = (urllib.parse.unquote(p) for p in url.removeprefix(BASE).split("/"))
        out = out_root / name.rsplit(".", 1)[1].lower()
        out.mkdir(parents=True, exist_ok=True)
        target = out / local_name(make, model, name)
        if not target.exists():
            print(target, flush=True)
            urllib.request.urlretrieve(url, target)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--ext", default="dng")
    parser.add_argument("--max-bytes", type=int, default=16_000_000)
    parser.add_argument("--per-model", type=int, default=1)
    parser.add_argument("--limit", type=int, default=40)
    parser.add_argument("--make", nargs="*", help="only these makes (default: all)")
    parser.add_argument("--model", help="regular expression the model folder name must match")
    parser.add_argument("--out", default="tmp/raw_samples")
    parser.add_argument("--url", nargs="*", help="download exactly these raw.pixls.us files")
    args = parser.parse_args()
    if args.url:
        fetch_urls(args.url, Path(args.out))
        return
    out = Path(args.out) / args.ext
    out.mkdir(parents=True, exist_ok=True)
    wanted = args.ext.lower()
    makes = args.make or [
        urllib.parse.unquote(n.rstrip("/")) for n, _ in listing(BASE) if n.endswith("/") and not n.startswith("/")
    ]
    done = 0
    for make in makes:
        for model, _ in listing(BASE + urllib.parse.quote(make) + "/"):
            if not model.endswith("/") or model.startswith("/"):
                continue
            if args.model and not re.search(args.model, urllib.parse.unquote(model), re.IGNORECASE):
                continue
            url = BASE + urllib.parse.quote(make) + "/" + model
            files = [(n, s) for n, s in listing(url) if n.lower().endswith("." + wanted) and 0 < s <= args.max_bytes]
            for name, size in sorted(files, key=lambda f: f[1])[: args.per_model]:
                target = out / local_name(make, urllib.parse.unquote(model.rstrip("/")), urllib.parse.unquote(name))
                if not target.exists():
                    print(f"{target.name} ({size} bytes)", flush=True)
                    urllib.request.urlretrieve(url + name, target)
                done += 1
                if done >= args.limit:
                    return
    print(f"{done} files in {out}", file=sys.stderr)


if __name__ == "__main__":
    main()
