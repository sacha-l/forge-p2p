#!/usr/bin/env bash
# Real 3-node P2P scenario: measure syncing, gossiping, and TTL expiry.
# Produces JSON metrics under scripts/logs/ and a Markdown report under reports/.
#
# Usage (from apps/local-p2p-inference):
#   ./scripts/setup.sh          # once
#   ./scripts/three-node-scenario.sh
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
REPO_ROOT="$(cd "$ROOT/../.." && pwd)"
CACHE="${LLAMA_CACHE:-$REPO_ROOT/.cache}"
BIN_DIR="${LLAMA_BIN_DIR:-$CACHE/llama.cpp/build/bin}"
MODEL="${MODEL:-$CACHE/models/tiny.gguf}"
LOG_DIR="${LOG_DIR:-$ROOT/scripts/logs/three-node-$(date -u +%Y%m%dT%H%M%SZ)}"
REPORT="${REPORT:-$ROOT/reports/3-node-p2p-test.md}"
METRICS_JSON="$LOG_DIR/metrics.json"
PROMPT="${PROMPT:-Write one short sentence about peer-to-peer networking.}"
N_PREDICT="${N_PREDICT:-32}"
ANNOUNCE_EVERY="${ANNOUNCE_EVERY:-2}"
STALE_AFTER_SECS="${STALE_AFTER_SECS:-15}"  # must match session::STALE_AFTER

# Ports (app index 3): helper-1=53000, main=53100, helper-2=53200
# helper-2 UI is intentionally outside main's forge-ui localhost discovery
# range (main ui=8081 → probes 8079..=8082) so HelperAnnounce must travel
# over gossipsub via helper-1 rather than a direct discovery dial.
H1_TCP=53000; H1_UI=8080; H1_RPC=50152
H2_TCP=53200; H2_UI=8095; H2_RPC=50153
MAIN_TCP=53100; MAIN_UI=8081; ENGINE_PORT=9081
SS_BIN="$(command -v ss || true)"
[[ -x "$SS_BIN" ]] || SS_BIN="/usr/sbin/ss"

APP=""
H1_PID=""; H2_PID=""; MAIN_PID=""
H1_PEER=""; H2_PEER=""; MAIN_PEER=""
H1_LOG=""; H2_LOG=""; MAIN_LOG=""

log() { printf '[3node] %s\n' "$*"; }
die() { printf '[3node] ERROR: %s\n' "$*" >&2; exit 1; }
now_ms() { date +%s%3N; }
epoch() { date +%s; }

need() {
  [[ -x "$BIN_DIR/$1" ]] || die "missing $BIN_DIR/$1 — run ./scripts/setup.sh"
}
[[ -f "$MODEL" ]] || die "missing model $MODEL — run ./scripts/setup.sh"
need ggml-rpc-server
need llama-server

mkdir -p "$LOG_DIR" "$(dirname "$REPORT")"
cd "$ROOT"

free_port() {
  local port="$1"
  local pids
  if [[ -x "$SS_BIN" ]]; then
    pids="$("$SS_BIN" -ltnp 2>/dev/null | awk -v p=":$port" '$4 ~ p {print}' | grep -oE 'pid=[0-9]+' | cut -d= -f2 | sort -u || true)"
  else
    pids=""
  fi
  [[ -z "$pids" ]] && return 0
  log "freeing port $port (pids: $pids)"
  # shellcheck disable=SC2086
  kill -TERM $pids 2>/dev/null || true
  sleep 0.3
  # shellcheck disable=SC2086
  kill -KILL $pids 2>/dev/null || true
}

kill_tree() {
  local pid="$1"
  [[ -z "$pid" ]] && return 0
  kill -TERM -- "-$pid" 2>/dev/null || kill -TERM "$pid" 2>/dev/null || true
  for _ in 1 2 3 4 5 6 7 8; do
    kill -0 "$pid" 2>/dev/null || return 0
    sleep 0.25
  done
  kill -KILL -- "-$pid" 2>/dev/null || kill -KILL "$pid" 2>/dev/null || true
  wait "$pid" 2>/dev/null || true
}

cleanup() {
  local code=$?
  log "cleanup (exit=$code)"
  kill_tree "${MAIN_PID:-}"
  kill_tree "${H1_PID:-}"
  kill_tree "${H2_PID:-}"
  for p in "$H1_RPC" "$H2_RPC" "$H1_TCP" "$H2_TCP" "$MAIN_TCP" "$H1_UI" "$H2_UI" "$MAIN_UI" "$ENGINE_PORT"; do
    free_port "$p"
  done
  # Sweep orphaned llama/rpc by name if still around.
  pkill -x ggml-rpc-server 2>/dev/null || true
  pkill -x llama-server 2>/dev/null || true
  pkill -x local-p2p-inference 2>/dev/null || true
  wait 2>/dev/null || true
}
trap cleanup EXIT INT TERM

for p in "$H1_RPC" "$H2_RPC" "$H1_TCP" "$H2_TCP" "$MAIN_TCP" "$H1_UI" "$H2_UI" "$MAIN_UI" "$ENGINE_PORT"; do
  free_port "$p"
done

log "building release binary"
cargo build --release
APP="$ROOT/target/release/local-p2p-inference"
[[ -x "$APP" ]] || die "binary missing at $APP"

wait_peer_id() {
  local logfile="$1" pid="$2" label="$3"
  local i
  for i in $(seq 1 120); do
    if ! kill -0 "$pid" 2>/dev/null; then
      die "$label exited early; see $logfile"
    fi
    if grep -q '^PeerId:' "$logfile" 2>/dev/null; then
      grep -m1 '^PeerId:' "$logfile" | awk '{print $2}'
      return 0
    fi
    sleep 0.25
  done
  die "$label did not print PeerId; see $logfile"
}

start_helper() {
  local name="$1" tcp="$2" ui="$3" rpc="$4"
  shift 4
  local logfile="$LOG_DIR/${name}.log"
  : >"$logfile"
  # Extra args: optional --boot-peer-id / --boot-addr
  setsid "$APP" helper \
    --rpc-host 127.0.0.1 \
    --rpc-port "$rpc" \
    --tcp-port "$tcp" \
    --udp-port $((tcp + 1)) \
    --ui-port "$ui" \
    --spawn-rpc-server \
    --llama-bin-dir "$BIN_DIR" \
    --announce-every-secs "$ANNOUNCE_EVERY" \
    "$@" \
    >"$logfile" 2>&1 &
  local pid=$!
  echo "$pid"
}

start_main() {
  local wait_n="$1"
  shift
  local logfile="$LOG_DIR/main.log"
  : >"$logfile"
  setsid "$APP" main \
    --model "$MODEL" \
    --interactive \
    --tcp-port "$MAIN_TCP" \
    --udp-port $((MAIN_TCP + 1)) \
    --ui-port "$MAIN_UI" \
    --engine-port "$ENGINE_PORT" \
    --wait-for-helpers "$wait_n" \
    --llama-bin-dir "$BIN_DIR" \
    --ctx-size "${CTX_SIZE:-2048}" \
    "$@" \
    >"$logfile" 2>&1 &
  echo $!
}

status_json() {
  curl -fsS "http://127.0.0.1:${MAIN_UI}/api/inference/status" 2>/dev/null || echo '{}'
}

wait_status() {
  # wait_status <jq-expr that returns true> <timeout_secs> <label>
  local expr="$1" timeout="$2" label="$3"
  local start end now
  start="$(now_ms)"
  end=$(( $(epoch) + timeout ))
  while (( $(epoch) < end )); do
    local s
    s="$(status_json)"
    if echo "$s" | jq -e "$expr" >/dev/null 2>&1; then
      now="$(now_ms)"
      echo "$((now - start))"
      return 0
    fi
    sleep 0.2
  done
  log "TIMEOUT waiting for: $label"
  echo "$s" | jq . >&2 || true
  return 1
}

# Generate and capture SSE with wall-clock TTFT. Writes $outfile, $outfile.meta, optional $outfile.error.
# Args: max_tokens outfile [timeout_secs]
generate() {
  local max_tokens="${1:-$N_PREDICT}"
  local outfile="$2"
  local timeout_secs="${3:-600}"
  rm -f "$outfile" "$outfile.meta" "$outfile.error"
  python3 - "$outfile" "$PROMPT" "$max_tokens" "$MAIN_UI" "$timeout_secs" <<'PY'
import json, sys, time, urllib.request
out_path, prompt, max_tokens, ui_port = sys.argv[1], sys.argv[2], int(sys.argv[3]), sys.argv[4]
timeout_secs = float(sys.argv[5]) if len(sys.argv) > 5 else 600.0
meta_path = out_path + ".meta"
err_path = out_path + ".error"
url = f"http://127.0.0.1:{ui_port}/api/inference/generate"
body = json.dumps({"prompt": prompt, "max_tokens": max_tokens, "temperature": 0.2}).encode()
req = urllib.request.Request(url, data=body, headers={"content-type": "application/json"}, method="POST")
t0 = time.time()
ttft_ms = None
done = None
err = None
cur = None
try:
    with urllib.request.urlopen(req, timeout=timeout_secs) as resp:
        buf = b""
        while True:
            chunk = resp.read(1)
            if not chunk:
                break
            buf += chunk
            while b"\n" in buf:
                line, buf = buf.split(b"\n", 1)
                line = line.decode("utf-8", "replace").rstrip("\r")
                if line.startswith("event:"):
                    cur = line.split(":", 1)[1].strip()
                elif line.startswith("data:"):
                    data = line.split(":", 1)[1].strip()
                    if cur == "token" and ttft_ms is None:
                        ttft_ms = int((time.time() - t0) * 1000)
                    elif cur == "done":
                        try:
                            done = json.loads(data)
                        except json.JSONDecodeError:
                            done = {"raw": data}
                    elif cur == "error":
                        err = data
except Exception as e:
    open(err_path, "w").write(str(e))
    open(meta_path, "w").write(f"TOTAL_MS={int((time.time()-t0)*1000)}\n")
    sys.exit(2)
total_ms = int((time.time() - t0) * 1000)
if isinstance(done, dict) and done.get("elapsed_ms") is not None:
    # Keep client wall total; also record server elapsed.
    server_elapsed = done["elapsed_ms"]
else:
    server_elapsed = total_ms
with open(meta_path, "w") as f:
    f.write(f"TOTAL_MS={total_ms}\n")
    if ttft_ms is not None:
        f.write(f"TTFT_MS={ttft_ms}\n")
    f.write(f"SERVER_ELAPSED_MS={server_elapsed}\n")
if done is not None:
    open(out_path, "w").write(json.dumps(done))
    sys.exit(0)
if err is not None:
    open(err_path, "w").write(err)
    sys.exit(2)
open(err_path, "w").write("no done/error event in SSE stream")
sys.exit(2)
PY
}

restart_engine() {
  curl -fsS -X POST "http://127.0.0.1:${MAIN_UI}/api/inference/restart" -o /dev/null
}

count_log_announces() {
  local logfile="$1"
  # Custom mesh events + tracing both mention announce; count ANNOUNCE lines / "announced rpc"
  grep -cE 'ANNOUNCE|announced rpc endpoint' "$logfile" 2>/dev/null || echo 0
}

# ---------------- metrics accumulator (bash → JSON via python) ----------------
METRICS_PY="$LOG_DIR/accum.py"
cat >"$METRICS_PY" <<'PY'
import json, sys, os
path = sys.argv[1]
key = sys.argv[2]
raw = sys.argv[3]
try:
    val = json.loads(raw)
except json.JSONDecodeError:
    val = raw
data = {}
if os.path.exists(path):
    with open(path) as f:
        data = json.load(f)
cur = data
parts = key.split(".")
for p in parts[:-1]:
    cur = cur.setdefault(p, {})
cur[parts[-1]] = val
with open(path, "w") as f:
    json.dump(data, f, indent=2)
    f.write("\n")
PY
mset() {
  python3 "$METRICS_PY" "$METRICS_JSON" "$1" "$2"
}

# ============================================================================
# Phase A — Cold start: helper-1, helper-2, then main dialing helper-1
# ============================================================================
log "=== Phase A: cold start (3 nodes) ==="
H1_LOG="$LOG_DIR/helper-1.log"
H2_LOG="$LOG_DIR/helper-2.log"
MAIN_LOG="$LOG_DIR/main.log"

t_cold0="$(now_ms)"
H1_PID="$(start_helper helper-1 "$H1_TCP" "$H1_UI" "$H1_RPC")"
H1_PEER="$(wait_peer_id "$H1_LOG" "$H1_PID" helper-1)"
log "helper-1 PeerId=$H1_PEER pid=$H1_PID"

# helper-2 boots onto helper-1 so gossip can relay (mesh, not only star→main)
H2_PID="$(start_helper helper-2 "$H2_TCP" "$H2_UI" "$H2_RPC" \
  --boot-peer-id "$H1_PEER" --boot-addr "/ip4/127.0.0.1/tcp/${H1_TCP}")"
H2_PEER="$(wait_peer_id "$H2_LOG" "$H2_PID" helper-2)"
log "helper-2 PeerId=$H2_PEER pid=$H2_PID"

MAIN_PID="$(start_main 2 \
  --dial-peer-id "$H1_PEER" --dial-addr "/ip4/127.0.0.1/tcp/${H1_TCP}")"
MAIN_PEER="$(wait_peer_id "$MAIN_LOG" "$MAIN_PID" main)"
log "main PeerId=$MAIN_PEER pid=$MAIN_PID"

# Wait until both helpers are live in status
sync_ms="$(wait_status '.live_helpers == 2' 90 'both helpers live')" || die "cold sync failed"
mset "syncing.cold_start_both_helpers_ms" "$sync_ms"
log "cold sync both helpers: ${sync_ms}ms"

# Wait for engine Ready with both RPC endpoints
ready_ms="$(wait_status '(.engine.state == "ready") and (.active_rpc | length == 2)' 300 'engine ready 3-node')" \
  || die "engine ready failed"
mset "syncing.cold_engine_ready_ms" "$ready_ms"
log "engine ready (3-node): ${ready_ms}ms"

STATUS="$(status_json)"
echo "$STATUS" | jq . >"$LOG_DIR/status-cold-ready.json"
mset "syncing.cold_live_endpoints" "$(echo "$STATUS" | jq -c '.live_endpoints')"
mset "syncing.cold_split" "$(echo "$STATUS" | jq -c '.machines | map({label,kind,endpoint,mib,stale,in_use})')"
mset "syncing.cold_active_rpc" "$(echo "$STATUS" | jq -c '.active_rpc')"

# Gossip: time-to-first-announce from helper logs (relative to process start ≈ PeerId line)
ttfa_h1="$(python3 - <<PY
from datetime import datetime
import re
lines=open("$H1_LOG").read().splitlines()
t0=None
for i,l in enumerate(lines):
    if l.startswith("PeerId:"):
        t0=i
        break
# count lines until first ANNOUNCE / announced
for i,l in enumerate(lines):
    if "ANNOUNCE" in l or "announced rpc endpoint" in l:
        print(max(0,(i-(t0 or 0))) )  # line delta as proxy; wall clock below
        break
else:
    print(-1)
PY
)"
# Prefer wall-clock: look for "rpc-server ready" then first announce using file mtimes is weak;
# parse ISO timestamps if tracing prints them. Fall back to announce interval observation.
announce_count_h1="$(count_log_announces "$H1_LOG")"
announce_count_h2="$(count_log_announces "$H2_LOG")"
mset "gossiping.helper1_announce_log_hits" "$announce_count_h1"
mset "gossiping.helper2_announce_log_hits" "$announce_count_h2"
mset "gossiping.announce_every_secs" "$ANNOUNCE_EVERY"
mset "gossiping.stale_after_secs" "$STALE_AFTER_SECS"
mset "gossiping.topology" "helper-2 --boot→ helper-1 ←dial-- main; helper-2 UI :${H2_UI} outside main discovery"

# Sample gossip for ~12s: count announce growth
sleep 2
a1_before="$announce_count_h1"
a2_before="$announce_count_h2"
sleep 10
a1_after="$(count_log_announces "$H1_LOG")"
a2_after="$(count_log_announces "$H2_LOG")"
mset "gossiping.helper1_announces_per_10s" "$((a1_after - a1_before))"
mset "gossiping.helper2_announces_per_10s" "$((a2_after - a2_before))"

# Refresh status after gossip sample window
STATUS="$(status_json)"
H2_STATUS="$(curl -fsS "http://127.0.0.1:${H2_UI}/api/inference/status")"
H1_STATUS="$(curl -fsS "http://127.0.0.1:${H1_UI}/api/inference/status")"
mset "gossiping.helper1_connected_peers" "$(echo "$H1_STATUS" | jq '.connected_peers')"
mset "gossiping.helper2_connected_peers" "$(echo "$H2_STATUS" | jq '.connected_peers')"
mset "gossiping.main_connected_peers" "$(echo "$STATUS" | jq '.connected_peers')"
# True iff main's SwarmNL session has a direct libp2p connection to helper-2.
h2_direct="$(echo "$STATUS" | jq -r --arg ep "127.0.0.1:${H2_RPC}" \
  '[.machines[]? | select(.endpoint==$ep) | .connected] | .[0] // false')"
mset "gossiping.helper2_direct_libp2p_to_main" "$h2_direct"

# Confirm main sees helper-2 endpoint (must arrive via gossip; UI out of discovery range)
echo "$STATUS" | jq -e --arg ep "127.0.0.1:${H2_RPC}" '.live_endpoints | index($ep) != null' >/dev/null \
  || die "main never saw helper-2 endpoint via gossip"
mset "gossiping.main_saw_helper2_announce" true
# Mesh relay success: announce present AND no direct connection preferred.
if [[ "$h2_direct" == "true" ]]; then
  mset "gossiping.relay_mode" "announce_ok_but_direct_libp2p_also_present"
else
  mset "gossiping.relay_mode" "announce_via_gossip_without_direct_libp2p"
fi

# ============================================================================
# Phase B — Pooled generation (3-node)
# ============================================================================
log "=== Phase B: 3-node pooled generate ==="
: >"$LOG_DIR/gen3.meta"
if generate "$N_PREDICT" "$LOG_DIR/gen3.json"; then
  mset "bench.three_node.done" "$(cat "$LOG_DIR/gen3.json")"
  if [[ -f "$LOG_DIR/gen3.json.meta" ]]; then
    # shellcheck disable=SC1090
    source "$LOG_DIR/gen3.json.meta" 2>/dev/null || true
    [[ -n "${TTFT_MS:-}" ]] && mset "bench.three_node.ttft_ms" "$TTFT_MS"
    [[ -n "${TOTAL_MS:-}" ]] && mset "bench.three_node.total_ms" "$TOTAL_MS"
  fi
  log "3-node generate ok: $(cat "$LOG_DIR/gen3.json")"
else
  mset "bench.three_node.error" "$(cat "$LOG_DIR/gen3.json.error" 2>/dev/null || echo 'generate failed')"
  die "3-node generate failed"
fi

# ============================================================================
# Phase C — Late join: restart world with main+h1 first, then h2
# ============================================================================
log "=== Phase C: late-join helper-2 ==="
kill_tree "$MAIN_PID"; MAIN_PID=""
kill_tree "$H1_PID"; H1_PID=""
kill_tree "$H2_PID"; H2_PID=""
free_port "$ENGINE_PORT"; free_port "$H1_RPC"; free_port "$H2_RPC"
sleep 1

H1_PID="$(start_helper helper-1 "$H1_TCP" "$H1_UI" "$H1_RPC")"
H1_PEER="$(wait_peer_id "$H1_LOG" "$H1_PID" helper-1)"
MAIN_PID="$(start_main 1 \
  --dial-peer-id "$H1_PEER" --dial-addr "/ip4/127.0.0.1/tcp/${H1_TCP}")"
MAIN_PEER="$(wait_peer_id "$MAIN_LOG" "$MAIN_PID" main)"

ready2_ms="$(wait_status '(.engine.state == "ready") and (.active_rpc | length == 1)' 300 'engine ready 2-node')" \
  || die "2-node ready failed"
mset "syncing.late_join_2node_ready_ms" "$ready2_ms"
echo "$(status_json)" | jq . >"$LOG_DIR/status-before-late-join.json"

# Bring helper-2 online
t_late0="$(now_ms)"
H2_PID="$(start_helper helper-2 "$H2_TCP" "$H2_UI" "$H2_RPC" \
  --boot-peer-id "$H1_PEER" --boot-addr "/ip4/127.0.0.1/tcp/${H1_TCP}")"
H2_PEER="$(wait_peer_id "$H2_LOG" "$H2_PID" helper-2)"

# Pool change: live_helpers==2 and pool_changed true
late_sync_ms="$(wait_status '(.live_helpers == 2) and (.pool_changed == true)' 60 'late-join pool_changed')" \
  || die "late-join pool_changed not detected"
mset "syncing.late_join_pool_changed_ms" "$late_sync_ms"
echo "$(status_json)" | jq . >"$LOG_DIR/status-late-join-pool-changed.json"
log "late-join pool_changed in ${late_sync_ms}ms — reloading"

restart_engine
reload_ms="$(wait_status '(.engine.state == "ready") and (.active_rpc | length == 2) and (.pool_changed == false)' 300 'reload 3-node')" \
  || die "reload after late-join failed"
mset "syncing.late_join_reload_ready_ms" "$reload_ms"
echo "$(status_json)" | jq . >"$LOG_DIR/status-after-late-reload.json"
log "reload after late-join: ${reload_ms}ms"

# ============================================================================
# Phase D — Rejoin: SIGTERM helper-2, wait stale, restart helper-2, reload
# ============================================================================
log "=== Phase D: rejoin after helper-2 restart ==="
# Soft kill first for rejoin (expiry uses SIGKILL in phase E)
kill_tree "$H2_PID"; H2_PID=""
free_port "$H2_RPC"; free_port "$H2_TCP"; free_port "$H2_UI"

t_stale0="$(now_ms)"
stale_detected=0
deadline=$(( $(epoch) + STALE_AFTER_SECS + 25 ))
while (( $(epoch) < deadline )); do
  s="$(status_json)"
  if echo "$s" | jq -e --arg ep "127.0.0.1:${H2_RPC}" \
    '(.missing_endpoints | index($ep) != null) or any(.machines[]?; .endpoint==$ep and .stale==true)' >/dev/null; then
    stale_detected=1
    break
  fi
  sleep 0.2
done
stale_ms="$(( $(now_ms) - t_stale0 ))"
mset "expiry.soft_stop_stale_detected" "$stale_detected"
mset "expiry.soft_stop_stale_ms" "$stale_ms"
log "soft-stop stale detection: detected=$stale_detected in ${stale_ms}ms"
echo "$(status_json)" | jq . >"$LOG_DIR/status-after-h2-soft-stop.json"

# Restart helper-2
H2_PID="$(start_helper helper-2 "$H2_TCP" "$H2_UI" "$H2_RPC" \
  --boot-peer-id "$H1_PEER" --boot-addr "/ip4/127.0.0.1/tcp/${H1_TCP}")"
H2_PEER="$(wait_peer_id "$H2_LOG" "$H2_PID" helper-2)"
rejoin_ms="$(wait_status '(.live_helpers == 2)' 60 'rejoin live')" || die "rejoin failed"
mset "syncing.rejoin_live_ms" "$rejoin_ms"
# Reload onto 3-node again
restart_engine
rejoin_ready="$(wait_status '(.engine.state == "ready") and (.active_rpc | length == 2)' 300 'rejoin ready')" \
  || die "rejoin reload failed"
mset "syncing.rejoin_reload_ready_ms" "$rejoin_ready"
echo "$(status_json)" | jq . >"$LOG_DIR/status-after-rejoin.json"
log "rejoin live=${rejoin_ms}ms reload=${rejoin_ready}ms"

# ============================================================================
# Phase E — SIGKILL helper-2 mid-session (échéance / TTL)
# ============================================================================
log "=== Phase E: SIGKILL helper-2 (TTL expiry) ==="
# Record last announce age from status machines before kill
pre_kill="$(status_json)"
echo "$pre_kill" | jq . >"$LOG_DIR/status-pre-sigkill.json"

# Kill entire process group hard
t_kill="$(now_ms)"
kill -KILL -- "-$H2_PID" 2>/dev/null || kill -KILL "$H2_PID" 2>/dev/null || true
# Also kill rpc child if orphaned
free_port "$H2_RPC" || true
H2_PID=""

deadline=$(( $(epoch) + STALE_AFTER_SECS + 30 ))
sigkill_stale=0
while (( $(epoch) < deadline )); do
  s="$(status_json)"
  if echo "$s" | jq -e --arg ep "127.0.0.1:${H2_RPC}" \
    '(.missing_endpoints | index($ep) != null)' >/dev/null; then
    sigkill_stale=1
    break
  fi
  sleep 0.1
done
sigkill_ms="$(( $(now_ms) - t_kill ))"
mset "expiry.sigkill_missing_endpoints_detected" "$sigkill_stale"
mset "expiry.sigkill_to_missing_ms" "$sigkill_ms"
mset "expiry.expected_stale_after_secs" "$STALE_AFTER_SECS"
echo "$(status_json)" | jq . >"$LOG_DIR/status-after-sigkill-stale.json"
log "SIGKILL → missing_endpoints in ${sigkill_ms}ms (detected=$sigkill_stale)"

# Generate while helper-2 is dead (engine still has it in active_rpc — may error or hang)
log "generate while helper-2 dead (expect error or degraded; 90s cap)"
: >"$LOG_DIR/gen_dead.meta"
set +e
generate 16 "$LOG_DIR/gen_dead.json" 90
gen_dead_rc=$?
set -e
if [[ -f "$LOG_DIR/gen_dead.json" ]]; then
  mset "expiry.generate_while_dead.outcome" '"completed"'
  mset "expiry.generate_while_dead.done" "$(cat "$LOG_DIR/gen_dead.json")"
elif [[ -f "$LOG_DIR/gen_dead.json.error" ]]; then
  mset "expiry.generate_while_dead.outcome" '"error"'
  mset "expiry.generate_while_dead.error" "$(cat "$LOG_DIR/gen_dead.json.error")"
else
  mset "expiry.generate_while_dead.outcome" "\"rc_$gen_dead_rc\""
  mset "expiry.generate_while_dead.stderr" "$(cat "$LOG_DIR/generate.err" 2>/dev/null | tail -c 2000 | jq -Rs .)"
fi
# Ensure no hang: we already returned from generate

# Reload onto surviving 2-node pool
log "reload onto main+helper-1"
restart_engine
surv_ms="$(wait_status '(.engine.state == "ready") and (.active_rpc | length == 1) and ((.missing_endpoints | length) == 0)' 300 '2-node survivor ready')" \
  || die "survivor reload failed"
mset "expiry.survivor_reload_ready_ms" "$surv_ms"
echo "$(status_json)" | jq . >"$LOG_DIR/status-survivor-ready.json"

: >"$LOG_DIR/gen2.meta"
TTFT_MS=""; TOTAL_MS=""
generate "$N_PREDICT" "$LOG_DIR/gen2.json" || die "2-node generate failed"
mset "bench.two_node.done" "$(cat "$LOG_DIR/gen2.json")"
# shellcheck disable=SC1090
source "$LOG_DIR/gen2.json.meta" 2>/dev/null || true
[[ -n "${TTFT_MS:-}" ]] && mset "bench.two_node.ttft_ms" "$TTFT_MS"
[[ -n "${TOTAL_MS:-}" ]] && mset "bench.two_node.total_ms" "$TOTAL_MS"
log "2-node generate ok"

# ============================================================================
# Phase F — Local-only: kill helper-1, wait stale, reload empty RPC
# ============================================================================
log "=== Phase F: local-only benchmark ==="
kill_tree "$H1_PID"; H1_PID=""
free_port "$H1_RPC"
deadline=$(( $(epoch) + STALE_AFTER_SECS + 25 ))
while (( $(epoch) < deadline )); do
  s="$(status_json)"
  if echo "$s" | jq -e '.live_helpers == 0' >/dev/null; then
    break
  fi
  sleep 0.2
done
restart_engine
local_ms="$(wait_status '(.engine.state == "ready") and (.local_only == true)' 300 'local-only ready')" \
  || die "local-only ready failed"
mset "bench.local_only.ready_ms" "$local_ms"
echo "$(status_json)" | jq . >"$LOG_DIR/status-local-only.json"

: >"$LOG_DIR/gen_local.meta"
TTFT_MS=""; TOTAL_MS=""
generate "$N_PREDICT" "$LOG_DIR/gen_local.json" || die "local generate failed"
mset "bench.local_only.done" "$(cat "$LOG_DIR/gen_local.json")"
# shellcheck disable=SC1090
source "$LOG_DIR/gen_local.json.meta" 2>/dev/null || true
[[ -n "${TTFT_MS:-}" ]] && mset "bench.local_only.ttft_ms" "$TTFT_MS"
[[ -n "${TOTAL_MS:-}" ]] && mset "bench.local_only.total_ms" "$TOTAL_MS"
log "local-only generate ok"

# ============================================================================
# Phase G — Clean shutdown leftovers check
# ============================================================================
log "=== Phase G: clean shutdown ==="
kill_tree "$MAIN_PID"; MAIN_PID=""
sleep 1
leftover_ports=()
for p in "$H1_RPC" "$H2_RPC" "$H1_TCP" "$H2_TCP" "$MAIN_TCP" "$H1_UI" "$H2_UI" "$MAIN_UI" "$ENGINE_PORT"; do
  if [[ -x "$SS_BIN" ]] && "$SS_BIN" -ltn 2>/dev/null | awk -v p=":$p" '$4 ~ p {found=1} END{exit !found}'; then
    leftover_ports+=("$p")
  fi
done
# Match argv0 basename only (cwd paths like .../apps/local-p2p-inference must not hit).
leftover_procs="$(ps -eo pid=,args= | awk '
  {
    cmd = $0
    sub(/^[[:space:]]*[0-9]+[[:space:]]+/, "", cmd)
    split(cmd, a, " ")
    argv0 = a[1]
    n = argv0
    sub(/.*\//, "", n)
    if (n == "local-p2p-inference" || n == "ggml-rpc-server" || n == "llama-server") print
  }' || true)"
mset "shutdown.leftover_ports" "$(printf '%s\n' "${leftover_ports[@]:-}" | jq -R . | jq -s -c 'map(select(length>0))')"
mset "shutdown.leftover_procs" "$(printf '%s' "$leftover_procs" | jq -Rs .)"
mset "shutdown.clean" "$([[ -z "${leftover_ports[*]:-}" && -z "$leftover_procs" ]] && echo true || echo false)"
mset "meta.model" "$(basename "$MODEL" | jq -Rs . | jq -r .)"
mset "meta.prompt" "$(echo "$PROMPT" | jq -Rs .)"
mset "meta.n_predict" "$N_PREDICT"
mset "meta.log_dir" "$(echo "$LOG_DIR" | jq -Rs . | jq -r .)"
mset "meta.completed_at" "\"$(date -u +%Y-%m-%dT%H:%M:%SZ)\""

log "writing report → $REPORT"
python3 - "$METRICS_JSON" "$REPORT" "$LOG_DIR" <<'PY'
import json, sys, pathlib
metrics = json.loads(pathlib.Path(sys.argv[1]).read_text())
report = pathlib.Path(sys.argv[2])
log_dir = sys.argv[3]

def g(path, default="—"):
    cur = metrics
    for p in path.split("."):
        if not isinstance(cur, dict) or p not in cur:
            return default
        cur = cur[p]
    return cur

def ms(v):
    if v in (None, "—"): return "—"
    try:
        return f"{int(v)} ms"
    except Exception:
        return str(v)

b3 = g("bench.three_node.done", {}) or {}
b2 = g("bench.two_node.done", {}) or {}
bl = g("bench.local_only.done", {}) or {}

def row(name, done, ttft_key, total_key):
    if not isinstance(done, dict):
        return f"| {name} | — | — | — | — | — |"
    tps = done.get("tokens_per_sec")
    tps_s = f"{tps:.2f}" if isinstance(tps, (int, float)) else "—"
    return (
        f"| {name} | {ms(g(ttft_key))} | {ms(g(total_key))} | "
        f"{done.get('tokens','—')} | {tps_s} | `{done.get('rpc',[])}` |"
    )

split = g("syncing.cold_split", [])
split_rows = []
if isinstance(split, list):
    for m in split:
        split_rows.append(
            f"| {m.get('label')} | {m.get('kind')} | {m.get('endpoint')} | "
            f"{m.get('mib')} | {m.get('in_use')} | {m.get('stale')} |"
        )

body = f"""# 3-node P2P scenario report — local-p2p-inference

**When:** {g('meta.completed_at')}  
**Model:** `{g('meta.model')}`  
**Prompt tokens (max):** {g('meta.n_predict')}  
**Logs:** `{log_dir}`  
**Topology:** {g('gossiping.topology')}

## Syncing

| Metric | Value |
|--------|-------|
| Cold start → both helpers live | {ms(g('syncing.cold_start_both_helpers_ms'))} |
| Cold start → engine ready (2 RPC) | {ms(g('syncing.cold_engine_ready_ms'))} |
| Cold `active_rpc` | `{g('syncing.cold_active_rpc')}` |
| Late-join: 2-node ready | {ms(g('syncing.late_join_2node_ready_ms'))} |
| Late-join: `pool_changed` after helper-2 | {ms(g('syncing.late_join_pool_changed_ms'))} |
| Late-join: reload → 3-node ready | {ms(g('syncing.late_join_reload_ready_ms'))} |
| Rejoin: helper-2 live again | {ms(g('syncing.rejoin_live_ms'))} |
| Rejoin: reload ready | {ms(g('syncing.rejoin_reload_ready_ms'))} |

### Weight / memory split (cold 3-node)

| Label | Kind | Endpoint | MiB | In use | Stale |
|-------|------|----------|-----|--------|-------|
{chr(10).join(split_rows) if split_rows else '| — | — | — | — | — | — |'}

## Gossiping

| Metric | Value |
|--------|-------|
| Topic | `p2p-inference` |
| Announce interval | {g('gossiping.announce_every_secs')} s |
| Stale TTL (`STALE_AFTER`) | {g('gossiping.stale_after_secs')} s |
| helper-1 announce log hits (session) | {g('gossiping.helper1_announce_log_hits')} |
| helper-2 announce log hits (session) | {g('gossiping.helper2_announce_log_hits')} |
| helper-1 announces / 10s sample | {g('gossiping.helper1_announces_per_10s')} |
| helper-2 announces / 10s sample | {g('gossiping.helper2_announces_per_10s')} |
| helper-1 connected peers | {g('gossiping.helper1_connected_peers')} |
| helper-2 connected peers | {g('gossiping.helper2_connected_peers')} |
| main connected peers | {g('gossiping.main_connected_peers')} |
| helper-2 direct libp2p → main | {g('gossiping.helper2_direct_libp2p_to_main')} |
| main saw helper-2 announce | {g('gossiping.main_saw_helper2_announce')} |
| Relay mode | {g('gossiping.relay_mode')} |

Notes: helper-2 dials helper-1 as bootnode; main dials helper-1 only. helper-2’s
forge-ui port is outside main’s localhost discovery range so a successful
announce without `machines[].connected=true` means gossipsub relayed the
message through the mesh. Duplicate announces are expected (heartbeat);
status updates refresh `last_seen` without duplicating pool rows.

## Expiry / timing (échéance)

| Metric | Value |
|--------|-------|
| Soft-stop → stale / missing | detected={g('expiry.soft_stop_stale_detected')} in {ms(g('expiry.soft_stop_stale_ms'))} |
| SIGKILL helper-2 → `missing_endpoints` | detected={g('expiry.sigkill_missing_endpoints_detected')} in {ms(g('expiry.sigkill_to_missing_ms'))} |
| Expected TTL | {g('expiry.expected_stale_after_secs')} s after last announce |
| Generate while helper-2 dead | {g('expiry.generate_while_dead.outcome')} |
| Survivor reload (2-node) ready | {ms(g('expiry.survivor_reload_ready_ms'))} |

Generate-while-dead detail: `{g('expiry.generate_while_dead.error', g('expiry.generate_while_dead.done'))}`

## Generation latency & throughput

Same prompt, `max_tokens={g('meta.n_predict')}`.

| Pool | TTFT | Total | Tokens | tok/s | RPC endpoints |
|------|------|-------|--------|-------|---------------|
{row('3-node pooled', b3, 'bench.three_node.ttft_ms', 'bench.three_node.total_ms')}
{row('2-node pooled', b2, 'bench.two_node.ttft_ms', 'bench.two_node.total_ms')}
{row('Local-only', bl, 'bench.local_only.ttft_ms', 'bench.local_only.total_ms')}

SSE `done` receipts are under `{log_dir}/gen*.json`.

## Shutdown hygiene

| Check | Result |
|-------|--------|
| Clean shutdown | {g('shutdown.clean')} |
| Leftover bound ports | `{g('shutdown.leftover_ports')}` |
| Leftover processes | `{g('shutdown.leftover_procs')}` |

## Caveats

- Layer split is about **fitting** a model, not speeding it up; tok/s may be similar or worse with more RPC hops.
- llama.cpp RPC is unauthenticated; this run used `127.0.0.1` only.
- TTL is announce-based (`STALE_AFTER` = 15s), not TCP disconnect — a SIGKILL’d helper stays “in use” on the loaded engine until reload.
- Forge-ui localhost discovery may add extra dials; connected peer counts can exceed the boot/dial topology.

## Raw metrics

See `{log_dir}/metrics.json`.
"""
report.write_text(body)
print(f"wrote {report}")
PY

log "done. metrics=$METRICS_JSON report=$REPORT"
cat "$METRICS_JSON"
