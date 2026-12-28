#!/bin/bash
# Failure checks that need a real fault: a filesystem that runs out of space.
# Uses bubblewrap to mount a 256 KB filesystem that only this test can see.
set -u
ROOT=$(cd "$(dirname "$0")/.." && pwd)
command -v bwrap >/dev/null || { echo "skipped: bubblewrap (bwrap) is not installed"; exit 0; }
cd "$ROOT" || exit 1
BIN=$(cargo test -p forge-core --no-run --message-format=json 2>/dev/null | python3 -c '
import json, sys
for line in sys.stdin:
    try: m = json.loads(line)
    except ValueError: continue
    if m.get("profile", {}).get("test") and m.get("executable") and m["target"]["name"] == "forge_core": print(m["executable"])
' | tail -1)
[ -x "$BIN" ] || { echo "could not build the core tests"; exit 1; }
D=$(mktemp -d)
bwrap --dev-bind / / --size 262144 --tmpfs "$D" --setenv FORGE_FULL_DISK_DIR "$D" "$BIN" a_full_disk --exact safe::tests::a_full_disk_fails_loudly_and_keeps_what_was_there --nocapture 2>&1 | grep -E "test result|panicked|assert" 
STATUS=${PIPESTATUS[0]}
rmdir "$D" 2>/dev/null
[ "$STATUS" = 0 ] && echo "full disk: saves fail loudly, nothing already saved is lost" || echo "full disk check FAILED"

# The app killed in the middle of saving, many times over, at moments nobody chose.
# After each kill: the text is one whole version, at least the last one reported
# saved; kept versions match their checksums; history has every record reported.
cargo build -q -p forge-core --example crash_writer 2>/dev/null || { echo "could not build the crash writer"; exit 1; }
W="$ROOT/target/debug/examples/crash_writer"
C=$(mktemp -d)
KILLS=${KILLS:-60}; BAD=0; LAST=0
for i in $(seq 1 "$KILLS"); do
  "$W" write "$C" > "$C/out" 2>/dev/null &
  PID=$!
  # Somewhere between at once and 120 ms later.
  sleep "0.$(printf '%03d' $(( (i * 37 + RANDOM) % 120 )))"
  kill -9 "$PID" 2>/dev/null; wait "$PID" 2>/dev/null
  N=$(tail -n 1 "$C/out" 2>/dev/null | tr -cd '0-9'); N=${N:-$LAST}
  [ "$N" -lt "$LAST" ] && N=$LAST
  LAST=$N
  "$W" check "$C" "$N" > "$C/check" 2>&1 || { BAD=$((BAD + 1)); echo "kill $i:"; cat "$C/check"; }
done
tail -n 1 "$C/check"
rm -rf "$C"
[ "$BAD" = 0 ] && echo "killed mid-save $KILLS times: every save reported was whole afterwards, nothing damaged" || { echo "kill-mid-save check FAILED ($BAD of $KILLS)"; STATUS=1; }
exit "$STATUS"
