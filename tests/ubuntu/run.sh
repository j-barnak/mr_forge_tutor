#!/usr/bin/env bash
# Check the install and the app itself on clean Ubuntu releases, in containers.
#   tests/ubuntu/run.sh                 22.04, 24.04 and 26.04
#   tests/ubuntu/run.sh 22.04           one release
#   GUI=0 tests/ubuntu/run.sh           the install checks only, without the GUI suite
#   INSIDE=update.sh tests/ubuntu/run.sh   the app updating itself from the real release page (needs the network)
# Uses Docker if it is there, otherwise Podman. Nothing outside the containers
# and the project's own dist/ and target/ folders is touched.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
ENGINE=${ENGINE:-$(command -v docker || command -v podman || true)}
[ -n "$ENGINE" ] || { echo "skipped: neither docker nor podman is installed"; exit 0; }
RELEASES=${*:-22.04 24.04 26.04}
OUT=${UBUNTU_OUT:-$ROOT/target/ubuntu}
mkdir -p "$OUT/cargo-target" "$OUT/cargo-registry"

echo "== building the bundle on Ubuntu 22.04"
"$ENGINE" build -q -t forge-build -f "$ROOT/tests/ubuntu/Dockerfile.build" "$ROOT/tests/ubuntu"
# The sources are mounted read-only; the build goes to a folder of its own.
"$ENGINE" run --rm -e CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-}" \
  -v "$ROOT":/src:ro -v "$OUT/cargo-target":/target -v "$OUT/cargo-registry":/opt/cargo/registry \
  -v "$OUT":/out forge-build bash -ec '
    rm -rf /tmp/w && mkdir /tmp/w && cd /src
    tar --exclude=./target --exclude=./dist --exclude=./Sample --exclude=./.git -cf - . | tar -xf - -C /tmp/w
    cd /tmp/w
    export CARGO_TARGET_DIR=/target
    [ -n "$CARGO_BUILD_JOBS" ] || unset CARGO_BUILD_JOBS
    scripts/package.sh >/dev/null
    cp dist/mr-forge-fire-linux-x86_64.tar.gz /out/
    cargo build -q
    cp /target/debug/mr_forge_fire /out/mr_forge_fire-debug
  '
echo "   bundle: $OUT/mr-forge-fire-linux-x86_64.tar.gz"

status=0
for v in $RELEASES; do
  echo "== Ubuntu $v"
  "$ENGINE" build -q --build-arg UBUNTU="$v" -t "forge-test-$v" -f "$ROOT/tests/ubuntu/Dockerfile.test" "$ROOT/tests/ubuntu"
  SAMPLE=()
  [ -d "$ROOT/Sample/BookDojo" ] && SAMPLE=(-v "$ROOT/Sample":/proj-sample:ro)
  "$ENGINE" run --rm \
    -v "$ROOT":/proj:ro -v "$OUT":/out:ro "${SAMPLE[@]}" \
    -e GUI="${GUI:-1}" -e UBUNTU="$v" \
    "forge-test-$v" bash "/proj/tests/ubuntu/${INSIDE:-inside.sh}" 2>&1 | tee "$OUT/ubuntu-$v.log" | grep -E '^(ok|FAIL|==|  )' || true
  if grep -q '^FAIL' "$OUT/ubuntu-$v.log" || ! grep -q '^== done' "$OUT/ubuntu-$v.log"; then status=1; echo "Ubuntu $v: FAILED (log: $OUT/ubuntu-$v.log)"; else echo "Ubuntu $v: passed"; fi
done
exit $status
