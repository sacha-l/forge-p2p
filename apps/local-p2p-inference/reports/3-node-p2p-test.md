# 3-node P2P scenario report — local-p2p-inference

**When:** 2026-12-25T22:54:21Z  
**Model:** `tiny.gguf`  
**Prompt tokens (max):** 32  
**Logs:** `/agent/repos/forge-p2p/apps/local-p2p-inference/scripts/logs/three-node-20261225T225219Z`  
**Topology:** helper-2 --boot→ helper-1 ←dial-- main; helper-2 UI :8095 outside main discovery

## Syncing

| Metric | Value |
|--------|-------|
| Cold start → both helpers live | 9254 ms |
| Cold start → engine ready (2 RPC) | 1316 ms |
| Cold `active_rpc` | `['127.0.0.1:50152', '127.0.0.1:50153']` |
| Late-join: 2-node ready | 11204 ms |
| Late-join: `pool_changed` after helper-2 | 4955 ms |
| Late-join: reload → 3-node ready | 1098 ms |
| Rejoin: helper-2 live again | 5158 ms |
| Rejoin: reload ready | 1727 ms |

### Weight / memory split (cold 3-node)

| Label | Kind | Endpoint | MiB | In use | Stale |
|-------|------|----------|-----|--------|-------|
| This machine | local | None | 35.16 | True | False |
| Helper …wsp8vU | helper | 127.0.0.1:50152 | 301.48 | True | False |
| Helper …WLsLiy | helper | 127.0.0.1:50153 | 299.54 | True | False |

## Gossiping

| Metric | Value |
|--------|-------|
| Topic | `p2p-inference` |
| Announce interval | 2 s |
| Stale TTL (`STALE_AFTER`) | 15 s |
| helper-1 announce log hits (session) | 2 |
| helper-2 announce log hits (session) | 3 |
| helper-1 announces / 10s sample | 4 |
| helper-2 announces / 10s sample | 4 |
| helper-1 connected peers | 0 |
| helper-2 connected peers | 0 |
| main connected peers | 1 |
| helper-2 direct libp2p → main | False |
| main saw helper-2 announce | True |
| Relay mode | `announce_via_gossip_without_direct_libp2p` |

Notes: helper-2 dials helper-1 as bootnode; main dials helper-1 only. helper-2’s
forge-ui port (`:8095`) is outside main’s localhost discovery range (`8079..=8082`),
so a successful announce with `helper2_direct_libp2p_to_main=false` means gossipsub
relayed `HelperAnnounce` through the mesh. Heartbeat re-announces every
2s (~4 /
4 observed per 10s); status refreshes
`last_seen` without duplicating pool rows.

## Expiry / timing (échéance)

| Metric | Value |
|--------|-------|
| Soft-stop → stale / missing | detected=1 in 13509 ms |
| SIGKILL helper-2 → `missing_endpoints` | detected=1 in 14366 ms |
| Expected TTL | 15 s after last announce |
| Generate while helper-2 dead | error (no hang; client returned) |
| Survivor reload (2-node) ready | 1510 ms |

Generate-while-dead detail: `{"message": "stream interrupted: error decoding response body"}`

## Generation latency & throughput

Same prompt, `max_tokens=32`.

| Pool | TTFT | Total (client) | Tokens | tok/s | RPC endpoints |
|------|------|----------------|--------|-------|---------------|
| 3-node pooled | 574 ms | 3258 ms | 32 | 11.55 | `['127.0.0.1:50152', '127.0.0.1:50153']` |
| 2-node pooled | 403 ms | 2470 ms | 32 | 15.00 | `['127.0.0.1:50152']` |
| Local-only | 375 ms | 1688 ms | 30 | 22.02 | `[]` |

SSE `done` receipts: `/agent/repos/forge-p2p/apps/local-p2p-inference/scripts/logs/three-node-20261225T225219Z/gen3.json`, `gen2.json`, `gen_local.json`.

## Shutdown hygiene

| Check | Result |
|-------|--------|
| Clean shutdown | True |
| Leftover bound ports | `[]` |
| Leftover processes | `` |

## Caveats

- Layer split is about **fitting** a model, not speeding it up; tok/s was highest for local-only on this tiny GGUF.
- llama.cpp RPC is unauthenticated; this run used `127.0.0.1` only.
- TTL is announce-based (`STALE_AFTER` = 15s), not TCP disconnect — a SIGKILL’d helper stays in `active_rpc` on the loaded engine until reload; prompts against a dead RPC endpoint fail the SSE stream rather than hang forever.
- Helper `connected_peers` in the helper-role status API can read `0` even when SwarmNL has a live boot connection (event accounting quirk); trust main’s `machines[].connected` for topology checks.
- Requires recent stable Rust (≥1.88 for this lockfile; see `rust-toolchain.toml`).

## How to reproduce

```bash
cd apps/local-p2p-inference
./scripts/setup.sh
./scripts/three-node-scenario.sh
```

## Raw metrics

See [`3-node-p2p-test.metrics.json`](./3-node-p2p-test.metrics.json) (copy of the run’s `metrics.json`).
