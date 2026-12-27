#!/bin/bash
set -euo pipefail

# Build ARM64 release binary in Docker and optionally deploy to TrimUI Brick over SSH.
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
IMAGE="domtracker-aarch64"

if [[ "${1:-}" != "--no-build" ]]; then
  docker build -t "$IMAGE" "$ROOT/tools/brick"
  docker run --rm -u "$(id -u):$(id -g)" \
    -v "$ROOT:/src" -w /src \
    -e CARGO_HOME=/tmp/cargo \
    "$IMAGE" \
    cargo build --release --target aarch64-unknown-linux-gnu
fi

BIN="$ROOT/target/aarch64-unknown-linux-gnu/release/domtracker"
echo "Built: $BIN"

if [[ -n "${BRICK_HOST:-}" ]]; then
  PASS="${BRICK_PASS:-linux}"
  sshpass -p "$PASS" ssh -o StrictHostKeyChecking=no "root@$BRICK_HOST" \
    "mkdir -p /userdata/roms/ports/domtracker"
  sshpass -p "$PASS" scp -o StrictHostKeyChecking=no "$BIN" \
    "root@$BRICK_HOST:/userdata/roms/ports/domtracker/domtracker-aarch64"
  sshpass -p "$PASS" scp -o StrictHostKeyChecking=no "$ROOT/tools/brick/DomTracker.sh" \
    "root@$BRICK_HOST:/userdata/roms/ports/DomTracker.sh"
  echo "Deployed to $BRICK_HOST:/userdata/roms/ports/domtracker/"
fi
