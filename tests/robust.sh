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
exit "$STATUS"
