#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
BIN="${1:-$ROOT/target/debug/voin-dev-validator}"
DEVNET_DIR="${2:-/tmp/voin-four-validator-devnet}"
TIMEOUT_SECONDS="${VOIN_DEVNET_TIMEOUT_SECONDS:-120}"
FAULT_DIR="$DEVNET_DIR/fault-one-validator-unavailable"

if [ ! -x "$BIN" ]; then
  echo "development validator binary not found: $BIN" >&2
  exit 2
fi
for i in 1 2 3 4; do
  [ -f "$DEVNET_DIR/validator-$i.toml" ] || { echo "missing validator-$i.toml" >&2; exit 2; }
done

mkdir -p "$FAULT_DIR"
rm -rf "$FAULT_DIR/data"
mkdir -p "$FAULT_DIR/data"

declare -a PIDS=()
cleanup() {
  for pid in "${PIDS[@]:-}"; do kill "$pid" 2>/dev/null || true; done
  for pid in "${PIDS[@]:-}"; do wait "$pid" 2>/dev/null || true; done
}
stop_processes() {
  for pid in "${PIDS[@]:-}"; do kill "$pid" 2>/dev/null || true; done
  for pid in "${PIDS[@]:-}"; do wait "$pid" 2>/dev/null || true; done
  PIDS=()
}
trap cleanup EXIT INT TERM

# Try each possible unavailable validator. Keep the first 3-process set that
# includes the deterministic proposer, so the test isolates quorum tolerance
# rather than accidentally testing a missing proposer/round-change scenario.
selected_victim=""
selected_proposer=""
for victim in 1 2 3 4; do
  stop_processes
  rm -rf "$FAULT_DIR/data" "$FAULT_DIR/logs"
  mkdir -p "$FAULT_DIR/data" "$FAULT_DIR/logs"
  for i in 1 2 3 4; do
    id="validator-$i"
    data="$FAULT_DIR/data/$id"
    mkdir -p "$data"
    sed "s|^data_dir = .*|data_dir = \"$data\"|" "$DEVNET_DIR/$id.toml" > "$FAULT_DIR/$id.toml"
    if [ "$i" -eq "$victim" ]; then
      continue
    fi
    VOIN_DEV_VALIDATOR_ID="$id" "$BIN" "$FAULT_DIR/$id.toml" > "$FAULT_DIR/logs/$id.log" 2>&1 &
    PIDS[$i]=$!
  done

  deadline=$((SECONDS + TIMEOUT_SECONDS))
  bootstrapped=1
  while [ "$SECONDS" -lt "$deadline" ]; do
    bootstrapped=1
    for i in 1 2 3 4; do
      [ "$i" -eq "$victim" ] && continue
      pid="${PIDS[$i]}"
      if ! kill -0 "$pid" 2>/dev/null; then
        echo "validator-$i exited during bootstrap with validator-$victim unavailable" >&2
        cat "$FAULT_DIR/logs/validator-$i.log" >&2
        exit 1
      fi
      grep -q "devnet_validator_bootstrap domain=VOIN-FOUR-PROCESS-DEVNET-ONLY validator_id=validator-$i " "$FAULT_DIR/logs/validator-$i.log" || bootstrapped=0
    done
    [ "$bootstrapped" -eq 1 ] && break
    sleep 1
  done
  if [ "$bootstrapped" -ne 1 ]; then
    echo "FAIL: three live validators did not bootstrap in time." >&2
    exit 1
  fi

  proposer="$(sed -n 's/.* proposer=\([^ ]*\) .*/\1/p' "$FAULT_DIR/logs/validator-$((victim == 1 ? 2 : 1)).log" | tail -n 1)"
  if [ -z "$proposer" ]; then
    echo "FAIL: could not identify deterministic proposer from bootstrap evidence." >&2
    exit 1
  fi
  if [ "$proposer" != "validator-$victim" ]; then
    selected_victim="$victim"
    selected_proposer="$proposer"
    break
  fi
done

if [ -z "$selected_victim" ]; then
  echo "FAIL: could not find a 3-validator subset containing the selected proposer." >&2
  exit 1
fi

echo "fault_matrix_case=one_validator_unavailable victim=validator-$selected_victim proposer=$selected_proposer"
deadline=$((SECONDS + TIMEOUT_SECONDS))
all_committed=0
while [ "$SECONDS" -lt "$deadline" ]; do
  all_committed=1
  for i in 1 2 3 4; do
    [ "$i" -eq "$selected_victim" ] && continue
    pid="${PIDS[$i]}"
    if ! kill -0 "$pid" 2>/dev/null; then
      echo "FAIL: live validator-$i exited before quorum commit." >&2
      cat "$FAULT_DIR/logs/validator-$i.log" >&2
      exit 1
    fi
    grep -q "consensus_commit validator_id=validator-$i height=1 " "$FAULT_DIR/logs/validator-$i.log" || all_committed=0
  done
  [ "$all_committed" -eq 1 ] && break
  sleep 1
done

if [ "$all_committed" -ne 1 ]; then
  echo "FAIL: remaining three validators did not commit with one validator unavailable." >&2
  for i in 1 2 3 4; do
    [ "$i" -eq "$selected_victim" ] && continue
    echo "===== validator-$i =====" >&2
    cat "$FAULT_DIR/logs/validator-$i.log" >&2
  done
  exit 1
fi

extract_value() {
  local file="$1" key="$2"
  sed -n "s/.*$key=\\([^ ]*\\).*/\\1/p" "$file" | tail -n 1
}
reference_hash=""
reference_root=""
evidence_file="$FAULT_DIR/commit-evidence.tsv"
printf 'pid\tvalidator_id\theight\tblock_hash\tstate_root\tdata_dir\n' > "$evidence_file"
declare -A SEEN_PIDS
for i in 1 2 3 4; do
  [ "$i" -eq "$selected_victim" ] && continue
  log="$FAULT_DIR/logs/validator-$i.log"
  id="validator-$i"
  pid="${PIDS[$i]}"
  [ -z "${SEEN_PIDS[$pid]:-}" ] || { echo "FAIL: duplicate process PID." >&2; exit 1; }
  SEEN_PIDS[$pid]=1
  hash="$(extract_value "$log" block_hash)"
  root="$(extract_value "$log" state_root)"
  height="$(sed -n "s/.*consensus_commit validator_id=$id height=\\([0-9]*\\) .*/\\1/p" "$log" | tail -n 1)"
  if [ "$height" != "1" ] || [ -z "$hash" ] || [ -z "$root" ]; then
    echo "FAIL: incomplete commit evidence for $id." >&2
    exit 1
  fi
  if [ -z "$reference_hash" ]; then
    reference_hash="$hash"
    reference_root="$root"
  elif [ "$hash" != "$reference_hash" ] || [ "$root" != "$reference_root" ]; then
    echo "FAIL: remaining validators diverged after one validator became unavailable." >&2
    exit 1
  fi
  printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$pid" "$id" "$height" "$hash" "$root" "$FAULT_DIR/data/$id" >> "$evidence_file"
done

echo "PASS: three independent validators reached 2/3 commit quorum with validator-$selected_victim unavailable."
echo "proposer=$selected_proposer"
echo "block_hash=$reference_hash"
echo "state_root=$reference_root"
echo "Commit evidence: $evidence_file"
echo "Logs: $FAULT_DIR/logs/"
echo "Scope: development-only crash/unavailability test; no production feature enabled."
