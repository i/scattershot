#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
if [ "$(uname -s)" != Darwin ]; then
    echo 'README demos need macOS Vision OCR and Metal.' >&2
    exit 1
fi
python3 - <<'PY'
from PIL import features

if not features.check("webp_anim"):
    raise SystemExit("README demos need Pillow with animated WebP support.")
PY

mkdir -p target
frames=$(mktemp -d "$PWD/target/readme-assets.XXXXXX")
trap 'rm -rf "$frames"' EXIT
export SCATTERSHOT_README_FRAMES="$frames"
python3 tools/readme-assets.py prepare "$frames" "$PWD"

set -- cargo test --release -p scattershot --features egui_kittest/wgpu readme_assets -- --ignored --test-threads=1
lock=/tmp/scattershot-agent-cargo.lock
if command -v flock >/dev/null 2>&1; then
    flock "$lock" "$@"
else
    # macOS does not ship the flock command; use the same advisory lock.
    python3 - "$lock" "$@" <<'PY'
import fcntl
import subprocess
import sys

with open(sys.argv[1], "a") as lock:
    fcntl.flock(lock, fcntl.LOCK_EX)
    raise SystemExit(subprocess.call(sys.argv[2:]))
PY
fi
python3 tools/readme-assets.py assemble "$frames" "$PWD"
