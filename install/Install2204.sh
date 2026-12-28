#!/usr/bin/env bash
# Mr. Forge Fire on Ubuntu 22.04 (i3 or sway, X11 or Wayland): install, update, check, uninstall.
#   install/Install2204.sh                 install or update to the latest release
#   install/Install2204.sh --check         is it installed and able to start?
#   install/Install2204.sh --uninstall     take it off again
#   install/Install2204.sh --from <bundle> install from a bundle already downloaded
#   install/Install2204.sh --build         build from this checkout instead of downloading
# One line, nothing downloaded first:
#   wget -qO- https://raw.githubusercontent.com/j-barnak/mr_forge_tutor/main/install/Install2204.sh | bash
# Your study data, settings, Vim settings and API key are never touched, by an
# install, an update or an uninstall. A copy installed earlier with cargo is
# left where it is.
set -euo pipefail
WANT=22.04
REPO=j-barnak/mr_forge_tutor
have=$(. /etc/os-release 2>/dev/null && echo "${ID:-}-${VERSION_ID:-}") || have=
case "$have" in
  "ubuntu-$WANT") ;;
  ubuntu-22.04|ubuntu-24.04|ubuntu-26.04)
    other=${have#ubuntu-}
    echo "This is Ubuntu $other, not $WANT. The install is the same one; Install${other/./}.sh is the script named for it. Carrying on." ;;
  *) echo "Could not install: this script is for Ubuntu $WANT, and this system is '${have:-unknown}'." >&2; exit 1 ;;
esac
# The installer itself: the one beside this script, else the published one.
here=$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" 2>/dev/null && pwd) || here=
if [ -n "$here" ] && [ -f "$here/ubuntu.sh" ]; then
  exec bash "$here/ubuntu.sh" "$@"
fi
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
url="https://raw.githubusercontent.com/$REPO/main/install/ubuntu.sh"
if command -v curl >/dev/null; then curl -fsSL "$url" -o "$work/install.sh"
elif command -v wget >/dev/null; then wget -qO "$work/install.sh" "$url"
else echo "Could not install: neither wget nor curl is here (sudo apt-get install wget)." >&2; exit 1; fi
[ -s "$work/install.sh" ] || { echo "Could not install: the installer could not be downloaded from $url" >&2; exit 1; }
bash "$work/install.sh" "$@"
