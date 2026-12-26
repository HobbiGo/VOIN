#!/usr/bin/env bash
set -euo pipefail

# Generate disposable mTLS identities and four independent TOML configs.
# Never use this PKI or these keys outside an isolated local development net.
OUT_DIR="${1:-/tmp/voin-four-validator-devnet}"
mkdir -p "$OUT_DIR/pki"
OUT_DIR="$(cd "$OUT_DIR" && pwd)"
PKI="$OUT_DIR/pki"
umask 077

openssl req -x509 -newkey rsa:3072 -nodes -sha256 -days 7 \
  -subj "/CN=VOIN disposable devnet CA" \
  -addext "basicConstraints=critical,CA:TRUE" \
  -addext "keyUsage=critical,keyCertSign,cRLSign" \
  -keyout "$PKI/ca.key" -out "$PKI/ca.crt" >/dev/null 2>&1

declare -a FINGERPRINTS
for i in 1 2 3 4; do
  id="validator-$i"
  openssl req -new -newkey rsa:3072 -nodes -sha256 \
    -subj "/CN=$id" \
    -keyout "$PKI/$id.key" -out "$PKI/$id.csr" >/dev/null 2>&1
  cat > "$PKI/$id.ext" <<EOF
basicConstraints=CA:FALSE
keyUsage=digitalSignature,keyEncipherment
extendedKeyUsage=serverAuth,clientAuth
subjectAltName=DNS:$id,IP:127.0.0.1
EOF
  openssl x509 -req -sha256 -days 7 -in "$PKI/$id.csr" \
    -CA "$PKI/ca.crt" -CAkey "$PKI/ca.key" -CAcreateserial \
    -extfile "$PKI/$id.ext" -out "$PKI/$id.crt" >/dev/null 2>&1
  FINGERPRINTS[$i]="$(openssl x509 -in "$PKI/$id.crt" -outform DER | sha256sum | awk '{print $1}')"
  chmod 600 "$PKI/$id.key"
done

for i in 1 2 3 4; do
  id="validator-$i"
  port=$((9710 + i))
  data="$OUT_DIR/data/$id"
  mkdir -p "$data"
  config="$OUT_DIR/$id.toml"
  cat > "$config" <<EOF
config_version = 1
chain_id = 71001
protocol_version = 1
validator_id = "$id"
validator_set_hash = "voin-four-node-devnet-v1"
listen_addr = "127.0.0.1:$port"
data_dir = "$data"
genesis_hash = "0000000000000000000000000000000000000000000000000000000000000000"
genesis_timestamp_ms = 1
fee_per_transaction = 1
max_supply = 1000000000

[[initial_balances]]
account = "genesis-treasury"
amount = 1000000000

EOF
  for j in 1 2 3 4; do
    echo "[[validators]]" >> "$config"
    echo "id = \"validator-$j\"" >> "$config"
    echo "voting_power = 1" >> "$config"
    echo "tls_cert_sha256 = \"${FINGERPRINTS[$j]}\"" >> "$config"
    echo >> "$config"
  done
  for j in 1 2 3 4; do
    if [ "$i" -eq "$j" ]; then continue; fi
    peer_port=$((9710 + j))
    cat >> "$config" <<EOF
[[peers]]
validator_id = "validator-$j"
address = "127.0.0.1:$peer_port"
server_name = "validator-$j"

EOF
  done
  cat >> "$config" <<EOF
[tls]
certificate_chain = "$PKI/$id.crt"
private_key = "$PKI/$id.key"
trusted_peer_ca = "$PKI/ca.crt"
EOF
  chmod 600 "$config"
done

echo "Generated disposable four-validator mTLS devnet under: $OUT_DIR"
echo "CA private key and validator private keys are test-only. Do not commit them."
