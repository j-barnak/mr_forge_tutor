#!/usr/bin/env bash
# Install Mr. Forge Fire for this user. Run from the unpacked bundle.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
DEST="${XDG_DATA_HOME:-$HOME/.local/share}/mr-forge-fire-app"
BIN="$HOME/.local/bin"
APPS="${XDG_DATA_HOME:-$HOME/.local/share}/applications"

rm -rf "$DEST"; mkdir -p "$DEST" "$BIN" "$APPS"
cp -r "$HERE/mr_forge_fire" "$HERE/nvim" "$DEST/"
cat > "$BIN/mr-forge-fire" <<LAUNCH
#!/bin/sh
exec "$DEST/mr_forge_fire" "\$@"
LAUNCH
chmod +x "$BIN/mr-forge-fire"
cat > "$APPS/mr-forge-fire.desktop" <<ENTRY
[Desktop Entry]
Type=Application
Name=Mr. Forge Fire
Comment=Study by recall, with Vim
Exec=$DEST/mr_forge_fire
Terminal=false
Categories=Education;
ENTRY
echo "Installed. Open “Mr. Forge Fire” from your launcher, or run: mr-forge-fire"
