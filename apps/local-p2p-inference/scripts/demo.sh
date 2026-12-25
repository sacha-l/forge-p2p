#!/usr/bin/env bash
# End-to-end demo on one machine: helper ggml-rpc-server + main over SwarmNL.
#   default        main runs one llama-cli prompt and exits
#   INTERACTIVE=1  main keeps llama-server loaded; type prompts in the web UI
#
# Requires: llama.cpp >= b12658 built with GGML_RPC=ON, a GGUF model.
# Setup:    ./scripts/setup.sh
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
HELPER_UI="${HELPER_UI:-8080}"
MAIN_UI="${MAIN_UI:-8081}"
ENGINE_PORT="${ENGINE_PORT:-$((MAIN_UI + 1000))}"
INTERACTIVE="${INTERACTIVE:-0}"

log() { printf '[demo] %s\n' "$*"; }
die() { printf '[demo] ERROR: %s\n' "$*" >&2; exit 1; }

need_bin() {
  local name="$1"
  local p="$BIN_DIR/$name"
  if [[ ! -x "$p" ]]; then
    die "missing executable $p
  Build llama.cpp with RPC first:
    ./scripts/build-llama.sh
  Or point LLAMA_BIN_DIR at a directory that contains $name."
  fi
}

# ---- preflight: fail clearly before starting anything ----
if [[ -x "$BIN_DIR/ggml-rpc-server" ]]; then
  :
elif [[ -x "$BIN_DIR/rpc-server" ]]; then
  :
else
  die "missing $BIN_DIR/ggml-rpc-server (llama.cpp RPC worker)
  Build with:  ./scripts/build-llama.sh
  Or set:      LLAMA_BIN_DIR=/path/to/llama.cpp/build/bin"
fi
if [[ "$INTERACTIVE" == "1" ]]; then
  need_bin llama-server
else
  need_bin llama-cli
fi
if [[ ! -f "$MODEL" ]]; then
  die "missing model at $MODEL
  Fetch the demo GGUF with:  ./scripts/fetch-model.sh
  Or set MODEL=/path/to/your.gguf
  Or run everything via:     ./scripts/setup.sh"
fi

# Kill anything still listening on the ports this demo owns (leftover from a
# previous Ctrl-C / crash). Best-effort; ignore permission / empty matches.
free_port() {
  local port="$1"
  local pids
  pids="$(ss -ltnp 2>/dev/null | awk -v p=":$port" '$4 ~ p {print}' | grep -oE 'pid=[0-9]+' | cut -d= -f2 | sort -u || true)"
  if [[ -z "$pids" ]]; then
    return 0
  fi
  log "freeing port $port (stale pid(s): $pids)"
  # shellcheck disable=SC2086
  kill -TERM $pids 2>/dev/null || true
  sleep 0.3
  # shellcheck disable=SC2086
  kill -KILL $pids 2>/dev/null || true
}

free_port "$RPC_PORT"
free_port "$HELPER_TCP"
free_port "$MAIN_TCP"
free_port "$HELPER_UI"
free_port "$MAIN_UI"
free_port "$ENGINE_PORT"

cd "$ROOT"
log "building local-p2p-inference (release)"
cargo build --release

APP="$ROOT/target/release/local-p2p-inference"
[[ -x "$APP" ]] || die "binary not found at $APP"

HELPER_LOG="$(mktemp -t helper.XXXXXX.log)"
HELPER_PID=""
cleanup() {
  local code=$?
  # Tear down the helper session (and its ggml-rpc-server child) first.
  if [[ -n "${HELPER_PID:-}" ]]; then
    # Prefer process-group kill: helper is started with setsid so its RPC
    # worker shares the group and does not survive as an orphan.
    kill -TERM -- "-$HELPER_PID" 2>/dev/null || kill -TERM "$HELPER_PID" 2>/dev/null || true
    # Give the helper a moment to run its own shutdown (kills rpc-server).
    for _ in 1 2 3 4 5; do
      kill -0 "$HELPER_PID" 2>/dev/null || break
      sleep 0.2
    done
    kill -KILL -- "-$HELPER_PID" 2>/dev/null || kill -KILL "$HELPER_PID" 2>/dev/null || true
    wait "$HELPER_PID" 2>/dev/null || true
  fi
  # Sweep any leftover llama.cpp workers on our ports (interactive Ctrl-C race).
  free_port "$RPC_PORT"
  free_port "$ENGINE_PORT"
  if [[ $code -ne 0 ]]; then
    log "failed (exit $code). Helper log: $HELPER_LOG"
  else
    log "helper log: $HELPER_LOG"
  fi
}
trap cleanup EXIT INT TERM

log "starting helper (tcp=$HELPER_TCP rpc=$RPC_PORT) — log: $HELPER_LOG"
# Own process group so cleanup can kill helper + ggml-rpc-server together.
setsid "$APP" helper \
  --rpc-host 127.0.0.1 \
  --rpc-port "$RPC_PORT" \
  --tcp-port "$HELPER_TCP" \
  --udp-port $((HELPER_TCP + 1)) \
  --ui-port "$HELPER_UI" \
  --spawn-rpc-server \
  --llama-bin-dir "$BIN_DIR" \
  --announce-every-secs 2 \
  >"$HELPER_LOG" 2>&1 &
HELPER_PID=$!

# Wait until PeerId is printed so we can dial without relying on browser mDNS.
for _ in $(seq 1 80); do
  if ! kill -0 "$HELPER_PID" 2>/dev/null; then
    die "helper exited early; see $HELPER_LOG"
  fi
  if grep -q '^PeerId:' "$HELPER_LOG" 2>/dev/null; then
    break
  fi
  sleep 0.25
done
HELPER_PEER="$(grep -m1 '^PeerId:' "$HELPER_LOG" | awk '{print $2}')"
[[ -n "$HELPER_PEER" ]] || die "helper did not print PeerId; see $HELPER_LOG"
log "helper PeerId=$HELPER_PEER"

COMMON_MAIN=(
  --model "$MODEL"
  --tcp-port "$MAIN_TCP"
  --udp-port $((MAIN_TCP + 1))
  --ui-port "$MAIN_UI"
  --wait-for-helpers 1
  --llama-bin-dir "$BIN_DIR"
  --dial-peer-id "$HELPER_PEER"
  --dial-addr "/ip4/127.0.0.1/tcp/${HELPER_TCP}"
)

if [[ "$INTERACTIVE" == "1" ]]; then
  log "starting main (interactive) — model loads once, then prompts come from the UI"
  log "open http://127.0.0.1:${MAIN_UI}  (helper: http://127.0.0.1:${HELPER_UI}); Ctrl-C to stop"
  # Run in foreground so Ctrl-C hits main; trap still cleans the helper tree.
  "$APP" main "${COMMON_MAIN[@]}" --interactive --ctx-size "${CTX_SIZE:-4096}" --engine-port "$ENGINE_PORT"
else
  log "starting main — will dial helper and spawn llama-cli"
  "$APP" main "${COMMON_MAIN[@]}" \
    --prompt "$PROMPT" \
    --n-predict "$N_PREDICT" \
    --discovery-timeout-secs 60 \
    --spawn
  log "done. Helper UI http://127.0.0.1:${HELPER_UI}  Main UI http://127.0.0.1:${MAIN_UI}"
fi
