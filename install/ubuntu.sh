#!/usr/bin/env bash
# Install Mr. Forge Fire on Ubuntu 22.04 (and newer), natively, for this user.
#
#   wget -qO- https://raw.githubusercontent.com/j-barnak/mr_forge_tutor/main/install/ubuntu.sh | bash
#                                           the same, with nothing downloaded first
#   install/ubuntu.sh                 download the latest release and install it
#   install/ubuntu.sh --from <file>   install from a bundle you already have
#   install/ubuntu.sh --build         build from this checkout instead of downloading
#   install/ubuntu.sh --check         only check an existing install
#   install/ubuntu.sh --uninstall     take the app off this computer again
#
# It installs the system libraries the app needs (asks for sudo once), puts the
# app and its editor under ~/.local, and adds the launcher entry and icon. It is
# safe to run again, and it never touches your study data. Uninstalling removes
# what it put there and nothing else: study data, settings, the API key and the
# system libraries stay.
set -euo pipefail

REPO=j-barnak/mr_forge_tutor
BUNDLE=mr-forge-fire-linux-x86_64.tar.gz
# The project this script sits in, for --build: one folder up, as in the checkout.
HERE=$(cd "$(dirname "$0")" && pwd)
[ -f "$HERE/Cargo.toml" ] || HERE=$(dirname "$HERE")
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
DEST="$DATA_HOME/mr-forge-fire-app"
BIN="$HOME/.local/bin"
ENTRY="$DATA_HOME/applications/mr_forge_fire.desktop"
ICON="$DATA_HOME/icons/hicolor/scalable/apps/mr_forge_fire.svg"

say() { printf '%s\n' "$*"; }
fail() { printf 'Could not install: %s\n' "$*" >&2; exit 1; }

MODE=download FROM=
while [ $# -gt 0 ]; do
  case "$1" in
    --from) MODE=from; FROM=${2:-}; [ -n "$FROM" ] || fail "--from needs the bundle file"; shift ;;
    --build) MODE=build ;;
    --check) MODE=check ;;
    --uninstall) MODE=uninstall ;;
    -h|--help) if [ -f "$0" ]; then sed -n '2,16p' "$0" | sed 's/^# \{0,1\}//'; else echo "Options: --from <bundle>, --build, --check, --uninstall. See https://github.com/$REPO"; fi; exit 0 ;;
    *) fail "unknown option $1 (see --help)" ;;
  esac
  shift
done

[ "$(id -u)" != 0 ] || fail "run this as yourself, not as root; it asks for sudo when it needs it"

# Take off this computer what an install put there: the app with its editor, the
# command, and the launcher entry and icon. Nothing else is looked at.
uninstall() {
  local found=0 target
  if pgrep -u "$(id -u)" -f "^$DEST/mr_forge_fire" >/dev/null 2>&1; then
    printf 'Could not uninstall: Mr. Forge Fire is open. Close it and run this again.\n' >&2
    exit 1
  fi
  # The launcher entry goes if it starts this copy, or a copy that is gone.
  # One that starts another copy (say, from cargo) belongs to that copy.
  if [ -f "$ENTRY" ]; then
    target=$(grep -m1 '^Exec=' "$ENTRY" | cut -d= -f2- | sed -e 's/^"\([^"]*\)".*/\1/' -e 's/ .*//')
    case "$target" in
      "$DEST"/*) rm -f "$ENTRY" "$ICON"; found=1 ;;
      *) if [ -x "$target" ]; then say "Left alone: the launcher entry, which starts another copy ($target)."
         else rm -f "$ENTRY" "$ICON"; found=1; fi ;;
    esac
  fi
  # The command goes only if it is the one an install wrote.
  if [ -f "$BIN/mr-forge-fire" ]; then
    if grep -q "mr-forge-fire-app/mr_forge_fire" "$BIN/mr-forge-fire" 2>/dev/null; then rm -f "$BIN/mr-forge-fire"; found=1
    else say "Left alone: $BIN/mr-forge-fire, which this installer did not write."; fi
  fi
  for d in "$DEST" "$DEST.new" "$DEST.old"; do
    if [ -e "$d" ]; then rm -rf "$d"; found=1; fi
  done
  # A copy installed another way (cargo) stays, and gets the launcher back if it can start here.
  local other="${CARGO_HOME:-$HOME/.cargo}/bin/mr_forge_fire"
  if [ -x "$other" ]; then
    if [ ! -f "$ENTRY" ] && "$other" --version >/dev/null 2>&1 && "$other" install-launcher >/dev/null 2>&1; then
      say "Left alone: the copy installed with cargo ($other). Your launcher opens that one now."
    else
      say "Left alone: the copy installed with cargo ($other). 'cargo uninstall mr_forge_fire' removes it."
    fi
  fi
  if command -v update-desktop-database >/dev/null; then update-desktop-database "$DATA_HOME/applications" >/dev/null 2>&1 || true; fi
  if [ $found = 1 ]; then say "Mr. Forge Fire is uninstalled."; else say "Mr. Forge Fire is not installed here; nothing to remove."; fi
  say "Your study data, settings and API key are as they were. Installing again picks them up."
}
if [ "$MODE" = uninstall ]; then uninstall; exit 0; fi

[ "$(uname -m)" = x86_64 ] || fail "the packaged app is for x86_64; on $(uname -m) use --build"
. /etc/os-release 2>/dev/null || true
[ "${ID:-}" = ubuntu ] || say "Note: this is written for Ubuntu; on ${PRETTY_NAME:-this system} it may need other package names."

# What the app needs to run (wl-clipboard and xclip are what copy and /paste
# go through, on Wayland and on X11). Names are the same on 22.04, 24.04 and 26.04,
# except where a newer release renamed a library (the alternatives below).
WEBKIT_ALTS="libwebkit2gtk-4.1-0"
GTK_ALTS="libgtk-3-0t64 libgtk-3-0"
SSL_ALTS="libssl3t64 libssl3"
XDO_ALTS="libxdo3t64 libxdo3"
INDICATOR_ALTS="libayatana-appindicator3-1t64 libayatana-appindicator3-1"
BUILD_DEPS="build-essential pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev libxdo-dev libssl-dev libayatana-appindicator3-dev libdbus-1-dev"

have_pkg() { dpkg-query -W -f='${Status}' "$1" 2>/dev/null | grep -q 'install ok installed'; }
known_pkg() { apt-cache show "$1" >/dev/null 2>&1; }
# Of several names for one library: the one that is installed, else the first
# that this Ubuntu release really has (not just as another package's old name).
real_pkg() { apt-cache policy "$1" 2>/dev/null | grep -q 'Candidate: [0-9]'; }
first_known() {
  for p in "$@"; do if have_pkg "$p"; then echo "$p"; return; fi; done
  for p in "$@"; do if real_pkg "$p"; then echo "$p"; return; fi; done
  for p in "$@"; do if known_pkg "$p"; then echo "$p"; return; fi; done
  echo "${@: -1}"
}

SUDO=sudo
command -v sudo >/dev/null || SUDO=
apt_install() {
  local need=()
  for p in "$@"; do have_pkg "$p" || need+=("$p"); done
  [ ${#need[@]} -eq 0 ] && return 0
  say "Installing system libraries: ${need[*]}"
  [ -n "$SUDO" ] || fail "these packages are missing and sudo is not available: ${need[*]}"
  $SUDO apt-get update -qq
  DEBIAN_FRONTEND=noninteractive $SUDO apt-get install -y --no-install-recommends "${need[@]}"
}

check() {
  local ok=0
  [ -x "$DEST/mr_forge_fire" ] || { say "missing: the app ($DEST/mr_forge_fire)"; ok=1; }
  [ -x "$DEST/nvim/bin/nvim" ] || { say "missing: the app's editor ($DEST/nvim/bin/nvim)"; ok=1; }
  [ -x "$BIN/mr-forge-fire" ] || { say "missing: the mr-forge-fire command ($BIN/mr-forge-fire)"; ok=1; }
  [ -f "$ENTRY" ] || { say "missing: the launcher entry ($ENTRY)"; ok=1; }
  [ -f "$ICON" ] || { say "missing: the icon ($ICON)"; ok=1; }
  [ $ok = 0 ] || return 1
  # Every library the app and its editor load is on this system.
  local lost
  lost=$(ldd "$DEST/mr_forge_fire" "$DEST/nvim/bin/nvim" 2>&1 | grep -E 'not found' || true)
  [ -z "$lost" ] || { say "libraries the app needs are missing:"; say "$lost"; return 1; }
  "$DEST/mr_forge_fire" --version >/dev/null 2>&1 || { say "the app does not start on this system (--version failed)"; "$DEST/mr_forge_fire" --version 2>&1 | head -5; return 1; }
  "$DEST/nvim/bin/nvim" --version >/dev/null 2>&1 || { say "the app's editor does not start on this system"; return 1; }
  command -v wl-copy >/dev/null || command -v xclip >/dev/null || { say "nothing to copy and paste with is installed (wl-clipboard or xclip)"; return 1; }
  # The launcher entry is valid and starts this copy.
  if command -v desktop-file-validate >/dev/null; then
    desktop-file-validate "$ENTRY" || { say "the launcher entry is not valid"; return 1; }
  fi
  local exec_line target
  exec_line=$(grep -m1 '^Exec=' "$ENTRY" | cut -d= -f2-)
  target=$(printf '%s' "$exec_line" | sed -e 's/^"\([^"]*\)".*/\1/' -e 's/ .*//')
  [ -x "$target" ] || { say "the launcher entry starts something that is not there: $exec_line"; return 1; }
  [ "$(readlink -f "$target")" = "$(readlink -f "$DEST/mr_forge_fire")" ] || { say "the launcher entry starts another copy: $target"; return 1; }
  grep -q '^Icon=mr_forge_fire$' "$ENTRY" || { say "the launcher entry has no icon"; return 1; }
  return 0
}

if [ "$MODE" = check ]; then
  check && { say "Mr. Forge Fire $("$DEST/mr_forge_fire" --version) is installed and its launcher entry is valid."; exit 0; }
  exit 1
fi

# The package lists are needed to tell which names this release uses.
if ! ls /var/lib/apt/lists/*Packages* >/dev/null 2>&1 && [ -n "$SUDO" ]; then
  $SUDO apt-get update -qq
fi
# shellcheck disable=SC2046
apt_install $(first_known $WEBKIT_ALTS) $(first_known $GTK_ALTS) $(first_known $SSL_ALTS) \
  $(first_known $XDO_ALTS) $(first_known $INDICATOR_ALTS) \
  libdbus-1-3 git ca-certificates curl tar desktop-file-utils xdg-utils \
  wl-clipboard xclip

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

case "$MODE" in
  from)
    [ -f "$FROM" ] || fail "no such bundle: $FROM"
    cp "$FROM" "$WORK/$BUNDLE" ;;
  download)
    say "Downloading the latest release"
    curl -fL --retry 3 -o "$WORK/$BUNDLE" "https://github.com/$REPO/releases/latest/download/$BUNDLE" \
      || fail "the download failed; check the connection, or use --from <bundle> or --build" ;;
  build)
    [ -f "$HERE/Cargo.toml" ] || fail "--build needs to run from a checkout of the project"
    # shellcheck disable=SC2086
    apt_install $BUILD_DEPS
    if ! command -v cargo >/dev/null && [ ! -x "$HOME/.cargo/bin/cargo" ]; then
      say "Installing the Rust toolchain for this user"
      curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal
    fi
    export PATH="$HOME/.cargo/bin:$PATH"
    say "Building (this takes a few minutes)"
    "$HERE/scripts/package.sh" >/dev/null
    cp "$HERE/dist/$BUNDLE" "$WORK/$BUNDLE" ;;
esac

tar -xzf "$WORK/$BUNDLE" -C "$WORK" || fail "the bundle could not be unpacked"
SRC="$WORK/mr-forge-fire"
[ -x "$SRC/mr_forge_fire" ] && [ -x "$SRC/nvim/bin/nvim" ] || fail "the bundle is not complete"
# The new copy must run on this system before it takes the place of the one
# that is there: a release that does not start here changes nothing.
lost=$(ldd "$SRC/mr_forge_fire" 2>&1 | grep -E 'not found' || true)
if [ -n "$lost" ] || ! "$SRC/mr_forge_fire" --version >/dev/null 2>&1; then
  [ -n "$lost" ] && say "$lost"
  "$SRC/mr_forge_fire" --version 2>&1 | head -3 || true
  fail "this copy of the app does not start on ${PRETTY_NAME:-this system}; nothing was changed. Try --build, which builds it here."
fi

# Put the new copy beside the old one, then swap, so a failure part-way leaves
# the working install as it was.
mkdir -p "$DATA_HOME" "$BIN"
rm -rf "$DEST.new"
mkdir -p "$DEST.new"
cp -r "$SRC/mr_forge_fire" "$SRC/nvim" "$DEST.new/"
cp "$SRC"/OFL-*.txt "$DEST.new/" 2>/dev/null || true
# Kept with the app, so it can be taken off again without this script.
cp "$SRC/uninstall.sh" "$DEST.new/" 2>/dev/null || true
rm -rf "$DEST.old"
[ -d "$DEST" ] && mv "$DEST" "$DEST.old"
mv "$DEST.new" "$DEST"
rm -rf "$DEST.old"

cat > "$BIN/mr-forge-fire" <<LAUNCH
#!/bin/sh
exec "$DEST/mr_forge_fire" "\$@"
LAUNCH
chmod +x "$BIN/mr-forge-fire"

# The launcher entry and icon are written by the app itself, so they always
# match the copy that is installed.
"$DEST/mr_forge_fire" install-launcher >/dev/null

check || fail "the install did not pass its own check (above)"
# An earlier copy from cargo is not removed; the launcher now opens the one just installed.
OTHER="${CARGO_HOME:-$HOME/.cargo}/bin/mr_forge_fire"
if [ -x "$OTHER" ]; then
  say "An earlier copy installed with cargo is still at $OTHER; it was left alone. The launcher and 'mr-forge-fire' open the copy just installed, on the same study data."
fi
say "Installed Mr. Forge Fire $("$DEST/mr_forge_fire" --version)."
say "Open “Mr. Forge Fire” from your launcher, or run: mr-forge-fire"
case ":$PATH:" in *":$BIN:"*) ;; *) say "Note: $BIN is not on your PATH yet; log out and in again, or add it." ;; esac
