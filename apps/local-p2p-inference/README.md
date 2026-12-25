# local-p2p-inference

Run one GGUF across a few machines you own on a trusted LAN. SwarmNL finds helpers; llama.cpp RPC does the split. Prompts never hit a cloud API.

Part of [ForgeP2P](https://github.com/sacha-l/forge-p2p) — working P2P apps on [SwarmNL](https://github.com/algorealmInc/SwarmNL).

> **Branch note:** Use **`dev/local-p2p-inference`** (or a PR branch based on it). Repo **`main` is templates-only** — it does not contain this app.
>
> **Trust note:** llama.cpp RPC has **no authentication and no encryption**. Use **localhost or a trusted LAN only**. Never expose `ggml-rpc-server` to the public internet.

## Quickstart (3 commands)

```bash
# 1) Clone this branch (not main)
git clone -b dev/local-p2p-inference https://github.com/sacha-l/forge-p2p.git
cd forge-p2p/apps/local-p2p-inference

# 2) Build llama.cpp (RPC) + fetch a small GGUF (~400MB)
./scripts/setup.sh

# 3) Run the demo and open the UI
INTERACTIVE=1 ./scripts/demo.sh
# → http://127.0.0.1:8081  (helper mesh: http://127.0.0.1:8080)
```

One-shot CLI (no browser): `./scripts/demo.sh`

`demo.sh` fails clearly if `ggml-rpc-server` / `llama-server` / `llama-cli` or the model is missing, and tears down helper + RPC worker on exit or Ctrl-C.

---

## What this is

**Inference:** helpers run `ggml-rpc-server`; main runs `llama-server` / `llama-cli` with `--rpc host:port[,…]`. llama.cpp spreads layers across local + RPC devices (build with `-DGGML_RPC=ON`, tag **≥ b12658**).

**Discovery + UI:** this app gossips helper `host:port` on topic `p2p-inference` and serves a forge-ui panel (pool status, weight-split bar, streaming prompts, receipts). SwarmNL never carries model weights or tokens.

## Ports (app index 3)

| Role   | SwarmNL TCP/UDP | forge-ui | llama.cpp |
|--------|-----------------|----------|-----------|
| helper | 53000 / 53001   | 8080     | RPC **50152** (default) |
| main   | 53100 / 53101   | 8081     | `llama-server` **127.0.0.1:9081** in `--interactive` |

## Using the UI (interactive)

1. **Find machines → Load across the pool → Ready.** Main starts `llama-server --rpc …` once enough helpers announce.
2. **Pooled machines** list endpoints + a split bar from llama.cpp’s load log. If the pool changes, **Reload with N machines** appears (RPC devices are fixed at load time).
3. **Prompt** presets + streamed output + a **receipt** (model, helpers, tok/s). History stays in the tab only.
4. **Warnings:** local-only loads and lost helpers are called out explicitly — the UI never pretends a pooled run happened when `--rpc` was empty.

Helper UI (`:8080`) shows whether the RPC worker is up and announcing.

Routes: `GET /api/inference/status`, `POST /api/inference/generate` (SSE), `POST /api/inference/restart`.

## Two laptops on the same Wi‑Fi

On both machines: checkout this branch, `./scripts/build-llama.sh`, `cargo build --release`. Model only needed on main (`./scripts/fetch-model.sh`). Open firewall for SwarmNL (`53000`/`53100`), UDP `+1`, and RPC (`50152` on the helper). Prefer announcing the **LAN IP**, not `127.0.0.1`.

```bash
# Laptop B — helper (use your LAN IP)
cargo run --release -- helper \
  --rpc-host 192.168.1.20 --rpc-port 50152 \
  --spawn-rpc-server --llama-bin-dir ../../../.cache/llama.cpp/build/bin

# Laptop A — main (interactive)
cargo run --release -- main \
  --model ../../../.cache/models/tiny.gguf --interactive \
  --llama-bin-dir ../../../.cache/llama.cpp/build/bin \
  --dial-peer-id '<HELPER_PEER_ID>' \
  --dial-addr '/ip4/192.168.1.20/tcp/53000'
```

Then open http://127.0.0.1:8081 on A.

## CLI summary

```text
local-p2p-inference helper --rpc-port 50152 [--rpc-host LAN_IP] [--spawn-rpc-server]
local-p2p-inference main --model path.gguf --interactive [--wait-for-helpers N]
local-p2p-inference main --model path.gguf [--spawn] [--prompt …]
```

## Tests

```bash
cargo test
cargo clippy --all-targets -- -D warnings
```

Integration test: two in-process SwarmNL nodes; main learns the helper RPC announce (no llama.cpp required).

### 3-node real scenario (sync / gossip / TTL)

After `./scripts/setup.sh`, run three independent processes (main + two helpers) and measure cold sync, late-join, rejoin, gossip relay, SIGKILL expiry, and generation latency:

```bash
./scripts/three-node-scenario.sh
# → reports/3-node-p2p-test.md
```

Requires a recent stable Rust toolchain (see `rust-toolchain.toml`).

## Honest limits

- **No speed-up** — layer split is mainly about fitting a bigger model.
- **RPC is insecure** — unauthenticated, unencrypted; CVE-2026-137567 fixed in **b12658+**. Trusted LAN / localhost only.
- **Activations can leak prompts** on the wire ([arXiv:2503.09291](https://arxiv.org/abs/2503.09291)). “Stays in the room” means “stays on this network.”
- Discovery (gossip / mDNS) is convenience, not access control.
- Encrypted transport, NAT traversal, invite/revoke, speculative decoding are **out of scope** here (see Circle / later milestones).

## Architecture (short)

```mermaid
flowchart LR
  subgraph laptopA [Laptop A — main]
    UI_A[forge-ui :8081]
    APP_A[local-p2p-inference main]
    CLI[llama-server / llama-cli]
    UI_A --- APP_A
    APP_A -->|spawns with --rpc| CLI
  end
  subgraph laptopB [Laptop B — helper]
    UI_B[forge-ui :8080]
    APP_B[local-p2p-inference helper]
    RPC[ggml-rpc-server :50152]
    UI_B --- APP_B
    APP_B -->|spawns / announces| RPC
  end
  APP_A <-.->|SwarmNL gossip| APP_B
  CLI <-->|llama.cpp RPC| RPC
```

| In git | Not in git |
|--------|------------|
| Rust app, scripts, README, `static/` | `.cache/llama.cpp`, `.cache/models/` |
