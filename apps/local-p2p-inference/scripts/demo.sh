#!/usr/bin/env bash
# End-to-end demo on one machine: helper ggml-rpc-server + main llama-cli over SwarmNL.
# Requires: llama.cpp >= b12658 built with GGML_RPC=ON, a GGUF model, cargo release build.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
REPO_ROOT="$(cd "$ROOT/../.." && pwd)"
CACHE="${LLAMA_CACHE:-$REPO_ROOT/.cache}"
LLAMA_SRC="${LLAMA_SRC:-$CACHE/llama.cpp}"
BIN_DIR="${LLAMA_BIN_DIR:-$LLAMA_SRC/build/bin}"
MODEL="${MODEL:-$CACHE/models/tiny.gguf}"
PROMPT="${PROMPT:-Say hello in one short sentence.}"
N_PREDICT="${N_PREDICT:-24}"
# Prefer 50152: some cloud VMs already claim 50052.
RPC_PORT="${RPC_PORT:-50152}"
HELPER_TCP="${HELPER_TCP:-53000}"
MAIN_TCP="${MAIN_TCP:-53100}"

log() { printf '[demo] %s\n' "$*"; }
die() { printf '[demo] ERROR: %s\n' "$*" >&2; exit 1; }

need_bin() {
  local p="$BIN_DIR/$1"
  [[ -x "$p" ]] || die "missing $p — build llama.cpp with -DGGML_RPC=ON (see README)"
}

if [[ -x "$BIN_DIR/ggml-rpc-server" ]]; then
  :
elif [[ -x "$BIN_DIR/rpc-server" ]]; then
  :
else
  die "missing $BIN_DIR/ggml-rpc-server — build llama.cpp with -DGGML_RPC=ON (see README)"
fi
need_bin llama-cli
[[ -f "$MODEL" ]] || die "missing model at $MODEL (set MODEL=... or run scripts/fetch-model.sh)"

cd "$ROOT"
log "building local-p2p-inference (release)"
cargo build --release

APP="$ROOT/target/release/local-p2p-inference"
[[ -x "$APP" ]] || die "binary not found at $APP"

HELPER_LOG="$(mktemp -t helper.XXXXXX.log)"
PEER_FILE="$(mktemp -t helper-peer.XXXXXX.txt)"
cleanup() {
  if [[ -n "${HELPER_PID:-}" ]] && kill -0 "$HELPER_PID" 2>/dev/null; then
    kill "$HELPER_PID" 2>/dev/null || true
    wait "$HELPER_PID" 2>/dev/null || true
  fi
  rm -f "$PEER_FILE"
}
trap cleanup EXIT

log "starting helper (tcp=$HELPER_TCP rpc=$RPC_PORT) — log: $HELPER_LOG"
"$APP" helper \
  --rpc-host 127.0.0.1 \
  --rpc-port "$RPC_PORT" \
  --tcp-port "$HELPER_TCP" \
  --udp-port $((HELPER_TCP + 1)) \
  --ui-port 8080 \
  --spawn-rpc-server \
  --llama-bin-dir "$BIN_DIR" \
  --announce-every-secs 2 \
  >"$HELPER_LOG" 2>&1 &
HELPER_PID=$!

# Wait until PeerId is printed so we can dial without relying on browser mDNS.
for _ in $(seq 1 60); do
  if grep -q '^PeerId:' "$HELPER_LOG"; then
    break
  fi
  sleep 0.25
done
HELPER_PEER="$(grep -m1 '^PeerId:' "$HELPER_LOG" | awk '{print $2}')"
[[ -n "$HELPER_PEER" ]] || die "helper did not print PeerId; see $HELPER_LOG"
log "helper PeerId=$HELPER_PEER"

log "starting main — will dial helper and spawn llama-cli"
"$APP" main \
  --model "$MODEL" \
  --prompt "$PROMPT" \
  --n-predict "$N_PREDICT" \
  --tcp-port "$MAIN_TCP" \
  --udp-port $((MAIN_TCP + 1)) \
  --ui-port 8081 \
  --wait-for-helpers 1 \
  --discovery-timeout-secs 60 \
  --spawn \
  --llama-bin-dir "$BIN_DIR" \
  --dial-peer-id "$HELPER_PEER" \
  --dial-addr "/ip4/127.0.0.1/tcp/${HELPER_TCP}"

log "done. Helper UI http://127.0.0.1:8080  Main UI http://127.0.0.1:8081"
log "helper log kept at $HELPER_LOG"
