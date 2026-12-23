#!/bin/sh
# Makes every icon again: the app's from desktop/icons/icon.svg, the tray's from the two
# tray drawings. Needs `bun install` and rsvg-convert (package librsvg2-bin).
set -eu

cd "$(dirname -- "$0")/.."
command -v rsvg-convert >/dev/null || { echo "rsvg-convert is missing" >&2; exit 1; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
bunx --bun tauri icon icons/icon.svg --output "$work"
for file in 32x32.png 128x128.png 128x128@2x.png icon.png; do
  cp "$work/$file" "src-tauri/icons/$file"
done

for state in open locked; do
  rsvg-convert --width 64 --height 64 "icons/tray-$state.svg" \
    --output "src-tauri/icons/tray-$state.png"
done
