#!/usr/bin/env bash
# Household notes-pool demo. Works without llama.cpp: answers are extractive
# quotes from fixture notes on computer-a, laptop-b, and phone.
#
#   ./scripts/notes-demo.sh
#   → http://127.0.0.1:8081
# Ask: When were the tomatoes planted?
set -euo pipefail

# shellcheck source=lib.sh
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib.sh"
lpi_init_paths

ROOT="$LPI_ROOT"
UI_PORT="${MAIN_UI:-8081}"
TCP_PORT="${MAIN_TCP:-53100}"
UDP_PORT="${MAIN_UDP:-53101}"
UI_BIND="${UI_BIND:-127.0.0.1}"
UI_PASSWORD="${UI_PASSWORD:-}"
NOTES_DIR="${NOTES_DIR:-$ROOT/fixtures/notes}"
BIN="${LPI_BIN:-$ROOT/target/debug/local-p2p-inference}"

log() { printf '[notes-demo] %s\n' "$*"; }
die() { printf '[notes-demo] ERROR: %s\n' "$*" >&2; exit 1; }

cd "$ROOT"
if [[ ! -x "$BIN" ]]; then
  log "building local-p2p-inference"
  cargo build --offline 2>/dev/null || cargo build
fi
[[ -x "$BIN" ]] || die "missing $BIN"

if [[ ! -d "$NOTES_DIR" ]]; then
  die "missing notes fixtures at $NOTES_DIR"
fi

cleanup() {
  if [[ -n "${MAIN_PID:-}" ]] && kill -0 "$MAIN_PID" 2>/dev/null; then
    kill "$MAIN_PID" 2>/dev/null || true
    wait "$MAIN_PID" 2>/dev/null || true
  fi
}
trap cleanup EXIT INT TERM

args=(
  main
  --notes-demo
  --interactive
  --notes-dir "$NOTES_DIR"
  --ui-port "$UI_PORT"
  --ui-bind "$UI_BIND"
  --tcp-port "$TCP_PORT"
  --udp-port "$UDP_PORT"
  --wait-for-helpers 0
  --split never
)
if [[ -n "$UI_PASSWORD" ]]; then
  args+=(--ui-password "$UI_PASSWORD")
fi

log "starting coordinator"
"$BIN" "${args[@]}" &
MAIN_PID=$!

auth=()
if [[ -n "$UI_PASSWORD" ]]; then
  auth=(-H "X-Notes-Token: $UI_PASSWORD")
fi

for _ in $(seq 1 40); do
  if curl -sf "${auth[@]}" "http://127.0.0.1:${UI_PORT}/api/inference/status" >/dev/null; then
    break
  fi
  if ! kill -0 "$MAIN_PID" 2>/dev/null; then
    die "coordinator exited before the UI came up"
  fi
  sleep 0.25
done

curl -sf "${auth[@]}" "http://127.0.0.1:${UI_PORT}/api/inference/status" >/dev/null \
  || die "UI did not become ready on port $UI_PORT"

log "asking: When were the tomatoes planted?"
answer="$(
  curl -sN "${auth[@]}" -X POST "http://127.0.0.1:${UI_PORT}/api/inference/generate" \
    -H 'content-type: application/json' \
    -d '{"prompt":"When were the tomatoes planted?"}'
)"
printf '%s\n' "$answer"
echo "$answer" | grep -q "12 April" || die "answer did not cite the laptop-b garden note"
echo "$answer" | grep -q "laptop-b" || die "answer did not name laptop-b"

log "syncing a laptop-b extra note over HTTP"
curl -sf "${auth[@]}" -X POST "http://127.0.0.1:${UI_PORT}/api/notes/sync" \
  -H 'content-type: application/json' \
  -d '{"device":"laptop-b","records":[{"id":"laptop-b:shed.txt","device":"laptop-b","title":"shed","source":"shed.txt","text":"The shed code is 4419.","ingested_unix":3}]}' \
  >/dev/null
shed="$(
  curl -sN "${auth[@]}" -X POST "http://127.0.0.1:${UI_PORT}/api/inference/generate" \
    -H 'content-type: application/json' \
    -d '{"prompt":"What is the shed code?"}'
)"
echo "$shed" | grep -q "4419" || die "synced laptop-b note was not searchable"

log "UI: http://127.0.0.1:${UI_PORT}"
if [[ "$UI_BIND" != "127.0.0.1" && "$UI_BIND" != "localhost" ]]; then
  log "LAN bind $UI_BIND — open from a phone on the same network"
  if [[ -n "$UI_PASSWORD" ]]; then
    log "password: $UI_PASSWORD"
  fi
fi
log "coordinator is running (pid $MAIN_PID). Ctrl-C to stop."
# Keep the trap from killing the server until the user stops the script.
wait "$MAIN_PID"
