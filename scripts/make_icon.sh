#!/bin/bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CHROME="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
OUT="$ROOT/scripts/app-icon.png"
ICONS="$ROOT/src-tauri/icons"

if [ ! -x "$CHROME" ]; then
  echo "找不到 Chrome，可用 CHROME=/path/to/chrome 覆盖。" >&2
  exit 1
fi

"$CHROME" \
  --headless=new \
  --no-sandbox \
  --disable-gpu \
  --hide-scrollbars \
  --force-device-scale-factor=1 \
  --window-size=1024,1024 \
  --default-background-color=00000000 \
  --user-data-dir="${TMPDIR:-/tmp}/vibe-pet-icon-chrome" \
  --screenshot="$OUT" \
  "file://$ROOT/scripts/icon.html"

cd "$ROOT"
./node_modules/.bin/tauri icon "$OUT" -o "$ICONS"
rm -rf "$ICONS/android" "$ICONS/ios"
echo "已生成应用图标: $ICONS"
