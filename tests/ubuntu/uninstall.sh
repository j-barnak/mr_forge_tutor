#!/usr/bin/env bash
# Uninstalling, inside a clean Ubuntu container as an ordinary user (see run.sh):
# everything an install put there goes, and nothing else changes.
set -uo pipefail
ok() { echo "ok   $*"; }
bad() { echo "FAIL $*"; }
t() { local what=$1; shift; if "$@" >/tmp/t.out 2>&1; then ok "$what"; else bad "$what"; sed 's/^/  /' /tmp/t.out | tail -15; fi; }
BUNDLE=/out/mr-forge-fire-linux-x86_64.tar.gz
APP=$HOME/.local/share/mr-forge-fire-app
ENTRY=$HOME/.local/share/applications/mr_forge_fire.desktop
ICON=$HOME/.local/share/icons/hicolor/scalable/apps/mr_forge_fire.svg
CMD=$HOME/.local/bin/mr-forge-fire
DATA=$HOME/.local/share/mr_forge_fire
SETTINGS=$HOME/.config/mr_forge_fire
cp /proj/Ubuntu2204_Install.sh "$HOME/"; cd "$HOME"
gone() { ! test -e "$APP" && ! test -e "$CMD" && ! test -e "$ENTRY" && ! test -e "$ICON" && ! ls -d "$APP".* 2>/dev/null | grep -q .; }
# Everything in the home folder that is not the app's own: it must not change.
others() { cd "$HOME" && find . -type f ! -path "./.local/share/mr-forge-fire-app*" ! -path "./.local/bin/mr-forge-fire" ! -path "./.local/share/applications/mr_forge_fire.desktop" ! -path "./.local/share/applications/mimeinfo.cache" ! -path "./.local/share/icons/hicolor/scalable/apps/mr_forge_fire.svg" ! -path "./.local/share/icons/hicolor/icon-theme.cache" ! -path "./Ubuntu2204_Install.sh" ! -path "./.local/share/keyrings/*" ! -path "./.cache/*" -exec sha256sum {} + | sort; }
libs() { dpkg-query -W -f='${Package} ${Status}\n' | grep 'install ok installed' | sort; }
install() { ./Ubuntu2204_Install.sh --from "$BUNDLE" > /tmp/install.log 2>&1; }
echo "== uninstall on Ubuntu $UBUNTU"

./Ubuntu2204_Install.sh --uninstall > /dev/null 2>&1   # whatever an earlier part of the run left
./Ubuntu2204_Install.sh --uninstall > /tmp/u0.log 2>&1; rc=$?
t "with nothing installed, uninstall says so and changes nothing" bash -c "test $rc = 0 && grep -q 'not installed here' /tmp/u0.log"

install || bad "install"
# Things of the learner's that an uninstall has no business with.
mkdir -p "$DATA/chapters/mine" "$DATA/log" "$SETTINGS" "$HOME/.local/bin" "$HOME/.local/share/applications"
echo "- What must survive an uninstall?" > "$DATA/chapters/mine/MASTERY.md"
echo "The text of the chapter." > "$DATA/chapters/mine/EXCERPT.md"
echo '{"id":"x","at":"2026-12-01T09:00:00Z","type":"note"}' > "$DATA/log/dev.jsonl"
echo "set number" > "$SETTINGS/vimrc"; echo "abc123" > "$SETTINGS/device"
printf '#!/bin/sh\necho other\n' > "$HOME/.local/bin/other-tool"; chmod +x "$HOME/.local/bin/other-tool"
printf '[Desktop Entry]\nType=Application\nName=Other\nExec=true\n' > "$HOME/.local/share/applications/other.desktop"
before=$(others); libs_before=$(libs)

# An open app is not pulled out from under the learner.
bash -c "exec -a '$APP/mr_forge_fire' sleep 30" & OPEN=$!
sleep 0.3
./Ubuntu2204_Install.sh --uninstall > /tmp/u-open.log 2>&1; rc=$?
t "while the app is open, uninstall refuses and removes nothing" bash -c "test $rc != 0 && grep -q 'is open' /tmp/u-open.log && test -x $APP/mr_forge_fire && test -f $ENTRY"
kill $OPEN 2>/dev/null; wait $OPEN 2>/dev/null

./Ubuntu2204_Install.sh --uninstall > /tmp/u1.log 2>&1; rc=$?
t "uninstall runs and says what it kept" bash -c "test $rc = 0 && grep -q 'is uninstalled' /tmp/u1.log && grep -q 'study data, settings and API key are as they were' /tmp/u1.log"
t "the app, its editor, the command, the launcher entry and the icon are gone" gone
t "--check now says it is not installed" bash -c '! ./Ubuntu2204_Install.sh --check'
t "study data, settings and every other file are byte for byte the same" test "$before" = "$(others)"
t "no system package was removed" test "$libs_before" = "$(libs)"
t "launchers no longer list it" bash -c "! grep -rs 'mr_forge_fire' ~/.local/share/applications"
./Ubuntu2204_Install.sh --uninstall > /tmp/u2.log 2>&1; rc=$?
t "a second uninstall finds nothing and is harmless" bash -c "test $rc = 0 && grep -q 'not installed here' /tmp/u2.log"
t "still nothing else changed" test "$before" = "$(others)"

install || bad "install again"
t "installing again after an uninstall works" ./Ubuntu2204_Install.sh --check
t "and finds the study data and settings as they were" test "$before" = "$(others)"

# What belongs to another copy of the app, or to nobody, is left alone.
mkdir -p "$HOME/elsewhere"; cp "$APP/mr_forge_fire" "$HOME/elsewhere/mr_forge_fire"
sed -i "s|^Exec=.*|Exec=\"$HOME/elsewhere/mr_forge_fire\"|" "$ENTRY"
printf '#!/bin/sh\necho mine\n' > "$CMD"
./Ubuntu2204_Install.sh --uninstall > /tmp/u3.log 2>&1
t "a launcher entry that starts another copy is left, and said so" bash -c "test -f $ENTRY && test -f $ICON && grep -q 'starts another copy' /tmp/u3.log"
t "a command the installer did not write is left, and said so" bash -c "grep -q 'echo mine' $CMD && grep -q 'did not write' /tmp/u3.log"
t "the app itself is still removed" bash -c "! test -e $APP"
# Once that other copy is gone too, the entry is a leftover and goes.
rm -rf "$HOME/elsewhere" "$CMD"
./Ubuntu2204_Install.sh --uninstall > /tmp/u4.log 2>&1
t "a launcher entry that starts nothing any more is removed" gone
t "nothing else changed through all of it" test "$before" = "$(others)"

# A half-finished install (interrupted while swapping copies) is cleaned up too.
mkdir -p "$APP.new/nvim" "$APP.old"; echo x > "$APP.new/mr_forge_fire"
./Ubuntu2204_Install.sh --uninstall > /tmp/u5.log 2>&1
t "leftovers of an interrupted install are removed" gone

echo "== the bundle's own install.sh and uninstall.sh"
rm -rf /tmp/b; mkdir /tmp/b; tar -xzf "$BUNDLE" -C /tmp/b
# The scripts under test are the checkout's, whatever the bundle was built from.
cp /proj/scripts/install.sh /proj/scripts/uninstall.sh /tmp/b/mr-forge-fire/
t "install.sh from the bundle installs" bash -c "/tmp/b/mr-forge-fire/install.sh && test -x $APP/mr_forge_fire && test -f $ENTRY && test -x $CMD"
t "it leaves its uninstaller with the app" test -x "$APP/uninstall.sh"
"$APP/uninstall.sh" > /tmp/u6.log 2>&1; rc=$?
t "the uninstaller, run from inside the app it removes, finishes" bash -c "test $rc = 0 && grep -q 'is uninstalled' /tmp/u6.log"
t "everything it installed is gone" gone
t "study data, settings and every other file are still the same" test "$before" = "$(others)"

echo "== the macOS uninstaller's rules (the same script, on stand-in folders)"
M=/tmp/mac; rm -rf $M; mkdir -p $M/Applications/MrForgeFire.app/Contents/MacOS $M/Applications/MrForgeFire.app/Contents/Resources/nvim $M/UserApps/MrForgeFire.app/Contents $M/Applications/Other.app/Contents/MacOS "$M/Library/Application Support/mr_forge_fire/chapters"
echo bin > $M/Applications/MrForgeFire.app/Contents/MacOS/mr_forge_fire; echo other > $M/Applications/Other.app/Contents/MacOS/other
echo "- kept" > "$M/Library/Application Support/mr_forge_fire/chapters/MASTERY.md"; echo notes > $M/UserApps/MrForgeFire.app/Contents/mine.txt
cp /proj/scripts/uninstall-macos.sh $M/Applications/MrForgeFire.app/Contents/Resources/uninstall.sh
keep=$(cd $M && find . -type f ! -path "./Applications/MrForgeFire.app/*" -exec sha256sum {} + | sort)
FORGE_APP_DIRS=$M/Applications:$M/UserApps HOME=$M bash $M/Applications/MrForgeFire.app/Contents/Resources/uninstall.sh > /tmp/m1.log 2>&1; rc=$?
t "run from inside the app, it removes the app and finishes" bash -c "test $rc = 0 && ! test -e $M/Applications/MrForgeFire.app && grep -q 'is uninstalled' /tmp/m1.log"
t "a folder of that name that is not the app is left, and said so" bash -c "test -f $M/UserApps/MrForgeFire.app/Contents/mine.txt && grep -q 'does not look like' /tmp/m1.log"
t "other apps and the study data are untouched" test "$keep" = "$(cd $M && find . -type f ! -path './Applications/MrForgeFire.app/*' -exec sha256sum {} + | sort)"
FORGE_APP_DIRS=$M/Applications HOME=$M bash /proj/scripts/uninstall-macos.sh > /tmp/m2.log 2>&1
t "run again, it finds nothing and is harmless" grep -q 'not installed here' /tmp/m2.log
rm -rf "$DATA" "$SETTINGS" "$HOME/.local/bin/other-tool" "$HOME/.local/share/applications/other.desktop"
echo "== done"
