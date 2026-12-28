#!/usr/bin/env bash
# The app updating itself from the real release page, inside a clean Ubuntu
# container as an ordinary user. Needs the network, so it is run on request:
#   INSIDE=update.sh tests/ubuntu/run.sh 22.04 24.04 26.04
set -uo pipefail
ok() { echo "ok   $*"; }
bad() { echo "FAIL $*"; }
t() { local what=$1; shift; if "$@" >/tmp/t.out 2>&1; then ok "$what"; else bad "$what"; sed 's/^/  /' /tmp/t.out | tail -15; fi; }
BUNDLE=/out/mr-forge-fire-linux-x86_64.tar.gz
APP=$HOME/.local/share/mr-forge-fire-app
DATA=$HOME/.local/share/mr_forge_fire
SETTINGS=$HOME/.config/mr_forge_fire
cp /proj/Ubuntu2204_Install.sh "$HOME/"; cd "$HOME"
echo "== the app updates itself from the release page on Ubuntu $UBUNTU"

./Ubuntu2204_Install.sh --from "$BUNDLE" > /tmp/install.log 2>&1 || { bad "install"; tail -20 /tmp/install.log; }
mkdir -p "$DATA/chapters/mine" "$DATA/log" "$SETTINGS"
echo "- What must survive an update?" > "$DATA/chapters/mine/MASTERY.md"
echo '{"id":"x","at":"2026-12-01T09:00:00Z","type":"note"}' > "$DATA/log/dev.jsonl"
printf 'set number\ninoremap jk <Esc>\n' > "$DATA/vimrc.vim"
cp "$DATA/vimrc.vim" "$SETTINGS/vimrc"
mine() { find "$DATA" "$SETTINGS" -type f -exec sha256sum {} + | sort; }
before=$(mine)
was=$("$APP/mr_forge_fire" --version)

t "a copy that is the latest says so and changes nothing" bash -c "FORGE_UPDATE_CURRENT=99.0.0 $APP/mr_forge_fire update | grep -q 'This is the latest version' && test \"\$($APP/mr_forge_fire --version)\" = '$was'"
# Counted as an old version, it fetches the real installer and the real release.
FORGE_UPDATE_CURRENT=0.1.0 "$APP/mr_forge_fire" update > /tmp/update.log 2>&1; rc=$?
t "an older copy installs the release" bash -c "test $rc = 0 && grep -q 'is installed' /tmp/update.log || { cat /tmp/update.log; false; }"
now=$("$APP/mr_forge_fire" --version)
t "the copy in place is the released one, not the one from before ($was -> $now)" test "$was" != "$now"
t "it is the version the release page names" bash -c "grep -q \"Version \${0%% *} is installed\" /tmp/update.log" "$now"
t "study data and Vim settings are byte for byte the same" test "$before" = "$(mine)"
t "the install is whole" ./Ubuntu2204_Install.sh --check
t "no half-installed copies are left behind" bash -c "! ls -d ~/.local/share/mr-forge-fire-app.* 2>/dev/null | grep ."
t "the app's editor still starts" "$APP/nvim/bin/nvim" --version
echo "== done"
