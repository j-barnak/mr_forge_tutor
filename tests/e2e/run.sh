#!/bin/bash
# End-to-end check of the real app: a private headless display, throwaway data
# folders made by importing Sample/BookDojo, real Neovim panes, scripted keys.
# Nothing outside the work folder is touched: the tutor and Anki are local
# stand-ins (tests/e2e/mock.py), and no real API key or keyring is used.
#   tests/e2e/run.sh          run and check
#   KEEP=1 tests/e2e/run.sh   also keep screenshots in the work folder
set -u
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
W=${E2E_DIR:-$(mktemp -d)}
# On Windows there is one desktop and no private displays: each app is a window on it, with
# its data, settings and web view files in its own folder. Paths are given the Windows way.
WIN=
case "$(uname -s)" in MINGW*|MSYS*|CYGWIN*)
  WIN=1; ROOT=$(cygpath -m "$ROOT"); mkdir -p "$W"; W=$(cygpath -m "$W")
  export PYTHONUTF8=1
  # A window behind another keeps running at full speed.
  export WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--disable-features=CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows --disable-renderer-backgrounding --disable-background-timer-throttling" ;;
esac
PY=$(command -v python3 || command -v python)
# E2E_SLOW=2 doubles every pause in the flows, E2E_SLOW_PERCENT=150 makes them half as long again: for slow computers.
SLOW_PERCENT=${E2E_SLOW_PERCENT:-$(( ${E2E_SLOW:-1} * 100 ))}
# stop <pid> [hard]: end an app this run started, with its web view and editors.
stop() {
  if [ -n "$WIN" ]; then
    local winpid; winpid=$(cat "/proc/$1/winpid" 2>/dev/null)
    [ -n "$winpid" ] && taskkill //PID "$winpid" //T //F >/dev/null 2>&1
  fi
  if [ -n "${2:-}" ]; then kill -9 "$1" 2>/dev/null; else kill "$1" 2>/dev/null; fi
}
rm -rf "$W"/w "$W"/r "$W"/e "$W"/h "$W"/n "$W"/m "$W"/a "$W"/b "$W"/c "$W"/a2 "$W"/a3 "$W"/d "$W"/d2 "$W"/deep-* "$W"/*.jsonl "$W"/*.png; mkdir -p "$W"
[ -z "$WIN" ] && export XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}
# The suite starts from an imported study folder: the author's own where it is at hand,
# and otherwise (CI, any other computer) the made-up one in the repository, which has the
# same shape (tests/e2e/fixture/make.py writes it).
SAMPLE=${E2E_SAMPLE:-$ROOT/Sample/BookDojo}
if [ ! -d "$SAMPLE" ]; then
  SAMPLE=$ROOT/tests/e2e/fixture/BookDojo
  echo "Sample/BookDojo is not here: starting from the made-up study folder"
fi
# E2E_BIN=<test build> runs that copy instead of building one (used where there is no toolchain).
if [ -n "${E2E_BIN:-}" ]; then BIN=$E2E_BIN; else
  cd "$ROOT" && cargo build -q 2>/dev/null || { echo "build failed"; exit 1; }
  BIN=$ROOT/target/debug/mr_forge_fire
fi
[ -n "$WIN" ] && BIN=$(cygpath -m "$BIN")
PORT=$((20000 + RANDOM % 20000))
"$PY" "$ROOT/tests/e2e/mock.py" $PORT "$W/mock.jsonl" & MOCK=$!
printf 'output HEADLESS-1 resolution 1400x900\ndefault_border none\n' > "$W/sway.conf"
# A private headless display. Sets WD to its name and adds its process to SWAYS.
SWAYS=
display() {
  if [ -n "$WIN" ]; then WD=desktop; return; fi
  local before after
  before=$(ls "$XDG_RUNTIME_DIR" | grep -E '^wayland-[0-9]+$')
  WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman WAYLAND_DISPLAY= DISPLAY= sway -c "$W/sway.conf" >>"$W/sway.log" 2>&1 &
  SWAYS="$SWAYS $!"
  WD=
  for _ in $(seq 1 30); do
    sleep 0.1
    after=$(ls "$XDG_RUNTIME_DIR" | grep -E '^wayland-[0-9]+$')
    WD=$(comm -13 <(echo "$before") <(echo "$after") | head -1)
    [ -n "$WD" ] && break
  done
  sleep 0.6
}
display
SWAY=$SWAYS
[ -z "$WD" ] && { kill $SWAY $MOCK; echo "no headless display (is sway installed?)"; exit 1; }
MAIN_WD=$WD

# session <name> <flow file> <anki url> <api key> [remote to join instead of importing] [whose data to use]
# The name is where the report and log go. With a sixth argument the session
# runs on data an earlier session left behind (a later start of the same computer).
session() {
  local D=$W/$1 DATA=$W/${6:-$1}
  mkdir -p "$D" "$DATA/config"
  export FORGE_DATA=$DATA/data XDG_CONFIG_HOME=$DATA/config FORGE_KEYRING_SERVICE=mr_forge_fire_e2e
  local BASE=http://127.0.0.1:$PORT
  [ -n "${PROBE_REAL:-}" ] && { export FORGE_KEYRING_SERVICE=mr_forge_fire; BASE=; }
  # On Windows the per-computer folder and the Start Menu are named outright.
  [ -n "$WIN" ] && export FORGE_LOCAL=$DATA/config/mr_forge_fire FORGE_SHORTCUT_DIR=$DATA/start-menu
  local REMOTE=${5:-$DATA/remote.git}
  if [ -z "${5:-}" ] && [ -z "${6:-}" ]; then
    "$BIN" import "$SAMPLE" >/dev/null || return 1
    "$PY" - "$DATA/data/config.json" "$3" <<'PY'
import json, sys
p = sys.argv[1]; c = json.load(open(p)); c["anki_url"] = sys.argv[2]; json.dump(c, open(p, "w"), indent=2)
PY
    git init -q --bare -b main "$DATA/remote.git"
  fi
  # Something to arrange in the data before this app opens it.
  declare -F "before_$1" >/dev/null && "before_$1" "$DATA"
  { echo "window.FORGE_E2E_REMOTE = \"$REMOTE\"; window.FORGE_SLOW = $SLOW_PERCENT / 100;"; echo "${FLOW_HEAD:-}"; cat "$ROOT/tests/e2e/lib.js" "$ROOT/tests/e2e/$2"; } > "$D/flow.js"
  WAYLAND_DISPLAY=$WD DISPLAY= GDK_BACKEND=wayland WEBKIT_DISABLE_DMABUF_RENDERER=1 \
    ANTHROPIC_API_KEY=$4 FORGE_API_BASE=$BASE \
    FORGE_DEBUG_JS=$D/flow.js FORGE_DEBUG_OUT=$D/report.jsonl "$BIN" >"$D/app.log" 2>&1 &
  local APP=$! hooked=
  for i in $(seq 1 $(( ${LIMIT:-400} * SLOW_PERCENT / 100 ))); do
    grep -q '"step":"done"' "$D/report.jsonl" 2>/dev/null && break
    kill -0 $APP 2>/dev/null || break
    # A flow can ask to be killed outright, the way a crash or a power cut would end it.
    if grep -q '"step":"kill-now"' "$D/report.jsonl" 2>/dev/null; then
      local kids; kids=$(pgrep -P $APP 2>/dev/null)
      stop $APP hard; sleep 0.3
      [ -n "$kids" ] && kill $kids 2>/dev/null
      echo killed > "$D/killed"
      break
    fi
    # Something to do from outside while this app has the data open.
    if [ -z "$hooked" ] && [ -s "$D/report.jsonl" ] && declare -F "during_$1" >/dev/null; then hooked=1; "during_$1" "$D"; fi
    [ -n "${KEEP:-}" ] && [ $((i % 8)) = 0 ] && WAYLAND_DISPLAY=$WD grim "$W/$1-$((i / 8)).png" 2>/dev/null
    sleep 0.5
  done
  pgrep -P $APP -x nvim 2>/dev/null | wc -l > "$D/editors.count"
  stop $APP; sleep 0.4
}
# PROBE=<flow file> runs just that flow in session a (or PROBE_AS) and skips the checks.
if [ -n "${PROBE:-}" ]; then
  cp "$PROBE" "$ROOT/tests/e2e/.probe.js"
  # PROBE_TUTOR=1 gives the probe the stand-in tutor and Anki. PROBE_REAL=1 gives it the
  # real tutor instead, with the key this computer keeps: a look by hand at the real
  # thing, on the made-up data, never part of the suite.
  if [ -n "${PROBE_REAL:-}" ]; then session a .probe.js http://127.0.0.1:$PORT ""
  elif [ -n "${PROBE_TUTOR:-}" ]; then session a .probe.js http://127.0.0.1:$PORT test-key; else session "${PROBE_AS:-a}" .probe.js http://127.0.0.1:9 ""; fi
  rm -f "$ROOT/tests/e2e/.probe.js"
  kill $SWAY $MOCK 2>/dev/null
  echo "work folder: $W"
  exit 0
fi
# The deep lanes: every editor state against every operation, every pair of pane
# actions, and seeded random walks. Each lane is its own window on its own display
# with its own data, so they run side by side with the sessions below.
#   QUICK=1      leave them out          DEEP_ONLY=1   run only them
#   FUZZ_SEEDS="5 6 7" FUZZ_STEPS=2000   other walks, longer walks
LANES=
lane() {
  local name=$1 flow=$2 head=$3
  # The lane's folder exists from here on, so a lane that never got a display
  # shows up as a failed check instead of going missing.
  mkdir -p "$W/$name"
  # LANES_AT_ONCE=<n>: no more than n lanes run side by side (for computers with few cores).
  if [ -n "${LANES_AT_ONCE:-}" ]; then
    while :; do
      local alive=0 p
      for p in $LANES; do kill -0 "$p" 2>/dev/null && alive=$((alive + 1)); done
      [ "$alive" -lt "$LANES_AT_ONCE" ] && break
      sleep 2
    done
  fi
  display
  [ -z "$WD" ] && display
  [ -z "$WD" ] && display
  [ -z "$WD" ] && return
  # A fourth word gives the lane the stand-in tutor and Anki; without it there is neither.
  local anki=http://127.0.0.1:9 api_key=""
  [ -n "${4:-}" ] && { anki=http://127.0.0.1:$PORT; api_key=test-key; }
  ( FLOW_HEAD="$head ${DEEP_HEAD:-}"; LIMIT=${DEEP_LIMIT:-4000}; session "$name" "$flow" "$anki" "$api_key" ) &
  LANES="$LANES $!"
}
# Every item of every right-click menu, each change by command, every refusal.
[ -z "${DEEP_ONLY:-}" ] && { lane m flow_menu.js ""; lane look flow_look.js "" tutor; WD=$MAIN_WD; }
# History that another computer wrote with a later version of the app: two records
# of kinds this build has never heard of, in the old line format and the sealed one.
# And one record that really is damaged, to tell the two apart.
before_n() {
  "$PY" - "$1/data/log/later-computer.jsonl" <<'PY'
import sys, zlib
def crc32c(data):
    crc = 0xFFFFFFFF
    for b in data:
        crc ^= b
        for _ in range(8):
            crc = (crc >> 1) ^ (0x82F63B78 if crc & 1 else 0)
    return crc ^ 0xFFFFFFFF
old = '{"id":"later-1","at":"2027-03-01T10:00:00Z","device":"later-computer","type":"shelf_colour","path":"OS","colour":"red"}'
body = '{"id":"later-2","at":"2027-03-01T10:01:00Z","device":"later-computer","v":3,"type":"reading_plan","days":[1,2,3]'
sealed = body + ',"crc":"%08x"}' % crc32c(body.encode())
spoiled = '{"id":"later-3","at":"2027-03-01T10:02:00Z","device":"later-computer","v":1,"type":"goal_mastered","goal":"g","crc":"00000000"}'
open(sys.argv[1], "w").write("\n".join([old, sealed, spoiled]) + "\n")
PY
  cp "$1/data/log/later-computer.jsonl" "$1/later-before.jsonl"
  cat "$1"/data/log/*.jsonl > "$1/log-before.jsonl"
}
if [ -z "${QUICK:-}" ]; then
  # A display server offers at most 32 displays, and the desktop this runs on has its own: 28 lanes at most.
  ED=${ED_SHARDS:-17}; PN=${PANE_SHARDS:-6}
  # ED_ONLY / PANE_ONLY name the shards to run here, when the rest run elsewhere (CI splits them over jobs).
  for i in ${ED_ONLY-$(seq 0 $((ED - 1)))}; do lane "deep-e$i" flow_editor.js "window.FORGE_SHARD=[$i,$ED];"; done
  for i in ${PANE_ONLY-$(seq 0 $((PN - 1)))}; do lane "deep-p$i" flow_panes.js "window.FORGE_SHARD=[$i,$PN];"; done
  for seed in ${FUZZ_SEEDS-11 22 33}; do lane "deep-f$seed" flow_fuzz.js "window.FORGE_SEED=$seed; window.FORGE_STEPS=${FUZZ_STEPS:-300};"; done
  # The same walk with a tutor that answers: asking, grading, switching and leaving, in any order.
  for seed in ${TUTOR_SEEDS-44 55}; do lane "deep-ft$seed" flow_fuzz.js "window.FORGE_SEED=$seed; window.FORGE_STEPS=${FUZZ_STEPS:-300};" tutor; done
  WD=$MAIN_WD
fi
if [ -n "${DEEP_ONLY:-}" ]; then
  wait $LANES
  kill $SWAYS $MOCK 2>/dev/null
  "$PY" "$ROOT/tests/e2e/check_deep.py" "$W"
  STATUS=$?
  echo "work folder: $W"
  exit $STATUS
fi
session a flow.js http://127.0.0.1:9 ""
session b flow_tutor.js http://127.0.0.1:$PORT test-key
session c flow_join.js http://127.0.0.1:9 "" "$W/a/remote.git"

# What the first computer held when its first session ended, for the checks of that session.
cp -r "$W/a/data" "$W/a/data-first"

# The first computer again. Meanwhile the second one changed a line and synced;
# here the same line was changed too, without syncing.
"$PY" - "$W/a/data/chapters/e2e-chapter/MASTERY.md" <<'PY'
import sys
p = sys.argv[1]; lines = open(p).read().rstrip("\n").split("\n")
lines[-1] = "- Edited on the first computer?"
open(p, "w").write("\n".join(lines) + "\n")
PY
session a2 flow_sync.js http://127.0.0.1:9 "" "" a

# It was killed mid-typing. Before the next start: the settings file is cut
# off, the history file ends in a torn record, and a safety copy of unsaved
# topics is waiting.
"$PY" - "$W/a" <<'PY'
import glob, os, sys
root = sys.argv[1]
cfg = os.path.join(root, "data", "config.json")
open(cfg, "w").write(open(cfg).read()[:40])
device = open(os.path.join(root, "config", "mr_forge_fire", "device")).read().strip()
log = os.path.join(root, "data", "log", device + ".jsonl")
raw = open(log, "rb").read()
open(log, "wb").write(raw[:-25])
topics = os.path.join(root, "data", "chapters", "e2e-chapter", "MASTERY.md")
name = "".join(c if c.isalnum() or c == "." else "_" for c in topics)
drafts = os.path.join(root, "config", "mr_forge_fire", "drafts")
os.makedirs(drafts, exist_ok=True)
open(os.path.join(drafts, name), "w").write(open(topics).read().rstrip("\n") + "\n- Recovered from the safety copy?\n")
# The same for the chapter text: unsaved text is waiting too.
text = os.path.join(root, "data", "chapters", "e2e-chapter", "EXCERPT.md")
name = "".join(c if c.isalnum() or c == "." else "_" for c in text)
open(os.path.join(drafts, name), "w").write(open(text).read().rstrip("\n") + "\nRecovered chapter text.\n")
# And a finished chapter lost its text behind the app's back: only its heading is left.
lost = sorted(d for d in os.listdir(os.path.join(root, "data", "chapters")) if d not in ("e2e-chapter", "comparch-14-2-transistors"))[0]
path = os.path.join(root, "data", "chapters", lost, "EXCERPT.md")
head = open(path).read().split("\n")[0]
open(path, "w").write(head + "\n")
open(os.path.join(root, "broken-pair"), "w").write(lost + "\n" + head.lstrip("# ").strip())
# Another chapter's topics are gone altogether, and a third's are cut to nothing.
others = sorted(d for d in os.listdir(os.path.join(root, "data", "chapters")) if d not in ("e2e-chapter", "comparch-14-2-transistors", lost))
gone, cut = others[0], others[1]
keep = {}
for c in (gone, cut):
    keep[c] = open(os.path.join(root, "data", "chapters", c, "MASTERY.md")).read()
os.remove(os.path.join(root, "data", "chapters", gone, "MASTERY.md"))
open(os.path.join(root, "data", "chapters", cut, "MASTERY.md"), "w").close()
import json
json.dump({"gone": gone, "cut": cut, "texts": keep, "lost_text": open(os.path.join(root, "data-first", "chapters", lost, "EXCERPT.md")).read() if os.path.exists(os.path.join(root, "data-first", "chapters", lost, "EXCERPT.md")) else ""}, open(os.path.join(root, "lost-topics.json"), "w"))
PY
# While it runs, a second copy and a command-line import are tried on the same data.
during_a3() {
  "$BIN" import "$SAMPLE" > "$1/second-import.log" 2>&1; echo $? > "$1/second-import.status"
  WAYLAND_DISPLAY=$WD DISPLAY= GDK_BACKEND=wayland WEBKIT_DISABLE_DMABUF_RENDERER=1 "$BIN" > "$1/second-copy.log" 2>&1 &
  local second=$!; sleep 3; stop $second
}
session a3 flow_recover.js http://127.0.0.1:9 "" "" a
# Books, sections, chapters. Then, before the next start, a move is left half done:
# the log says where the chapter is, its file still carries the old place.
session d flow_tree.js http://127.0.0.1:9 ""
"$PY" - "$W/d/data/chapters/tree-chapter-one/MASTERY.md" <<'PY'
import re, sys
p = sys.argv[1]; t = open(p).read()
open(p + ".before", "w").write(t)
open(p, "w").write(re.sub(r"^Tags:.*$", "Tags: Somewhere::Else", t, count=1, flags=re.M))
PY
mv "$W/d/data/chapters/tree-chapter-one/MASTERY.md.before" "$W/d/tags-before"
session d2 flow_tree2.js http://127.0.0.1:9 "" "" d
# History from a later version on disk (arranged by before_n above).
session n flow_newer.js http://127.0.0.1:9 ""
# The Home page, one click to a chapter, and the prompt's Tab and Enter.
session h flow_home.js http://127.0.0.1:9 ""
# Two sessions that start from nothing (a remote of their own means no import).
session r flow_readback.js http://127.0.0.1:9 "" "$W/r/none.git"
session e flow_method.js http://127.0.0.1:9 "" "$W/e/none.git"
# Work in progress by default, a save that syncs by itself, every way of closing a pane, the to-do list.
LIMIT=1200 session w flow_new.js http://127.0.0.1:9 ""
# A drill from its first question to the end of its round, without a tutor and with one:
# a written answer is graded and never dropped, a lone topic is not asked over and over,
# plain /drill stays in the open chapter, /stop ends it, /clear empties the pane.
LIMIT=1100 session k flow_drill.js http://127.0.0.1:9 ""
LIMIT=1100 session kt flow_drill.js http://127.0.0.1:$PORT test-key
# Anki, one card at a time with the tutor; a cloze; sync; what keeps lapsing there.
# (Its own address and key on the stand-ins, so its requests can be told from the tutor session's.)
session ak flow_anki.js http://127.0.0.1:$PORT/ak test-key-ak
# Every way of asking, then every way of asking for the next question, an answer written in between.
LIMIT=2400 session kp flow_pairs.js http://127.0.0.1:9 ""
[ -n "$LANES" ] && wait $LANES
kill $SWAYS $MOCK 2>/dev/null
unset FORGE_DATA XDG_CONFIG_HOME FORGE_KEYRING_SERVICE FORGE_LOCAL FORGE_SHORTCUT_DIR
"$PY" "$ROOT/tests/e2e/check.py" "$W" "$BIN"
STATUS=$?
echo "work folder: $W"
exit $STATUS
