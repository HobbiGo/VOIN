#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
BIN="${1:-$ROOT/target/debug/voin-dev-validator}"
DEVNET_DIR="${2:-/tmp/voin-four-validator-devnet}"
TIMEOUT_SECONDS="${VOIN_DEVNET_TIMEOUT_SECONDS:-90}"

if [ ! -x "$BIN" ]; then
  echo "consensus-enabled dev validator binary not found: $BIN" >&2
  echo "Build with: cargo build -p voin-node --bin voin-dev-validator" >&2
  exit 2
fi
if [ ! -f "$DEVNET_DIR/validator-1.toml" ]; then
  echo "configs missing; generate disposable mTLS configs first:" >&2
  echo "scripts/devnet/generate-four-validator-configs.sh $DEVNET_DIR" >&2
  exit 2
fi

# These are disposable local-only identities and independent data directories.
rm -rf "$DEVNET_DIR/data"
mkdir -p "$DEVNET_DIR/data"
for i in 1 2 3 4; do
  mkdir -p "$DEVNET_DIR/data/validator-$i"
  : > "$DEVNET_DIR/validator-$i.log"
done

declare -a PIDS
cleanup() {
  for pid in "${PIDS[@]:-}"; do kill "$pid" 2>/dev/null || true; done
  for pid in "${PIDS[@]:-}"; do wait "$pid" 2>/dev/null || true; done
}
trap cleanup EXIT INT TERM

for i in 1 2 3 4; do
  id="validator-$i"
  VOIN_DEV_VALIDATOR_ID="$id" "$BIN" "$DEVNET_DIR/$id.toml" \
    > "$DEVNET_DIR/$id.log" 2>&1 &
  PIDS[$i]=$!
done

deadline=$((SECONDS + TIMEOUT_SECONDS))
while [ "$SECONDS" -lt "$deadline" ]; do
  all_committed=1
  for i in 1 2 3 4; do
    pid="${PIDS[$i]}"
    if ! kill -0 "$pid" 2>/dev/null; then
      echo "FAIL: validator-$i exited before four-process commit." >&2
      cat "$DEVNET_DIR/validator-$i.log" >&2
      exit 1
    fi
    if ! grep -q 'consensus_commit validator_id=validator-'$i' height=1 ' "$DEVNET_DIR/validator-$i.log"; then
      all_committed=0
    fi
  done
  if [ "$all_committed" -eq 1 ]; then
    break
  fi
  sleep 1
done

if [ "$all_committed" -ne 1 ]; then
  echo "FAIL: four validators did not all report a durable height-1 commit within ${TIMEOUT_SECONDS}s." >&2
  for i in 1 2 3 4; do
    echo "===== validator-$i =====" >&2
    cat "$DEVNET_DIR/validator-$i.log" >&2
  done
  exit 1
fi

extract_value() {
  local file="$1" key="$2"
  sed -n "s/.*$key=\\([^ ]*\\).*/\\1/p" "$file" | tail -n 1
}

reference_hash=""
reference_root=""
evidence_file="$DEVNET_DIR/commit-evidence.tsv"
printf 'pid\tvalidator_id\theight\tblock_hash\tstate_root\tdata_dir\n' > "$evidence_file"
declare -A SEEN_PIDS
for i in 1 2 3 4; do
  log="$DEVNET_DIR/validator-$i.log"
  id="validator-$i"
  pid="${PIDS[$i]}"
  if [ -n "${SEEN_PIDS[$pid]:-}" ]; then
    echo "FAIL: validator processes do not have distinct OS PIDs." >&2
    exit 1
  fi
  SEEN_PIDS[$pid]=1
  if ! grep -q "devnet_validator_bootstrap domain=VOIN-FOUR-PROCESS-DEVNET-ONLY validator_id=$id " "$log"; then
    echo "FAIL: validator-$i bootstrap identity is missing from its process log." >&2
    exit 1
  fi
  hash="$(extract_value "$log" block_hash)"
  root="$(extract_value "$log" state_root)"
  height="$(sed -n "s/.*consensus_commit validator_id=$id height=\\([0-9]*\\) .*/\\1/p" "$log" | tail -n 1)"
  if [ "$height" != "1" ] || [ -z "$hash" ] || [ -z "$root" ]; then
    echo "FAIL: validator-$i commit evidence is incomplete or at an unexpected height." >&2
    exit 1
  fi
  if [ "$i" -eq 1 ]; then
    reference_hash="$hash"
    reference_root="$root"
  elif [ "$hash" != "$reference_hash" ] || [ "$root" != "$reference_root" ]; then
    echo "FAIL: committed block hash or state root diverged." >&2
    echo "validator-$i hash=$hash state_root=$root" >&2
    exit 1
  fi
  printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$pid" "$id" "$height" "$hash" "$root" "$DEVNET_DIR/data/$id" >> "$evidence_file"
done

echo "PASS: four independent validator processes committed height 1."
echo "block_hash=$reference_hash"
echo "state_root=$reference_root"
echo "Commit evidence: $evidence_file"
echo "Each process used its own data directory: $DEVNET_DIR/data/validator-{1,2,3,4}"
echo "Logs: $DEVNET_DIR/validator-{1,2,3,4}.log"
echo "Scope: disposable local devnet only; deterministic ECDSA test keys; one empty-block fixture."
