#!/usr/bin/env bash
# Take Mr. Forge Fire off this computer: what install.sh put there, and nothing
# else. Study data, settings and the API key stay; installing again picks them up.
set -euo pipefail
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
DEST="$DATA_HOME/mr-forge-fire-app"
BIN="$HOME/.local/bin"
ENTRY="$DATA_HOME/applications/mr_forge_fire.desktop"
ICON="$DATA_HOME/icons/hicolor/scalable/apps/mr_forge_fire.svg"
main() {
  local found=0 target
  if pgrep -u "$(id -u)" -f "^$DEST/mr_forge_fire" >/dev/null 2>&1; then
    echo "Could not uninstall: Mr. Forge Fire is open. Close it and run this again." >&2
    exit 1
  fi
  if [ -f "$ENTRY" ]; then
    target=$(grep -m1 '^Exec=' "$ENTRY" | cut -d= -f2- | sed -e 's/^"\([^"]*\)".*/\1/' -e 's/ .*//')
    case "$target" in
      "$DEST"/*) rm -f "$ENTRY" "$ICON"; found=1 ;;
      *) if [ -x "$target" ]; then echo "Left alone: the launcher entry, which starts another copy ($target)."
         else rm -f "$ENTRY" "$ICON"; found=1; fi ;;
    esac
  fi
  if [ -f "$BIN/mr-forge-fire" ]; then
    if grep -q "mr-forge-fire-app/mr_forge_fire" "$BIN/mr-forge-fire" 2>/dev/null; then rm -f "$BIN/mr-forge-fire"; found=1
    else echo "Left alone: $BIN/mr-forge-fire, which the installer did not write."; fi
  fi
  for d in "$DEST" "$DEST.new" "$DEST.old"; do
    if [ -e "$d" ]; then rm -rf "$d"; found=1; fi
  done
  # A copy installed another way (cargo) stays, and gets the launcher back if it can start here.
  local other="${CARGO_HOME:-$HOME/.cargo}/bin/mr_forge_fire"
  if [ -x "$other" ]; then
    if [ ! -f "$ENTRY" ] && "$other" --version >/dev/null 2>&1 && "$other" install-launcher >/dev/null 2>&1; then
      echo "Left alone: the copy installed with cargo ($other). Your launcher opens that one now."
    else
      echo "Left alone: the copy installed with cargo ($other). 'cargo uninstall mr_forge_fire' removes it."
    fi
  fi
  if command -v update-desktop-database >/dev/null; then update-desktop-database "$DATA_HOME/applications" >/dev/null 2>&1 || true; fi
  if [ $found = 1 ]; then echo "Mr. Forge Fire is uninstalled."; else echo "Mr. Forge Fire is not installed here; nothing to remove."; fi
  echo "Your study data, settings and API key are as they were. Installing again picks them up."
}
# Read whole before it runs: it may be removing the folder it sits in.
main "$@"; exit 0
