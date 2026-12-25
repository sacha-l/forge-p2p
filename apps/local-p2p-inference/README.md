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

## User Journey

From the end user’s point of view: one browser tab on the coordinator, helpers joining over SwarmNL gossip, then a real prompt on a pooled engine — including what happens when a machine drops out.

### 1. Start alone (local-only)

You start the main node with no helpers. The UI loads the model on this machine only and says so plainly — it never pretends a pooled run happened when `--rpc` was empty.

![Solo local mode: coordinator running without helpers](./docs/screenshots/01-solo-local-mode.png)

**What you do:** launch the coordinator (`main --interactive`, or the interactive demo).  
**What you see:** the local-only banner, a single machine in the pool (100% of weights here), and a one-node mesh.  
**Under the hood:** `llama-server` starts with an empty `--rpc` list; SwarmNL is listening on topic `p2p-inference` for helper announces.

### 2. Helpers join — pool changes, reload to use them

A second machine (or the demo helper on localhost) comes online and announces its `ggml-rpc-server` endpoint. The coordinator learns it over gossip; the loaded engine is still local-only until you reload.

![Peers discovered: helper RPC endpoint and Reload with 2 machines](./docs/screenshots/02-peers-discovered.png)

**What you do:** start a helper (`helper --spawn-rpc-server`, or let `demo.sh` do it) and dial/connect so gossip flows.  
**What you see:** “1 helper announcing…”, the helper listed with its RPC endpoint (`host:port`), a **new: reload to use** tag, and **Reload with 2 machines**.  
**Under the hood:** helpers gossip announces on `p2p-inference`; llama.cpp fixes RPC devices at load time, so a pool change needs an engine restart — the UI surfaces that instead of silently ignoring the new peer.

### 3. Load across the pool and send a prompt

You reload so layers are placed across coordinator + helper(s), then type a prompt. Tokens stream in the panel; the receipt lists which RPC helpers actually ran.

![Distributed generation: streamed answer and receipt with 2 machines](./docs/screenshots/03-distributed-generation.png)

**What you do:** click **Reload with N machines**, wait until Ready, enter a prompt, run on the pool.  
**What you see:** streamed response, receipt with model name, machine count, tok/s, and **Helpers used** (`127.0.0.1:50152` in the demo), plus “No cloud API called…”.  
**Under the hood:** main respawns `llama-server --rpc host:port[,…]`; activations move over llama.cpp RPC while SwarmNL only carries discovery/control traffic — not weights or tokens.

### 4. A helper drops — confirm before reload

If a helper stops abruptly, its announce TTL (~15s) expires. The UI keeps the old RPC list in the loaded engine, marks the helper **lost (in use)**, and asks you to reload when the pool is healthy again.

![Node dropout: missing_endpoints warning and Reload with 1 machine](./docs/screenshots/04-node-dropout-recovery.png)

**What you do:** (or observe) a helper exit; wait for announce expiry; decide whether to reload local-only or bring a replacement back first.  
**What you see:** **Helper(s) lost from the pool** with the expected endpoint called out, **lost (in use)** on that machine, and **Reload with 1 machine** (confirm if that means local-only).  
**Under the hood:** staleness is announce-based (`STALE_AFTER` = 15s), not an instant TCP disconnect of the RPC worker; `missing_endpoints` in `/api/inference/status` drives the banner so the next prompt is not a silent failure.

---

## Why P2P & Reusing Compute: Advantages vs. Current Tradeoffs

### Advantages

- **Fit larger local models** by pooling spare or older household machines you already own (e.g. a primary laptop + an older Linux box) when one machine’s RAM is not enough.
- **Zero cloud inference bills** — generation stays on your hardware.
- **Full local privacy for prompts and weights** — nothing is sent to a hosted API; work stays on your LAN (see tradeoffs for what “on the wire” still means).
- **No central server and no static peer config editing** — SwarmNL gossip discovers helpers and their RPC endpoints as they announce.
- **Clean fault handling when a machine leaves** — the UI names missing endpoints and requires an explicit reload rather than failing opaquely mid-run.

### Current tradeoffs (honest, grounded in real behavior)

- **Layer splitting is for fitting, not for speeding up tiny models.** Extra RPC hops add latency. On a small GGUF (like the demo `tiny.gguf`), **local-only is typically faster than a 2- or 3-node RPC split**; use the pool when you need the memory, not when you want a speedup on a model that already fits.
- **`llama.cpp` RPC is unauthenticated and unencrypted.** Keep it on a trusted LAN or a private overlay (Tailscale / WireGuard). Never expose `ggml-rpc-server` to the public internet. (Activations on the wire can also leak prompt content — “stays in the room” means “stays on this network.”)
- **Peer expiry is announce-based (~15s TTL), not instant TCP disconnect.** A crashed helper can look “in pool” until announces go stale; changing the active RPC set always means **reloading the engine**.
- **Cross-machine LAN joins need an announceable address.** Helpers should use `--rpc-host <LAN_IP>` so the coordinator does not dial `127.0.0.1` on the wrong machine.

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
| Rust app, scripts, README, `static/`, `docs/screenshots/` | `.cache/llama.cpp`, `.cache/models/` |
