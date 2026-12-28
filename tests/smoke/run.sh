#!/usr/bin/env bash
# A short check of the real app that needs nothing but the app itself: it starts
# on empty data, a chapter is written, studied and graded, and what was typed is
# on disk afterwards. It runs on Linux (on a private display) and on macOS, on
# this computer and on GitHub's machines.
#   tests/smoke/run.sh              build a test copy and check it
#   SMOKE_BIN=<test build> tests/smoke/run.sh
#   SMOKE_DISPLAY=sway     Wayland alone, under sway (the default on Linux)
#   SMOKE_DISPLAY=sway-x   sway with XWayland, as a sway session usually has it
#   SMOKE_DISPLAY=i3       X11 alone, under i3
#   SMOKE_DISPLAY=all      each of the three in turn
# On macOS and on Windows (from Git Bash) it uses the desktop that is there.
# Nothing outside its own work folder is read or written: the data, the settings,
# the display and the key store it uses are throwaway ones.
set -u
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
SRC=$ROOT/tests/smoke
TOP=${SMOKE_DIR:-$(mktemp -d)}
if [ -n "${SMOKE_BIN:-}" ]; then BIN=$SMOKE_BIN; else
  (cd "$ROOT" && cargo build -q) || { echo "build failed"; exit 1; }
  BIN=$ROOT/target/debug/mr_forge_fire
fi
MODE=${SMOKE_DISPLAY:-sway}
if [ "$MODE" = all ] && [ "$(uname -s)" != Darwin ]; then
  status=0
  for m in sway sway-x i3; do
    SMOKE_DISPLAY=$m SMOKE_BIN=$BIN SMOKE_DIR=$TOP/$m "$0" || status=1
  done
  exit $status
fi
W=$TOP
rm -rf "$W/data" "$W/config" "$W/home" "$W"/report*.jsonl "$W/clipboard.txt"; mkdir -p "$W/config" "$W/home"
export FORGE_DATA=$W/data XDG_CONFIG_HOME=$W/config FORGE_KEYRING_SERVICE=mr_forge_fire_e2e
export GIT_AUTHOR_NAME=smoke GIT_AUTHOR_EMAIL=smoke@example.invalid GIT_COMMITTER_NAME=smoke GIT_COMMITTER_EMAIL=smoke@example.invalid
unset ANTHROPIC_API_KEY
PIDS=()
WHERE=
paste_cmd() { :; }
case "$(uname -s)" in
  Darwin)
    # Settings live under the home folder on macOS: a throwaway one.
    export HOME=$W/home
    WHERE="macOS $(sw_vers -productVersion 2>/dev/null)"
    MODE=macos
    paste_cmd() { pbpaste; } ;;
  MINGW*|MSYS*|CYGWIN*)
    # Windows, from Git Bash: the desktop the session has. Paths go to the app in the
    # form Windows reads, and this computer's own files go to a named throwaway folder.
    W=$(cygpath -m "$W")
    export FORGE_DATA=$W/data FORGE_LOCAL=$W/config/mr_forge_fire FORGE_SHORTCUT_DIR=$W/home
    WHERE="Windows $(cmd //c ver 2>/dev/null | tr -d '\r' | grep -o '[0-9][0-9.]*' | head -1)"
    MODE=windows
    paste_cmd() { powershell -NoProfile -Command Get-Clipboard | tr -d '\r'; } ;;
  *)
    export XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}
    # No session folder on this machine (a bare CI runner): a private one.
    if [ ! -d "$XDG_RUNTIME_DIR" ] || [ ! -w "$XDG_RUNTIME_DIR" ]; then export XDG_RUNTIME_DIR=$W/run; mkdir -p "$XDG_RUNTIME_DIR"; chmod 700 "$XDG_RUNTIME_DIR"; fi
    unset GDK_BACKEND
    case "$MODE" in
      i3)
        command -v Xvfb >/dev/null && command -v i3 >/dev/null || { echo "skipped ($MODE): Xvfb and i3 are not installed"; exit 0; }
        # An X server of its own, with i3 on it; no Wayland anywhere.
        exec 3>"$W/xdisplay"
        WAYLAND_DISPLAY= Xvfb -displayfd 3 -screen 0 1400x900x24 -nolisten tcp >"$W/x.log" 2>&1 &
        PIDS+=($!)
        for _ in $(seq 1 50); do sleep 0.1; [ -s "$W/xdisplay" ] && break; done
        exec 3>&-
        [ -s "$W/xdisplay" ] || { kill "${PIDS[@]}" 2>/dev/null; echo "no X display"; exit 1; }
        export DISPLAY=:$(cat "$W/xdisplay")
        unset WAYLAND_DISPLAY
        printf 'font pango:monospace 8\ndefault_border none\n' > "$W/i3.conf"
        i3 -c "$W/i3.conf" >"$W/i3.log" 2>&1 &
        PIDS+=($!)
        sleep 0.8
        WHERE="i3 on X11"
        paste_cmd() { xclip -o -selection clipboard; } ;;
      sway|sway-x)
        command -v sway >/dev/null || { echo "skipped ($MODE): sway is not installed"; exit 0; }
        if [ "$MODE" = sway-x ]; then
          command -v Xwayland >/dev/null || { echo "skipped ($MODE): Xwayland is not installed"; exit 0; }
          printf 'output HEADLESS-1 resolution 1400x900\ndefault_border none\nxwayland enable\nexec sh -c '"'"'echo "$DISPLAY" > %s/xdisplay'"'"'\n' "$W" > "$W/sway.conf"
        else
          printf 'output HEADLESS-1 resolution 1400x900\ndefault_border none\nxwayland disable\n' > "$W/sway.conf"
        fi
        before=$(ls "$XDG_RUNTIME_DIR" | grep -E '^wayland-[0-9]+$')
        WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman WAYLAND_DISPLAY= DISPLAY= sway -c "$W/sway.conf" >"$W/sway.log" 2>&1 &
        PIDS+=($!)
        WD=
        for _ in $(seq 1 50); do
          sleep 0.1
          WD=$(comm -13 <(echo "$before") <(ls "$XDG_RUNTIME_DIR" | grep -E '^wayland-[0-9]+$') | head -1)
          [ -n "$WD" ] && break
        done
        [ -n "$WD" ] || { kill "${PIDS[@]}" 2>/dev/null; echo "no headless display"; exit 1; }
        sleep 0.5
        export WAYLAND_DISPLAY=$WD WEBKIT_DISABLE_DMABUF_RENDERER=1
        if [ "$MODE" = sway-x ]; then
          # Both displays, as a sway session has them: the app then draws through XWayland.
          for _ in $(seq 1 50); do [ -s "$W/xdisplay" ] && break; sleep 0.1; done
          export DISPLAY=$(cat "$W/xdisplay" 2>/dev/null)
          [ -n "$DISPLAY" ] || { kill "${PIDS[@]}" 2>/dev/null; echo "sway gave no X display"; exit 1; }
          WHERE="sway with XWayland"
        else
          export DISPLAY=
          WHERE="sway, Wayland alone"
        fi
        paste_cmd() { wl-paste -n; } ;;
      *) echo "unknown SMOKE_DISPLAY: $MODE"; exit 1 ;;
    esac ;;
esac
# run <name> <flow>: one start of the app on the same data.
run() {
  cat "$ROOT/tests/e2e/lib.js" "$SRC/$2" > "$W/$1.js"
  FORGE_DEBUG_JS=$W/$1.js FORGE_DEBUG_OUT=$W/report-$1.jsonl "$BIN" >"$W/app-$1.log" 2>&1 &
  local app=$!
  for _ in $(seq 1 ${SMOKE_LIMIT:-360}); do
    grep -q '"step":"done"' "$W/report-$1.jsonl" 2>/dev/null && break
    kill -0 $app 2>/dev/null || break
    sleep 0.5
  done
  # What a copy in the editor put on the system clipboard, while the app still holds it.
  [ "$1" = first ] && paste_cmd > "$W/clipboard.txt" 2>/dev/null
  if [ "$(uname -s)" = Darwin ]; then screencapture -x "$W/$1.png" 2>/dev/null
  elif [ -n "${WAYLAND_DISPLAY:-}" ] && command -v grim >/dev/null; then grim "$W/$1.png" 2>/dev/null
  elif command -v import >/dev/null; then import -window root "$W/$1.png" 2>/dev/null; fi
  # On Windows the app is stopped with its web view and editors (they are its children and
  # would otherwise outlive it for a moment, holding the web view's folder the next start needs).
  case "$(uname -s)" in MINGW*|MSYS*|CYGWIN*)
    local winpid; winpid=$(cat "/proc/$app/winpid" 2>/dev/null)
    [ -n "$winpid" ] && taskkill //PID "$winpid" //T //F >/dev/null 2>&1
    sleep 5 ;;
  esac
  kill $app 2>/dev/null; sleep 0.6
  kill -9 $app 2>/dev/null
}
run first flow_smoke.js
# A second start on the same data: everything written is still there.
run second flow_again.js
for (( i=${#PIDS[@]}-1; i>=0; i-- )); do kill "${PIDS[$i]}" 2>/dev/null; done
echo "== smoke on $WHERE"
PY=$(command -v python3 || command -v python)
"$PY" "$SRC/check.py" "$W" "$BIN" "$MODE"
STATUS=$?
echo "work folder: $W"
exit $STATUS
