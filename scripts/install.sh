#!/usr/bin/env bash
# Install Mr. Forge Fire for this user. Run from the unpacked bundle.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
DEST="${XDG_DATA_HOME:-$HOME/.local/share}/mr-forge-fire-app"
BIN="$HOME/.local/bin"
APPS="${XDG_DATA_HOME:-$HOME/.local/share}/applications"

rm -rf "$DEST"; mkdir -p "$DEST" "$BIN" "$APPS"
cp -r "$HERE/mr_forge_fire" "$HERE/nvim" "$DEST/"
# Kept with the app, so it can be taken off again without the bundle.
[ -f "$HERE/uninstall.sh" ] && cp "$HERE/uninstall.sh" "$DEST/"
cat > "$BIN/mr-forge-fire" <<LAUNCH
#!/bin/sh
exec "$DEST/mr_forge_fire" "\$@"
LAUNCH
chmod +x "$BIN/mr-forge-fire"
# The launcher entry and icon are written by the app itself.
rm -f "$APPS/mr-forge-fire.desktop"
"$DEST/mr_forge_fire" install-launcher
echo "Installed. Open “Mr. Forge Fire” from your launcher, or run: mr-forge-fire"
echo "To take it off again: $DEST/uninstall.sh"
