#!/usr/bin/env python3
"""Downloads camera raw samples from raw.pixls.us (CC0, https://raw.pixls.us/) into tmp/raw_samples/<ext>/.

Usage: scripts/fetch_raw_samples.py [--ext dng] [--max-bytes 16000000] [--per-model 1] [--limit 40] [--make Apple ...] [--model regex]

The files are test inputs for the clean-room raw decoder (`src/codecs/raw_own/`) and never committed.
"""
import argparse
import re
import sys
import urllib.parse
import urllib.request
from pathlib import Path

BASE = "https://raw.pixls.us/data/"
ROW = re.compile(r'<a href="([^"?/][^"]*)">[^<]*</a></td><td[^>]*>[^<]*</td><td[^>]*>\s*([\d.]+[KMG]?|-)\s*</td>')
UNITS = {"": 1, "K": 1 << 10, "M": 1 << 20, "G": 1 << 30}


def listing(url):
    with urllib.request.urlopen(url, timeout=60) as response:
        page = response.read().decode("utf-8", "replace")
    for name, size in ROW.findall(page):
        number = re.match(r"([\d.]+)([KMG]?)", size)
        yield name, int(float(number.group(1)) * UNITS[number.group(2)]) if number else 0


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--ext", default="dng")
    parser.add_argument("--max-bytes", type=int, default=16_000_000)
    parser.add_argument("--per-model", type=int, default=1)
    parser.add_argument("--limit", type=int, default=40)
    parser.add_argument("--make", nargs="*", help="only these makes (default: all)")
    parser.add_argument("--model", help="regular expression the model folder name must match")
    parser.add_argument("--out", default="tmp/raw_samples")
    args = parser.parse_args()
    out = Path(args.out) / args.ext
    out.mkdir(parents=True, exist_ok=True)
    wanted = args.ext.lower()
    makes = args.make or [urllib.parse.unquote(n.rstrip("/")) for n, _ in listing(BASE) if n.endswith("/") and not n.startswith("/")]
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
                target = out / (re.sub(r"[^A-Za-z0-9._-]+", "_", f"{make}_{urllib.parse.unquote(model.rstrip('/'))}") + "__" + re.sub(r"[^A-Za-z0-9._-]+", "_", urllib.parse.unquote(name)))
                if not target.exists():
                    print(f"{target.name} ({size} bytes)", flush=True)
                    urllib.request.urlretrieve(url + name, target)
                done += 1
                if done >= args.limit:
                    return
    print(f"{done} files in {out}", file=sys.stderr)


if __name__ == "__main__":
    main()
