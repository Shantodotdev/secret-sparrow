#!/bin/sh
# Builds sspd and ssp and names them the way Tauri expects for bundling.
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
cd "$root"
triple=$(rustc -vV | sed -n 's/^host: //p')

cargo build --locked --release -p sspd -p ssp

out=desktop/src-tauri/binaries
mkdir -p "$out"
target=${CARGO_TARGET_DIR:-target}
for name in sspd ssp; do
  install -m 755 "$target/release/$name" "$out/$name-$triple"
done
