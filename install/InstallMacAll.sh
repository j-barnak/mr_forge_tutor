#!/usr/bin/env bash
# Mr. Forge Fire on macOS 11 and later (Apple Silicon): install, update, check, uninstall.
#   install/InstallMacAll.sh                 install or update to the latest release
#   install/InstallMacAll.sh --check         is it installed and able to start?
#   install/InstallMacAll.sh --uninstall     take it off again
#   install/InstallMacAll.sh --from <zip>    install from a zip already downloaded
#   install/InstallMacAll.sh --build         build from this checkout instead (any Mac, Intel too)
# One line, nothing downloaded first:
#   curl -fsSL https://raw.githubusercontent.com/j-barnak/mr_forge_tutor/main/install/InstallMacAll.sh | bash
# Your study data, settings, Vim settings and API key are never touched, by an
# install, an update or an uninstall. Works with the bash that macOS ships.
set -euo pipefail
REPO=j-barnak/mr_forge_tutor
say() { printf '%s\n' "$*"; }
fail() { printf 'Could not install: %s\n' "$*" >&2; exit 1; }
MODE=download FROM=
while [ $# -gt 0 ]; do
  case "$1" in
    --from) MODE=from; FROM=${2:-}; [ -n "$FROM" ] || fail "--from needs the zip file"; shift ;;
    --build) MODE=build ;;
    --check) MODE=check ;;
    --uninstall) MODE=uninstall ;;
    -h|--help) say "Options: --from <zip>, --build, --check, --uninstall. See https://github.com/$REPO"; exit 0 ;;
    *) fail "unknown option $1 (see --help)" ;;
  esac
  shift
done
[ "$(uname -s)" = Darwin ] || fail "this script is for macOS; on Ubuntu use Install2204.sh, Install2404.sh or Install2604.sh"
[ "$(id -u)" != 0 ] || fail "run this as yourself, not as root"
OS=$(sw_vers -productVersion)
[ "${OS%%.*}" -ge 11 ] || fail "macOS $OS is older than 11, the oldest the app runs on"
ARCH=$(uname -m)
# Where apps live: /Applications if it can be written, else your own Applications folder.
# A copy already installed is updated where it is. FORGE_APP_DIR is for the tests.
if [ -n "${FORGE_APP_DIR:-}" ]; then DIR=$FORGE_APP_DIR
elif [ -d "$HOME/Applications/MrForgeFire.app" ] && [ ! -d /Applications/MrForgeFire.app ]; then DIR=$HOME/Applications
elif [ -w /Applications ]; then DIR=/Applications
else DIR=$HOME/Applications; fi
APP=$DIR/MrForgeFire.app
BIN=$APP/Contents/MacOS/mr_forge_fire

check() {
  local ok=0
  if [ -x "$BIN" ] && "$BIN" --version >/dev/null 2>&1; then say "ok    the app starts: $("$BIN" --version)"; else say "FAIL  the app is not at $APP or does not start"; ok=1; fi
  if [ -x "$APP/Contents/Resources/nvim/bin/nvim" ] && "$APP/Contents/Resources/nvim/bin/nvim" --version >/dev/null 2>&1; then say "ok    its editor starts"; else say "FAIL  its editor is missing or does not start"; ok=1; fi
  if codesign --verify --deep "$APP" >/dev/null 2>&1; then say "ok    the app is whole (its signature checks out)"; else say "FAIL  the app's signature does not check out; install it again"; ok=1; fi
  return $ok
}
if [ "$MODE" = check ]; then check; exit $?; fi

# The app updating itself is open, and expected to be: the copy that is running keeps running.
if { [ "$MODE" = uninstall ] || [ -z "${FORGE_UPDATE_RUNNING:-}" ]; } && pgrep -x mr_forge_fire >/dev/null 2>&1; then
  printf 'Could not %s: Mr. Forge Fire is open. Quit it and run this again.\n' "$([ "$MODE" = uninstall ] && echo uninstall || echo install)" >&2
  exit 1
fi

if [ "$MODE" = uninstall ]; then
  found=0
  for d in "$DIR" /Applications "$HOME/Applications"; do
    a=$d/MrForgeFire.app
    [ -d "$a" ] || continue
    if [ ! -f "$a/Contents/MacOS/mr_forge_fire" ]; then say "Left alone: $a does not look like Mr. Forge Fire."; continue; fi
    rm -rf "$a" 2>/dev/null || { printf 'Could not remove %s (try: sudo rm -rf "%s")\n' "$a" "$a" >&2; exit 1; }
    found=1
  done
  rm -rf "$APP.new" "$APP.old"
  if [ $found = 1 ]; then say "Mr. Forge Fire is uninstalled."; else say "Mr. Forge Fire is not installed here; nothing to remove."; fi
  say "Your study data, settings and API key are as they were. Installing again picks them up."
  exit 0
fi

WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
case "$MODE" in
  from) [ -f "$FROM" ] || fail "no such file: $FROM"; ZIP=$FROM ;;
  build)
    HERE=$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" && pwd)
    [ -x "$HERE/scripts/package-macos.sh" ] || HERE=$(dirname "$HERE")
    [ -x "$HERE/scripts/package-macos.sh" ] || fail "--build needs the project checkout (this script is not in its install folder)"
    command -v cargo >/dev/null || fail "--build needs Rust (https://rustup.rs)"
    say "Building from this checkout (a few minutes)..."
    "$HERE/scripts/package-macos.sh" >/dev/null
    ZIP=$(ls "$HERE"/dist/mr-forge-fire-macos-*.zip | head -1) ;;
  download)
    [ "$ARCH" = arm64 ] || fail "the published app is for Apple Silicon and this Mac is $ARCH. In a checkout of https://github.com/$REPO, install/InstallMacAll.sh --build builds it for this Mac."
    ZIP=$WORK/app.zip
    say "Downloading the latest release..."
    curl -fsSL "https://github.com/$REPO/releases/latest/download/mr-forge-fire-macos-arm64.zip" -o "$ZIP" || fail "the download did not finish; check the connection and run this again" ;;
esac
ditto -x -k "$ZIP" "$WORK/x" 2>/dev/null || fail "$ZIP is not a zip that can be opened"
NEW=$(find "$WORK/x" -maxdepth 2 -name MrForgeFire.app -type d | head -1)
[ -n "$NEW" ] || fail "there is no MrForgeFire.app in $ZIP"
xattr -dr com.apple.quarantine "$NEW" 2>/dev/null || true
# It must start on this Mac before anything that is installed changes.
"$NEW/Contents/MacOS/mr_forge_fire" --version >/dev/null 2>&1 || fail "this release does not start on this Mac (macOS $OS, $ARCH); nothing was changed"

# The new copy goes beside the old one, then they swap: a failure part-way leaves the working app as it was.
mkdir -p "$DIR"
rm -rf "$APP.new" "$APP.old"
ditto "$NEW" "$APP.new"
if [ -d "$APP" ]; then mv "$APP" "$APP.old"; fi
mv "$APP.new" "$APP"
rm -rf "$APP.old"
xattr -dr com.apple.quarantine "$APP" 2>/dev/null || true
check || fail "the install did not pass its own check (above)"
say "Installed Mr. Forge Fire $("$BIN" --version) in $DIR."
say "Open it from Launchpad or Spotlight. Your study data and settings are as they were."
