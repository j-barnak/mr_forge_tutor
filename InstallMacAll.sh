#!/usr/bin/env bash
# Only a forwarder. The install scripts live in install/ (see the README).
# Versions 0.1.9 and 0.1.10 of the app update themselves from this address, so it
# stays until no copy that old is in use; it runs install/InstallMacAll.sh with the same options.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" 2>/dev/null && pwd) || here=
if [ -n "$here" ] && [ -f "$here/install/InstallMacAll.sh" ]; then exec bash "$here/install/InstallMacAll.sh" "$@"; fi
url="${FORGE_UPDATE_RAW:-https://raw.githubusercontent.com}/j-barnak/mr_forge_tutor/main/install/InstallMacAll.sh"
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
if command -v curl >/dev/null; then curl -fsSL "$url" -o "$work/install.sh" || true
elif command -v wget >/dev/null; then wget -qO "$work/install.sh" "$url" || true; fi
[ -s "$work/install.sh" ] || { echo "Could not install: the installer could not be downloaded from $url" >&2; exit 1; }
bash "$work/install.sh" "$@"
