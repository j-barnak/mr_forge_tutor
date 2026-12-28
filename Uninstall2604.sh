#!/usr/bin/env bash
# Take Mr. Forge Fire off Ubuntu 26.04 again: the app, its editor, the command and the
# launcher entry that Install2604.sh put there, and nothing else.
#   ./Uninstall2604.sh
#   wget -qO- https://raw.githubusercontent.com/j-barnak/mr_forge_tutor/main/Uninstall2604.sh | bash
# Your study data, settings, Vim settings and API key stay; installing again
# picks them up. A copy installed with cargo stays too. Running this twice, or
# with nothing installed, changes nothing and says so.
set -euo pipefail
REPO=j-barnak/mr_forge_tutor
here=$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" 2>/dev/null && pwd) || here=
app="${XDG_DATA_HOME:-$HOME/.local/share}/mr-forge-fire-app"
# The uninstaller beside this script, else the one kept with the app, else the published one.
if [ -n "$here" ] && [ -f "$here/Ubuntu2204_Install.sh" ]; then exec bash "$here/Ubuntu2204_Install.sh" --uninstall; fi
if [ -f "$app/uninstall.sh" ]; then
  # Copied out first: it removes the folder it sits in.
  work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
  cp "$app/uninstall.sh" "$work/uninstall.sh"; bash "$work/uninstall.sh"; exit $?
fi
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
url="https://raw.githubusercontent.com/$REPO/main/Ubuntu2204_Install.sh"
if command -v curl >/dev/null; then curl -fsSL "$url" -o "$work/install.sh" || true
elif command -v wget >/dev/null; then wget -qO "$work/install.sh" "$url" || true; fi
if [ -s "$work/install.sh" ]; then bash "$work/install.sh" --uninstall; exit $?; fi
# No app, no uninstaller to be had: there is nothing an install left that this can see.
if [ ! -e "$app" ] && [ ! -e "$HOME/.local/bin/mr-forge-fire" ]; then
  echo "Mr. Forge Fire is not installed here; nothing to remove."
  echo "Your study data, settings and API key are as they were. Installing again picks them up."
  exit 0
fi
echo "Could not uninstall: the uninstaller could not be downloaded from $url" >&2; exit 1
