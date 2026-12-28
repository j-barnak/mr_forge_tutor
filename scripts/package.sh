#!/usr/bin/env bash
# Build a self-contained bundle: the app, its editor (Neovim) and an installer.
# Result: dist/mr-forge-fire-linux-x86_64.tar.gz
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
NVIM_VERSION=${NVIM_VERSION:-v0.12.5}
OUT="$ROOT/dist/mr-forge-fire"

cargo build --release --manifest-path "$ROOT/Cargo.toml"
rm -rf "$OUT"; mkdir -p "$OUT"
cp "${CARGO_TARGET_DIR:-$ROOT/target}/release/mr_forge_fire" "$OUT/"
cp "$ROOT/scripts/install.sh" "$ROOT/scripts/uninstall.sh" "$OUT/"
cp "$ROOT/assets/fonts/"OFL-*.txt "$OUT/"

# Neovim's official Linux build, unpacked beside the app.
CACHE="$ROOT/dist/nvim-$NVIM_VERSION.tar.gz"
[ -f "$CACHE" ] || curl -fsSL -o "$CACHE" \
  "https://github.com/neovim/neovim/releases/download/$NVIM_VERSION/nvim-linux-x86_64.tar.gz"
mkdir -p "$OUT/nvim"
tar -xzf "$CACHE" -C "$OUT/nvim" --strip-components=1

tar -czf "$ROOT/dist/mr-forge-fire-linux-x86_64.tar.gz" -C "$ROOT/dist" mr-forge-fire
echo "$ROOT/dist/mr-forge-fire-linux-x86_64.tar.gz"
