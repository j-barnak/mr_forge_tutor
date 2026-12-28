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

echo "== over a copy installed with cargo, with study data and Vim settings already there"
./Ubuntu2204_Install.sh --uninstall > /dev/null 2>&1
install || bad "install"
CARGO=$HOME/.cargo/bin/mr_forge_fire
mkdir -p "$HOME/.cargo/bin"; cp "$APP/mr_forge_fire" "$CARGO"
./Ubuntu2204_Install.sh --uninstall > /dev/null 2>&1
# As it is after `cargo binstall` and a first run: the launcher starts the cargo copy.
"$CARGO" install-launcher > /dev/null 2>&1
t "before the installer runs, the launcher starts the cargo copy" grep -q "Exec=.*\.cargo/bin/mr_forge_fire" "$ENTRY"
mkdir -p "$DATA/chapters/mine" "$DATA/log" "$SETTINGS"
echo "- A topic written before the installer ran?" > "$DATA/chapters/mine/MASTERY.md"
printf 'set relativenumber\nnnoremap <Space>w :w<CR>\n' > "$DATA/vimrc.vim"
echo "set number" > "$SETTINGS/vimrc"
mine() { cd "$HOME" && find .cargo .local/share/mr_forge_fire .config/mr_forge_fire -type f -exec sha256sum {} + | sort; cd "$HOME"; }
kept=$(mine)
install; rc=$?
t "the installer runs over a cargo copy and says it left that copy alone" bash -c "test $rc = 0 && grep -q 'installed with cargo is still at' /tmp/install.log"
t "the install passes its own check" ./Ubuntu2204_Install.sh --check
t "the launcher now starts the installed copy" grep -q "Exec=.*mr-forge-fire-app/mr_forge_fire" "$ENTRY"
t "the cargo copy, the study data and both Vim settings files are byte for byte the same" test "$kept" = "$(mine)"
install
t "installing again (an update) changes none of them either" test "$kept" = "$(mine)"
t "the Vim settings are the ones written, after the update" bash -c "grep -q 'nnoremap <Space>w' $DATA/vimrc.vim && grep -q 'set number' $SETTINGS/vimrc"
./Ubuntu2204_Install.sh --uninstall > /tmp/u7.log 2>&1; rc=$?
t "uninstall removes the installed copy and says the cargo copy stays" bash -c "test $rc = 0 && ! test -e $APP && ! test -e $CMD && grep -q 'copy installed with cargo' /tmp/u7.log"
t "the cargo copy is still there and the launcher starts it again" bash -c "test -x $CARGO && grep -q 'Exec=.*\.cargo/bin/mr_forge_fire' $ENTRY"
t "the study data and Vim settings are still byte for byte the same" test "$kept" = "$(mine)"
"$APP/uninstall.sh" > /dev/null 2>&1 || true
install; "$APP/uninstall.sh" > /tmp/u8.log 2>&1; rc=$?
t "the uninstaller kept with the app does the same" bash -c "test $rc = 0 && ! test -e $APP && test -x $CARGO && grep -q 'Exec=.*\.cargo/bin/mr_forge_fire' $ENTRY && grep -q 'copy installed with cargo' /tmp/u8.log"
t "and nothing of the learner's changed" test "$kept" = "$(mine)"
rm -rf "$HOME/.cargo" "$ENTRY" "$ICON" "$DATA" "$SETTINGS"

echo "== Install$N.sh and Uninstall$N.sh, the scripts named for this release"
N=${UBUNTU/./}
cp /proj/Install*.sh /proj/Uninstall*.sh "$HOME/"
mkdir -p "$DATA/chapters/mine" "$SETTINGS"
echo "- A topic that every install and uninstall must leave alone?" > "$DATA/chapters/mine/MASTERY.md"
printf 'set relativenumber\n' > "$DATA/vimrc.vim"; echo "set number" > "$SETTINGS/vimrc"
mine() { cd "$HOME" && find .local/share/mr_forge_fire .config/mr_forge_fire -type f -exec sha256sum {} + | sort; cd "$HOME"; }
kept=$(mine)
./Uninstall$N.sh > /tmp/n0.log 2>&1; rc=$?
t "Uninstall$N.sh with nothing installed says so and is harmless" bash -c "test $rc = 0 && grep -q 'not installed here' /tmp/n0.log"
./Install$N.sh --from "$BUNDLE" > /tmp/n1.log 2>&1; rc=$?
t "Install$N.sh installs" bash -c "test $rc = 0 && grep -q '^Installed Mr. Forge Fire' /tmp/n1.log && test -x $APP/mr_forge_fire && test -f $ENTRY && test -x $CMD"
t "Install$N.sh --check passes" ./Install$N.sh --check
first=$(cd "$APP" && find . -type f -exec sha256sum {} + | sort)
./Install$N.sh --from "$BUNDLE" > /tmp/n2.log 2>&1; rc=$?
t "Install$N.sh a second time ends in the same install" bash -c "test $rc = 0 && test \"$first\" = \"\$(cd $APP && find . -type f -exec sha256sum {} + | sort)\" && ! ls -d $APP.* 2>/dev/null | grep -q ."
t "study data and Vim settings are byte for byte the same after both" test "$kept" = "$(mine)"
other=$([ "$N" = 2204 ] && echo 2404 || echo 2204)
./Install$other.sh --check > /tmp/n3.log 2>&1; rc=$?
t "the script named for another release says which one this is, and still works" bash -c "test $rc = 0 && grep -q 'This is Ubuntu $UBUNTU' /tmp/n3.log"
./Uninstall$N.sh > /tmp/n4.log 2>&1; rc=$?
t "Uninstall$N.sh removes everything the install put there" bash -c "test $rc = 0 && grep -q 'is uninstalled' /tmp/n4.log" 
t "nothing of the app is left" gone
./Uninstall$N.sh > /tmp/n5.log 2>&1; rc=$?
t "Uninstall$N.sh a second time finds nothing and is harmless" bash -c "test $rc = 0 && grep -q 'not installed here' /tmp/n5.log"
t "study data and Vim settings are still byte for byte the same" test "$kept" = "$(mine)"
# Run from somewhere else, without the installer beside it: the uninstaller kept with the app is used.
./Install$N.sh --from "$BUNDLE" > /dev/null 2>&1
mkdir -p /tmp/alone; cp "$HOME/Uninstall$N.sh" /tmp/alone/
/tmp/alone/Uninstall$N.sh > /tmp/n6.log 2>&1; rc=$?
t "Uninstall$N.sh on its own, with nothing beside it, uninstalls too" bash -c "test $rc = 0 && grep -q 'is uninstalled' /tmp/n6.log"
t "and leaves nothing of the app" gone
t "and the learner's files as they were" test "$kept" = "$(mine)"
rm -rf "$DATA" "$SETTINGS" /tmp/alone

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
