#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
BIN="${1:-$ROOT/target/debug/voin-dev-validator}"
DEVNET_DIR="${2:-/tmp/voin-four-validator-devnet}"
MODE="${3:-partition-heal}"
TIMEOUT_SECONDS="${VOIN_DEVNET_TIMEOUT_SECONDS:-180}"
FAULT_DIR="$DEVNET_DIR/network-fault-$MODE"

if [ ! -x "$BIN" ]; then echo "development validator binary not found: $BIN" >&2; exit 2; fi
if ! command -v tc >/dev/null 2>&1; then echo "tc (iproute2) is required for packet fault tests." >&2; exit 2; fi
if [ "$MODE" != "partition-heal" ] && [ "$MODE" != "netem-reorder-delay-duplicate" ]; then
  echo "supported modes: partition-heal | netem-reorder-delay-duplicate" >&2
  exit 2
fi
for i in 1 2 3 4; do
  [ -f "$DEVNET_DIR/validator-$i.toml" ] || { echo "missing validator-$i.toml" >&2; exit 2; }
done

mkdir -p "$FAULT_DIR"
rm -rf "$FAULT_DIR/data" "$FAULT_DIR/logs"
mkdir -p "$FAULT_DIR/data" "$FAULT_DIR/logs"

declare -a PIDS=()
remove_qdisc() { sudo tc qdisc del dev lo root >/dev/null 2>&1 || true; }
cleanup() {
  remove_qdisc
  for pid in "${PIDS[@]:-}"; do kill "$pid" 2>/dev/null || true; done
  for pid in "${PIDS[@]:-}"; do wait "$pid" 2>/dev/null || true; done
}
trap cleanup EXIT INT TERM
remove_qdisc

if [ "$MODE" = "partition-heal" ]; then
  # Isolate all validator TCP traffic before startup, then heal the network.
  sudo tc qdisc replace dev lo root netem loss 100%
else
  # Packet-level stress: TCP preserves byte order; this exercises retransmission
  # and buffering under delay, jitter, packet reordering, and packet duplication.
  sudo tc qdisc replace dev lo root netem delay 120ms 30ms distribution normal reorder 25% 50% duplicate 1%
fi

for i in 1 2 3 4; do
  id="validator-$i"
  data="$FAULT_DIR/data/$id"
  mkdir -p "$data"
  sed "s|^data_dir = .*|data_dir = \"$data\"|" "$DEVNET_DIR/$id.toml" > "$FAULT_DIR/$id.toml"
  VOIN_DEV_VALIDATOR_ID="$id" "$BIN" "$FAULT_DIR/$id.toml" > "$FAULT_DIR/logs/$id.log" 2>&1 &
  PIDS[$i]=$!
done

deadline=$((SECONDS + TIMEOUT_SECONDS))
all_bootstrapped=0
while [ "$SECONDS" -lt "$deadline" ]; do
  all_bootstrapped=1
  for i in 1 2 3 4; do
    if ! kill -0 "${PIDS[$i]}" 2>/dev/null; then
      echo "FAIL: validator-$i exited during network fault test." >&2
      cat "$FAULT_DIR/logs/validator-$i.log" >&2
      exit 1
    fi
    grep -q "devnet_validator_bootstrap domain=VOIN-FOUR-PROCESS-DEVNET-ONLY validator_id=validator-$i " "$FAULT_DIR/logs/validator-$i.log" || all_bootstrapped=0
  done
  [ "$all_bootstrapped" -eq 1 ] && break
  sleep 1
done
if [ "$all_bootstrapped" -ne 1 ]; then echo "FAIL: four validators did not bootstrap." >&2; exit 1; fi

if [ "$MODE" = "partition-heal" ]; then
  echo "fault_matrix_case=network_partition_then_heal partition_seconds=5"
  sleep 5
  remove_qdisc
  echo "network_partition_healed=1"
else
  echo "fault_matrix_case=packet_delay_jitter_reorder_duplicate"
fi

deadline=$((SECONDS + TIMEOUT_SECONDS))
all_committed=0
while [ "$SECONDS" -lt "$deadline" ]; do
  all_committed=1
  for i in 1 2 3 4; do
    if ! kill -0 "${PIDS[$i]}" 2>/dev/null; then
      echo "FAIL: validator-$i exited before convergence." >&2
      cat "$FAULT_DIR/logs/validator-$i.log" >&2
      exit 1
    fi
    grep -q "consensus_commit validator_id=validator-$i height=1 " "$FAULT_DIR/logs/validator-$i.log" || all_committed=0
  done
  [ "$all_committed" -eq 1 ] && break
  sleep 1
done
remove_qdisc

if [ "$all_committed" -ne 1 ]; then
  echo "FAIL: four validators did not converge after network fault mode $MODE." >&2
  for i in 1 2 3 4; do echo "===== validator-$i =====" >&2; cat "$FAULT_DIR/logs/validator-$i.log" >&2; done
  exit 1
fi

extract_value() { local file="$1" key="$2"; sed -n "s/.*$key=\\([^ ]*\\).*/\\1/p" "$file" | tail -n 1; }
reference_hash=""
reference_root=""
evidence_file="$FAULT_DIR/commit-evidence.tsv"
printf 'pid\tvalidator_id\theight\tblock_hash\tstate_root\tdata_dir\n' > "$evidence_file"
for i in 1 2 3 4; do
  id="validator-$i"
  log="$FAULT_DIR/logs/$id.log"
  hash="$(extract_value "$log" block_hash)"
  root="$(extract_value "$log" state_root)"
  height="$(sed -n "s/.*consensus_commit validator_id=$id height=\\([0-9]*\\) .*/\\1/p" "$log" | tail -n 1)"
  if [ "$height" != "1" ] || [ -z "$hash" ] || [ -z "$root" ]; then echo "FAIL: incomplete commit evidence for $id." >&2; exit 1; fi
  if [ -z "$reference_hash" ]; then reference_hash="$hash"; reference_root="$root"
  elif [ "$hash" != "$reference_hash" ] || [ "$root" != "$reference_root" ]; then echo "FAIL: validators diverged under network fault mode $MODE." >&2; exit 1; fi
  printf '%s\t%s\t%s\t%s\t%s\t%s\n' "${PIDS[$i]}" "$id" "$height" "$hash" "$root" "$FAULT_DIR/data/$id" >> "$evidence_file"
done

echo "PASS: four independent validators converged after network fault mode $MODE."
echo "block_hash=$reference_hash"
echo "state_root=$reference_root"
echo "Commit evidence: $evidence_file"
echo "Logs: $FAULT_DIR/logs/"
