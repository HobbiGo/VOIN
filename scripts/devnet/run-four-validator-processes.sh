#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
BIN="${1:-$ROOT/target/debug/voin-validator}"
DEVNET_DIR="${2:-/tmp/voin-four-validator-devnet}"
if [ ! -x "$BIN" ]; then
  echo "validator binary not found: $BIN" >&2
  echo "Build it with: cargo build -p voin-node --bin voin-validator" >&2
  exit 2
fi
if [ ! -d "$DEVNET_DIR" ]; then
  echo "devnet config directory not found: $DEVNET_DIR" >&2
  echo "Run scripts/devnet/generate-four-validator-configs.sh first." >&2
  exit 2
fi

declare -a PIDS
cleanup() {
  for pid in "${PIDS[@]:-}"; do kill "$pid" 2>/dev/null || true; done
  for pid in "${PIDS[@]:-}"; do wait "$pid" 2>/dev/null || true; done
}
trap cleanup EXIT INT TERM

for i in 1 2 3 4; do
  id="validator-$i"
  "$BIN" --serve "$DEVNET_DIR/$id.toml" > "$DEVNET_DIR/$id.log" 2>&1 &
  PIDS[$i]=$!
done

deadline=$((SECONDS + 90))
while [ "$SECONDS" -lt "$deadline" ]; do
  ready=1
  for i in 1 2 3 4; do
    pid="${PIDS[$i]}"
    if ! kill -0 "$pid" 2>/dev/null; then
      echo "validator-$i exited before mesh formation:" >&2
      cat "$DEVNET_DIR/validator-$i.log" >&2
      exit 1
    fi
    count="$(grep -c 'peer_authenticated' "$DEVNET_DIR/validator-$i.log" || true)"
    if [ "$count" -lt 3 ]; then ready=0; fi
  done
  if [ "$ready" -eq 1 ]; then
    echo "PASS: four independent validator processes mutually authenticated all three peers."
    echo "Logs: $DEVNET_DIR/validator-{1,2,3,4}.log"
    echo "NOTE: consensus voting remains disabled in this transport-mesh milestone."
    exit 0
  fi
  sleep 1
done

echo "FAIL: four-node mTLS mesh did not form within 90 seconds." >&2
for i in 1 2 3 4; do
  echo "===== validator-$i =====" >&2
  cat "$DEVNET_DIR/validator-$i.log" >&2
done
exit 1
