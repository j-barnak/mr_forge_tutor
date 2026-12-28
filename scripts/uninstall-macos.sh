#!/usr/bin/env bash
# Take Mr. Forge Fire off this Mac: the app itself, wherever it was put
# (/Applications or ~/Applications). Study data, settings and the API key stay;
# putting the app back picks them up.
#   scripts/uninstall-macos.sh
#   /Applications/MrForgeFire.app/Contents/Resources/uninstall.sh
set -euo pipefail
main() {
  local found=0 app
  if pgrep -x mr_forge_fire >/dev/null 2>&1; then
    echo "Could not uninstall: Mr. Forge Fire is open. Quit it and run this again." >&2
    exit 1
  fi
  # FORGE_APP_DIRS is for the tests; normally the two places apps live.
  IFS=: read -r -a dirs <<< "${FORGE_APP_DIRS:-/Applications:$HOME/Applications}"
  for dir in "${dirs[@]}"; do
    app="$dir/MrForgeFire.app"
    [ -d "$app" ] || continue
    # Only a real copy of this app is removed.
    if [ ! -f "$app/Contents/MacOS/mr_forge_fire" ]; then
      echo "Left alone: $app does not look like Mr. Forge Fire."
      continue
    fi
    if rm -rf "$app" 2>/dev/null; then found=1
    else echo "Could not remove $app (try: sudo rm -rf \"$app\")" >&2; exit 1; fi
  done
  if [ $found = 1 ]; then echo "Mr. Forge Fire is uninstalled."; else echo "Mr. Forge Fire is not installed here; nothing to remove."; fi
  echo "Your study data, settings and API key are as they were. Putting the app back picks them up."
}
# Read whole before it runs: it may be removing the app it sits in.
main "$@"; exit 0
