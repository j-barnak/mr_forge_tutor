#!/usr/bin/env bash
# Take Mr. Forge Fire off this Mac again (any macOS the app runs on): the app
# itself, from /Applications or your own Applications folder, and nothing else.
#   ./UninstallMacAll.sh
#   curl -fsSL https://raw.githubusercontent.com/j-barnak/mr_forge_tutor/main/UninstallMacAll.sh | bash
# Your study data, settings, Vim settings and API key stay; installing again
# picks them up. Running this twice, or with nothing installed, changes nothing
# and says so.
set -euo pipefail
[ "$(uname -s)" = Darwin ] || { echo "Could not uninstall: this script is for macOS; on Ubuntu use Uninstall2204.sh, Uninstall2404.sh or Uninstall2604.sh" >&2; exit 1; }
if pgrep -x mr_forge_fire >/dev/null 2>&1; then
  echo "Could not uninstall: Mr. Forge Fire is open. Quit it and run this again." >&2
  exit 1
fi
found=0
# FORGE_APP_DIR is for the tests; normally the two places apps live.
for dir in ${FORGE_APP_DIR:+"$FORGE_APP_DIR"} /Applications "$HOME/Applications"; do
  app="$dir/MrForgeFire.app"
  rm -rf "$app.new" "$app.old" 2>/dev/null || true
  [ -d "$app" ] || continue
  # Only a real copy of this app is removed.
  if [ ! -f "$app/Contents/MacOS/mr_forge_fire" ]; then echo "Left alone: $app does not look like Mr. Forge Fire."; continue; fi
  rm -rf "$app" 2>/dev/null || { printf 'Could not remove %s (try: sudo rm -rf "%s")\n' "$app" "$app" >&2; exit 1; }
  found=1
done
if [ $found = 1 ]; then echo "Mr. Forge Fire is uninstalled."; else echo "Mr. Forge Fire is not installed here; nothing to remove."; fi
echo "Your study data, settings and API key are as they were. Installing again picks them up."
