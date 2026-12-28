#!/usr/bin/env bash
# Runs inside a clean Ubuntu container as an ordinary user (see run.sh).
set -uo pipefail
ok() { echo "ok   $*"; }
bad() { echo "FAIL $*"; }
t() { local what=$1; shift; if "$@" >/tmp/t.out 2>&1; then ok "$what"; else bad "$what"; sed 's/^/  /' /tmp/t.out | tail -15; fi; }
BUNDLE=/out/mr-forge-fire-linux-x86_64.tar.gz
APP=$HOME/.local/share/mr-forge-fire-app
ENTRY=$HOME/.local/share/applications/mr_forge_fire.desktop
cp /proj/install/ubuntu.sh "$HOME/"
cd "$HOME"
echo "== install on a clean Ubuntu $UBUNTU"

t "nothing of the app is here before" bash -c '! test -e ~/.local/share/mr-forge-fire-app && ! command -v nvim'
t "a wrong option is refused and installs nothing" bash -c '! ./ubuntu.sh --nonsense && ! test -e ~/.local/share/mr-forge-fire-app'
t "--check says so when nothing is installed" bash -c '! ./ubuntu.sh --check'
t "a bundle that is not one is refused" bash -c 'echo junk > /tmp/junk.tar.gz; ! ./ubuntu.sh --from /tmp/junk.tar.gz && ! test -e ~/.local/share/mr-forge-fire-app/mr_forge_fire'
# The one-line install: the script piped into bash, as the README gives it.
bash -s -- --from "$BUNDLE" < ./ubuntu.sh > /tmp/install1.log 2>&1 && ok "the installer runs from scratch, piped into bash as the one-line install does" || { bad "the installer runs from scratch"; tail -20 /tmp/install1.log | sed 's/^/  /'; }
t "the app, its editor and the command are in place" test -x "$APP/mr_forge_fire" -a -x "$APP/nvim/bin/nvim" -a -x "$HOME/.local/bin/mr-forge-fire"
t "every library the app loads is on the system" bash -c "! ldd $APP/mr_forge_fire $APP/nvim/bin/nvim | grep 'not found'"
t "the app starts (--version)" "$HOME/.local/bin/mr-forge-fire" --version
t "the app's editor starts" "$APP/nvim/bin/nvim" --version
t "the launcher entry is valid" desktop-file-validate "$ENTRY"
t "the launcher entry starts this copy" bash -c "grep -q '^Exec=\"$APP/mr_forge_fire\"' $ENTRY"
t "the launcher entry has its name, icon and window class" bash -c "grep -q '^Name=Mr. Forge Fire' $ENTRY && grep -q '^Icon=mr_forge_fire' $ENTRY && grep -q '^StartupWMClass=mr_forge_fire' $ENTRY && grep -q '^Terminal=false' $ENTRY"
t "the icon is installed and is an image" bash -c "grep -q '<svg' ~/.local/share/icons/hicolor/scalable/apps/mr_forge_fire.svg"
t "copy and paste have what they go through, on Wayland and on X11" bash -c "command -v wl-copy && command -v wl-paste && command -v xclip"
t "the uninstaller is kept with the app" test -x "$APP/uninstall.sh"
t "--check passes" ./ubuntu.sh --check
t "nothing was installed as root outside the system packages" bash -c "! find ~/.local -user root | grep ."

# Study data is never touched: put some there, install again, compare.
DATA=$HOME/.local/share/mr_forge_fire
mkdir -p "$DATA/chapters/mine" "$DATA/log"
echo "- What must survive an install?" > "$DATA/chapters/mine/MASTERY.md"
echo '{"id":"x","at":"2026-12-01T09:00:00Z","type":"note"}' > "$DATA/log/dev.jsonl"
before=$(cd "$DATA" && find . -type f -exec sha256sum {} + | sort)
./ubuntu.sh --from "$BUNDLE" > /tmp/install2.log 2>&1 && ok "the installer runs a second time" || { bad "the installer runs a second time"; tail -20 /tmp/install2.log | sed 's/^/  /'; }
t "the second run asks for no packages" bash -c "! grep -q 'Installing system libraries' /tmp/install2.log"
after=$(cd "$DATA" && find . -type f -exec sha256sum {} + | sort)
t "study data is byte for byte the same after installing again" test "$before" = "$after"
t "--check still passes" ./ubuntu.sh --check
t "no half-installed copies are left behind" bash -c "! ls -d ~/.local/share/mr-forge-fire-app.* 2>/dev/null | grep ."
# A release that cannot start here (built for a newer system, or damaged) leaves the working copy alone.
rm -rf /tmp/bad && mkdir -p /tmp/bad/mr-forge-fire/nvim/bin && printf '#!/bin/sh\nexit 1\n' > /tmp/bad/mr-forge-fire/mr_forge_fire && cp "$APP/nvim/bin/nvim" /tmp/bad/mr-forge-fire/nvim/bin/ && chmod +x /tmp/bad/mr-forge-fire/mr_forge_fire && tar -czf /tmp/bad.tar.gz -C /tmp/bad mr-forge-fire
kept=$(sha256sum < "$APP/mr_forge_fire")
t "a release that does not start here is refused, and says so" bash -c "! ./ubuntu.sh --from /tmp/bad.tar.gz > /tmp/bad.log 2>&1 && grep -q 'nothing was changed' /tmp/bad.log"
t "the working copy is still there and still passes" bash -c "test '$kept' = \"\$(sha256sum < $APP/mr_forge_fire)\" && ./ubuntu.sh --check && ! ls -d $APP.* 2>/dev/null | grep ."
t "--help works, also piped" bash -c "./ubuntu.sh --help | grep -q uninstall && bash -s -- --help < ./ubuntu.sh | grep -q uninstall"
# A broken install is noticed and put right by running it again.
rm -f "$APP/nvim/bin/nvim"
t "--check notices a missing editor" bash -c '! ./ubuntu.sh --check'
./ubuntu.sh --from "$BUNDLE" > /tmp/install3.log 2>&1
t "running it again repairs the install" ./ubuntu.sh --check
rm -rf "$DATA"

echo "== the app on a display"
# Inside a container the web view's own process sandbox cannot be set up (it needs
# to make namespaces of its own), so it is off for these runs only. On a real
# desktop it stays on; nothing in the app or the installer turns it off.
export WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1
sudo apt-get update -qq >/dev/null 2>&1
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends sway python3 git grim procps gnome-keyring dbus-x11 i3-wm xvfb xwayland >/tmp/apt.log 2>&1 || { bad "test tools install"; tail -5 /tmp/apt.log; }
export XDG_RUNTIME_DIR=/run/user/$(id -u); sudo mkdir -p "$XDG_RUNTIME_DIR"; sudo chown "$(id -u)" "$XDG_RUNTIME_DIR"; chmod 700 "$XDG_RUNTIME_DIR"
git config --global user.email learner@example.invalid; git config --global user.name learner; git config --global init.defaultBranch main
printf 'output HEADLESS-1 resolution 1400x900\ndefault_border none\n' > /tmp/sway.conf
WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman sway -c /tmp/sway.conf >/tmp/sway.log 2>&1 &
SWAY=$!
for _ in $(seq 1 50); do WD=$(ls "$XDG_RUNTIME_DIR" | grep -E '^wayland-[0-9]+$' | head -1); [ -n "$WD" ] && break; sleep 0.1; done
if [ -z "${WD:-}" ]; then bad "a headless display starts"; tail -5 /tmp/sway.log | sed 's/^/  /'; else
  ok "a headless display starts"
  export FORGE_DATA=/tmp/forge-data XDG_CONFIG_HOME=/tmp/forge-config FORGE_KEYRING_SERVICE=mr_forge_fire_e2e
  # Started the way the launcher starts it: the Exec line of the entry.
  EXEC=$(grep -m1 '^Exec=' "$ENTRY" | cut -d= -f2- | tr -d '"')
  WAYLAND_DISPLAY=$WD DISPLAY= GDK_BACKEND=wayland WEBKIT_DISABLE_DMABUF_RENDERER=1 $EXEC >/tmp/app.log 2>&1 &
  APPPID=$!
  shown=
  for _ in $(seq 1 60); do
    sleep 0.5
    kill -0 $APPPID 2>/dev/null || break
    if SWAYSOCK=$(ls "$XDG_RUNTIME_DIR"/sway-ipc.* | head -1) swaymsg -t get_tree 2>/dev/null | grep -q '"app_id": "mr_forge_fire"'; then shown=1; break; fi
  done
  [ -n "$shown" ] && ok "started from its launcher entry, the app opens a window with the entry's own id" || { bad "started from its launcher entry, the app opens a window"; tail -8 /tmp/app.log | sed 's/^/  /'; }
  sleep 4
  t "the app is still running after a few seconds" kill -0 $APPPID
  t "its editor is running from the app's own copy" bash -c "pgrep -P $APPPID -a nvim | grep -q $APP/nvim/bin/nvim"
  t "it made its data folder where it was told" test -d /tmp/forge-data/log -a -d /tmp/forge-data/chapters
  # The web view keeps one cache file of its own under the app's name; nothing else may appear there.
  t "it put no study data in the default place" bash -c "! find ~/.local/share/mr_forge_fire -mindepth 1 ! -name 'hsts-storage.sqlite*' 2>/dev/null | grep ."
  t "the web view's own files are with this computer's settings, not in the study folder" bash -c "test -d /tmp/forge-config/mr_forge_fire/webview && ! ls /tmp/forge-data | grep -E '^(storage|mediakeys|WebKitCache|localstorage)$'"
  WAYLAND_DISPLAY=$WD grim /tmp/shot.png 2>/dev/null && ok "screenshot taken" || true
  kill $APPPID 2>/dev/null; sleep 0.5
  t "it closes when asked" bash -c "! kill -0 $APPPID 2>/dev/null"
fi
kill $SWAY 2>/dev/null; sleep 0.3

# A key store, as a desktop session has one: a private bus and an unlocked, empty keyring.
eval "$(dbus-launch --sh-syntax)"
printf 'container-only' | gnome-keyring-daemon --unlock --components=secrets >/dev/null 2>&1
# The test build, with the installed editor beside it as the bundle has it.
mkdir -p /tmp/bin && cp /out/mr_forge_fire-debug /tmp/bin/mr_forge_fire && ln -sfn "$APP/nvim" /tmp/bin/nvim
unset FORGE_DATA XDG_CONFIG_HOME

# The same short session on each desktop the app is meant for: sway on Wayland
# alone, sway with XWayland (both displays, as a sway session has them), and i3 on X11.
for desk in sway sway-x i3; do
  echo "== from nothing to a studied chapter on Ubuntu $UBUNTU, $desk"
  SMOKE_DISPLAY=$desk SMOKE_BIN=/tmp/bin/mr_forge_fire SMOKE_DIR=/tmp/smoke-$desk bash /proj/tests/smoke/run.sh > /tmp/smoke-$desk.log 2>&1
  grep FAIL /tmp/smoke-$desk.log | cut -c1-300 | sed 's/^/  /'
  if grep -q '^smoke: passed' /tmp/smoke-$desk.log; then ok "smoke test on $desk: $(grep -c '^ok' /tmp/smoke-$desk.log) checks"; else bad "smoke test on $desk"; tail -5 /tmp/smoke-$desk.log | sed 's/^/  /'; fi
done

if [ "${GUI:-1}" = 1 ] && [ -d /proj/Sample/BookDojo ]; then
  echo "== the GUI suite on Ubuntu $UBUNTU"
  QUICK=1 E2E_BIN=/tmp/bin/mr_forge_fire E2E_DIR=/tmp/e2e bash /proj/tests/e2e/run.sh > /tmp/e2e.log 2>&1
  grep FAIL /tmp/e2e.log | cut -c1-300 | sed 's/^/  /' | head -40
  line=$(grep -E '[0-9]+ of [0-9]+' /tmp/e2e.log | tail -1)
  if echo "$line" | grep -Eq '^\s*([0-9]+) of \1\b'; then ok "GUI suite: $line"; else bad "GUI suite: ${line:-did not finish}"; tail -5 /tmp/e2e.log | sed 's/^/  /'; fi
fi
echo "== the old address, which copies released before the scripts moved still update from"
mkdir -p /tmp/raw/j-barnak/mr_forge_tutor /tmp/old; ln -sfn /proj /tmp/raw/j-barnak/mr_forge_tutor/main
(cd /tmp/raw && exec python3 -m http.server 18765 >/dev/null 2>&1) & served=$!
for _ in $(seq 1 50); do python3 -c 'import socket; socket.create_connection(("127.0.0.1", 18765), 1)' 2>/dev/null && break; sleep 0.2; done
cp /proj/Ubuntu2204_Install.sh /tmp/old/
cd "$HOME"; ./ubuntu.sh --check >/dev/null 2>&1 || ./ubuntu.sh --from "$BUNDLE" >/dev/null 2>&1
t "run alone, it fetches the installer from its new place and runs it" env FORGE_UPDATE_RAW=http://127.0.0.1:18765 /tmp/old/Ubuntu2204_Install.sh --check
t "piped, as an updating app runs it, it installs" bash -c "FORGE_UPDATE_RAW=http://127.0.0.1:18765 bash -s -- --from $BUNDLE < /proj/Ubuntu2204_Install.sh && ./ubuntu.sh --check"
t "when the new place cannot be reached it says so and changes nothing" bash -c "! FORGE_UPDATE_RAW=http://127.0.0.1:1 /tmp/old/Ubuntu2204_Install.sh --check 2>/tmp/old.err && grep -q 'could not be downloaded' /tmp/old.err && ./ubuntu.sh --check"
kill $served 2>/dev/null

# Last: taking it off again (this ends with nothing installed).
bash /proj/tests/ubuntu/uninstall.sh | sed '$d'
echo "== done"
