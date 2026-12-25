#!/bin/bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CHROME="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"

if [ ! -x "$CHROME" ]; then
  echo "找不到 Chrome，可用 CHROME=/path/to/chrome 覆盖。" >&2
  exit 1
fi

mkdir -p "$ROOT/docs"
"$CHROME" \
  --headless=new \
  --no-sandbox \
  --disable-gpu \
  --hide-scrollbars \
  --force-device-scale-factor=1 \
  --window-size=1280,1030 \
  --user-data-dir="${TMPDIR:-/tmp}/vibe-pet-builtins-preview" \
  --virtual-time-budget=800 \
  --screenshot="$ROOT/docs/builtin-pets.png" \
  "file://$ROOT/scripts/builtin-pets.html"

echo "已生成内置形象预览: $ROOT/docs/builtin-pets.png"
