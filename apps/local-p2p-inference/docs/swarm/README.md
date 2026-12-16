# Swarm use case — lossy links and helper drop

The **`swarm`** branch adds CI-friendly tests for how **discovery** and **layer-split-style RPC traffic** behave under drone-mesh-like conditions, plus an honest **helper-drop** scenario.

## What llama.cpp can and cannot do

llama.cpp RPC has **no built-in failover**. If a remote `ggml-rpc-server` disappears during a graph compute, that `llama-cli` / `llama-server` process fails; there is no API to hot-swap `--rpc` targets **mid forward pass** or to resume a half-finished graph on another device.

What this branch **does** prove (without root, without a GGUF in CI):

1. Detect that the RPC TCP path failed mid-pass (connection reset).
2. Re-collect helper announces (gossip book / rediscovery).
3. **Retry the whole request** with the surviving `--rpc` list (or local-only) until a completion string is produced.

See `src/failover.rs` and `helper_drop_mid_pass_rediscover_and_retry_answers` in `tests/swarm_mesh.rs`.

## CI-friendly path (no root)

Userspace TCP proxy in `src/lossy_proxy.rs`:

- Configurable one-way **delay** + jitter  
- **Drop** on accept and/or mid-stream chunk abort  

| Test | What it measures |
|------|------------------|
| `discovery_survives_high_latency_proxy` | SwarmNL main dials helper **through** a delayed proxy; helper gossip announce is still learned |
| `inference_standin_degrades_under_packet_drops` | Length-prefixed echo stand-in for activation RPCs; success count drops under loss vs clean proxy |
| `helper_drop_mid_pass_rediscover_and_retry_answers` | Helper resets mid-pass; rediscovery + full-request retry returns an answer on the survivor |
| `failover` unit tests | `retry_until_answered` retries after a flaky forward pass |

```bash
cd apps/local-p2p-inference
cargo test --test swarm_mesh
cargo test failover
cargo clippy --all-targets -- -D warnings
```

No llama.cpp binary is required for these tests.

## Optional real impairment (`tc netem`)

On a Linux laptop with root:

```bash
sudo ./scripts/netem-swarm.sh eth0 add    # DELAY/JITTER/LOSS env overrides
# run two-node demo toward the impaired iface
sudo ./scripts/netem-swarm.sh eth0 del
```

This is for field experiments only; CI must use the userspace proxy.

## Limits

- Stream-level delay/drop ≠ IP packet loss (TCP retransmits behave differently).  
- Discovery still uses SwarmNL; only the **dialed TCP path** is proxied in the latency test.  
- Full `llama-cli --rpc` through the proxy / true in-flight graph recovery is **not** claimed — retry is whole-request only.  
