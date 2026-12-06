#!/usr/bin/env bash
# Reference tools of the benchmark system that are not packaged: oxipng (cargo, into tmp/tools/bin) and libjpeg-turbo 3 (decodes lossless JPEG, into tmp/tools/ljt).
set -euo pipefail
cd "$(dirname "$0")/.."
cargo install oxipng --locked --root tmp/tools
[ -x tmp/tools/ljt/bin/djpeg ] || bash scripts/build_libjpeg_turbo.sh
