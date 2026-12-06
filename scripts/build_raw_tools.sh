#!/usr/bin/env bash
# Builds the LibRaw reference dump tool into tmp/tools/bin/ (needs libraw-dev).
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p tmp/tools/bin
cc -O2 -o tmp/tools/bin/libraw_dump scripts/libraw_dump.c $(pkg-config --cflags --libs libraw)
echo "built tmp/tools/bin/libraw_dump"
