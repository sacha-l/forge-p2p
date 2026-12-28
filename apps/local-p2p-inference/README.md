# local-p2p-inference

Combine spare computers you already own at home — like your laptop and an older desktop — to run a private AI assistant together. No cloud subscription, and your questions never leave for a third-party server.

## In Plain English: What This Does

- Most people have an older laptop or desktop sitting around. On its own, a single everyday computer often doesn't have enough memory (RAM) to run a really capable local AI model.
- This app lets your home computers team up over your own Wi-Fi and split the AI model across their combined memory — like pooling two backpacks to carry something too heavy for one. (A model here is typically a single-file local AI model, a `.gguf` file.)
- You open one normal browser tab, type your questions, and get answers privately on your own hardware with zero monthly API bills.

## Why This Is Exciting Research

Today, running strong AI models is split into two extremes: **renting a cloud API** (where a vendor controls the model, logs prompts, sets rate limits, and can change or shut it down) or **buying expensive single-machine hardware** ($5,000+ workstations).

This project explores a **third path: peer-to-peer distributed AI on everyday consumer hardware**. Machines discover each other automatically without a central server (using SwarmNL gossip), share memory to run models larger than any single device can hold (via `llama.cpp` RPC layer splitting), and handle machines joining or dropping cleanly.

It is an early working prototype testing how far we can push **user-owned, sovereign, local-first AI** using compute people already own — and documenting the real engineering limits (network latency, unauthenticated LAN RPC, announce-based expiry) honestly along the way.

Part of [ForgeP2P](https://github.com/sacha-l/forge-p2p) — working P2P apps on [SwarmNL](https://github.com/algorealmInc/SwarmNL).

> **Branch note:** Use **`dev/local-p2p-inference`** (or a PR branch based on it). Repo **`main` is templates-only** — it does not contain this app.
>
> **Infra:** mesh CLI, split policy, and security floor are on this branch — see [`docs/infra-plan.md`](docs/infra-plan.md), [`docs/cli.md`](docs/cli.md), [`docs/split.md`](docs/split.md).
>
> **Notes pool demo:** retrieve scattered household notes into a question — [`docs/notes-pool.md`](docs/notes-pool.md). Run `./scripts/notes-demo.sh`. With llama.cpp and `tiny.gguf`, the model answers from the retrieved notes. Without them, the UI quotes notes and says no language model is loaded.
>
> **Trust note:** llama.cpp RPC has **no authentication and no encryption**. Use **localhost or a trusted LAN only**. Never expose `ggml-rpc-server` to the public internet.

> [!IMPORTANT]
> **Where your prompt goes.** Browser → local coordinator (`main` on localhost) → local `llama-server` (tokenization + local layers) → helper `ggml-rpc-server` nodes on your LAN/overlay (**layer activations only**) → tokens streamed back over local SSE. SwarmNL gossip carries **only** peer discovery and heartbeats — never prompts, weights, or tokens — and **no cloud API is ever called**.
>
> **Why it puts model access in your control — and what more it unlocks.** You own the weights and runtime: no vendor rate limits, silent model swaps, prompt logging, or kill-switch, and it runs offline. That lets you run sensitive personal or proprietary data privately, pool spare household machines to fit bigger models without buying a workstation or paying per token, power always-on local agents and private RAG with zero marginal cost, stay resilient during cloud outages, and grow into a trusted household or small-team compute pool over LAN or Tailscale/WireGuard.
>
> Full walkthrough with recordings, diagrams, and honest tradeoffs: [User Journey](#user-journey) · [Where Your Prompt Goes](#where-your-prompt-goes) · [Why This Puts Model Access in Your Control](#why-this-puts-model-access-in-your-control--and-what-more-it-unlocks) · [Advantages vs. Tradeoffs](#why-p2p--reusing-compute-advantages-vs-current-tradeoffs)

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

Notes pool (no llama.cpp required): `./scripts/notes-demo.sh` → http://127.0.0.1:8081

`demo.sh` fails clearly if `ggml-rpc-server` / `llama-server` / `llama-cli` or the model is missing, and tears down helper + RPC worker on exit or Ctrl-C.

---

## User Journey

From the end user’s point of view: one browser tab on the coordinator, helpers joining over SwarmNL gossip, then a real prompt on a pooled engine — including what happens when a machine drops out.

Animated clips below are compact GIFs for inline viewing on GitHub; each step also links a higher-quality [MP4](./docs/recordings/). Still frames live under [`docs/screenshots/`](./docs/screenshots/).

### 1. Start alone (local-only)

You start the main node with no helpers. The UI loads the model on this machine only and says so plainly — it never pretends a pooled run happened when `--rpc` was empty.

![Solo local mode: coordinator booting into local-only](./docs/recordings/01-solo-local-mode.gif)

[Watch MP4](./docs/recordings/01-solo-local-mode.mp4) · [Still PNG](./docs/screenshots/01-solo-local-mode.png)

**What you do:** launch the coordinator (`main --interactive`, or the interactive demo).  
**What you see:** boot → local-only banner, a single machine in the pool (100% of weights here), and a one-node mesh.  
**Under the hood:** `llama-server` starts with an empty `--rpc` list; SwarmNL is listening on topic `p2p-inference` for helper announces.

### 2. Helpers join — pool changes, reload to use them

A second machine (or the demo helper on localhost) comes online and announces its `ggml-rpc-server` endpoint. The coordinator learns it over gossip; the loaded engine is still local-only until you reload.

![Peers discovered: helper joins and Reload with 2 machines appears](./docs/recordings/02-peers-discovered.gif)

[Watch MP4](./docs/recordings/02-peers-discovered.mp4) · [Still PNG](./docs/screenshots/02-peers-discovered.png)

**What you do:** start a helper (`helper --spawn-rpc-server`, or let `demo.sh` do it) and dial/connect so gossip flows.  
**What you see:** “1 helper announcing…”, the helper listed with its RPC endpoint (`host:port`), a **new: reload to use** tag, and **Reload with 2 machines**.  
**Under the hood:** helpers gossip announces on `p2p-inference`; llama.cpp fixes RPC devices at load time, so a pool change needs an engine restart — the UI surfaces that instead of silently ignoring the new peer.

### 3. Load across the pool and send a prompt

You reload so layers are placed across coordinator + helper(s), then type a prompt. Tokens stream in the panel; the receipt lists which RPC helpers actually ran.

![Distributed generation: reload, prompt, streamed answer and receipt](./docs/recordings/03-distributed-generation.gif)

[Watch MP4](./docs/recordings/03-distributed-generation.mp4) · [Still PNG](./docs/screenshots/03-distributed-generation.png)

**What you do:** click **Reload with N machines**, wait until Ready, enter a prompt, run on the pool.  
**What you see:** streamed response, receipt with model name, machine count, tok/s, and **Helpers used** (`127.0.0.1:50152` in the demo), plus “No cloud API called…”.  
**Under the hood:** main respawns `llama-server --rpc host:port[,…]`; activations move over llama.cpp RPC while SwarmNL only carries discovery/control traffic — not weights or tokens.

### 4. A helper drops — confirm before reload

If a helper stops abruptly, its announce TTL (~15s) expires. The UI keeps the old RPC list in the loaded engine, marks the helper **lost (in use)**, and asks you to reload when the pool is healthy again.

![Node dropout: missing_endpoints warning and confirm-before-reload](./docs/recordings/04-node-dropout-recovery.gif)

[Watch MP4](./docs/recordings/04-node-dropout-recovery.mp4) · [Still PNG](./docs/screenshots/04-node-dropout-recovery.png)

**What you do:** (or observe) a helper exit; wait for announce expiry; decide whether to reload local-only or bring a replacement back first.  
**What you see:** **Helper(s) lost from the pool** with the expected endpoint called out, **lost (in use)** on that machine, and **Reload with 1 machine** (confirm if that means local-only).  
**Under the hood:** staleness is announce-based (`STALE_AFTER` = 15s), not an instant TCP disconnect of the RPC worker; `missing_endpoints` in `/api/inference/status` drives the banner so the next prompt is not a silent failure.

---

## Where Your Prompt Goes

A prompt never leaves your machines for a cloud API. Here is the exact path, end to end:

1. **Browser → local coordinator.** Your tab talks only to the forge-ui HTTP server on `main` (localhost, e.g. `:8081`). The generate call is a local `POST /api/inference/generate` that streams tokens back as SSE.
2. **Local `llama-server` tokenizes and runs its layers.** The coordinator’s managed `llama-server` holds the tokenizer, the first/last parts of the graph that stay local, and assembles the final answer.
3. **Activations cross the LAN over llama.cpp RPC.** Intermediate layer activations travel to helper `ggml-rpc-server` processes (and back) so the forward pass can finish on machines that hold those layers. This is the only place prompt-derived tensors leave the coordinator — still on your LAN or private overlay, never a third-party host.
4. **SwarmNL gossip stays out of the data path.** Topic `p2p-inference` carries **only** peer discovery and heartbeat announces (`host:port`, free RAM hints). It does **not** carry your prompt text, model weights, or generated tokens.
5. **Tokens stream straight back to the browser.** SSE from the local app → your tab. Zero third-party cloud APIs, zero external telemetry.

```mermaid
flowchart TB
  Browser["Browser tab<br/>localhost UI"]
  MainApp["local-p2p-inference main<br/>forge-ui HTTP + SSE"]
  Llama["llama-server<br/>tokenize + local layers"]
  Rpc["ggml-rpc-server on helpers<br/>remote layers via llama.cpp RPC"]
  Gossip["SwarmNL gossip<br/>topic p2p-inference"]

  Browser -->|"prompt / tokens (SSE)"| MainApp
  MainApp --> Llama
  Llama <-->|"activations only<br/>(trusted LAN / overlay)"| Rpc
  MainApp -.->|"announces & discovery only<br/>no prompts / weights / tokens"| Gossip
  Gossip -.-> MainApp
```

---

## Why This Puts Model Access in Your Control — and What More It Unlocks

### Why it puts access in your control

- **You own the weights and the runtime** — any open GGUF you choose (quantized or fine-tuned), loaded by llama.cpp you run.
- **No vendor can silently swap models, throttle rate limits, change terms, log prompts, or pull the plug** on the service under you.
- **It works completely offline** on your own network once the model file is present — no account, no API key, no phone-home for generation.

### What more it unlocks

- **Private & sensitive workflows.** Run prompts over personal finances, health notes, legal docs, or proprietary codebases without shipping that text to a cloud provider.
- **Bigger, smarter models on hardware you already own.** Pool RAM across a laptop + an old Linux desktop or mini-PC to run models that will not fit on any single device — without a $5k workstation or per-token API bills.
- **Always-on local agents & automation.** Power local coding assistants, private RAG over your files, and background agent loops with zero marginal token cost and no cloud rate-limit ceilings.
- **Offline & censorship-resistant access.** Keep working on planes, spotty connections, or during cloud outages without relying on external uptime or gatekeepers.
- **Composable trusted pools.** Scale from a personal two-machine setup to a household, lab, or small team sharing spare compute over a private LAN or Tailscale/WireGuard mesh.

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

On both machines: checkout this branch, `./scripts/setup.sh`. Model only needed on main. Default RPC bind is **localhost**; a second laptop cannot dial the helper until you opt in (`--rpc-bind 0.0.0.0` on a trusted LAN) or use WireGuard/SSH. See [`docs/join.md`](docs/join.md) and [`docs/security.md`](docs/security.md).

```bash
# Laptop B — helper (trusted LAN: bind RPC beyond localhost)
cargo run --release -- join helper --rpc-bind 0.0.0.0

# Laptop A — main (tiny fits one machine; --split always forces the pool)
cargo run --release -- join main --model tiny --interactive --split always \
  --dial-peer-id '<HELPER_PEER_ID>' \
  --dial-addr '/ip4/<HELPER_LAN_IP>/tcp/53000'
```

Then open http://127.0.0.1:8081 on A.

## When to split

`--split auto` (default) stays local when the model fits this machine. Tiny is faster local-only (see [`reports/3-node-p2p-test.md`](reports/3-node-p2p-test.md)). `demo.sh` passes `--split always` so the one-machine demo still shows the pool. Details: [`docs/split.md`](docs/split.md). Hardware proof for a too-large model: [`docs/bench.md`](docs/bench.md) (skipped on this CI/cloud box).

## CLI summary

Full flag list: [`docs/cli.md`](docs/cli.md). Catalog: [`docs/models.md`](docs/models.md).

```text
local-p2p-inference preflight [--llama-bin-dir DIR] [--model PATH|ID]
local-p2p-inference models list | models fetch tiny
local-p2p-inference join helper [--rpc-bind ADDR]
local-p2p-inference join main --model tiny --interactive [--split auto|always|never]
local-p2p-inference helper --rpc-port 50152 [--rpc-host ADDR] [--rpc-bind ADDR] [--spawn-rpc-server]
local-p2p-inference main --model path.gguf --interactive [--wait-for-helpers N] [--split auto]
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
- Default join keeps RPC on localhost. LAN bind is explicit. SwarmNL cannot tunnel llama.cpp TCP; use WireGuard or SSH ([`docs/security.md`](docs/security.md)).
- If the coordinator sleeps, helpers show **coordinator offline** and do not offer prompts ([`docs/join.md`](docs/join.md)).
- Encrypted llama.cpp RPC, NAT traversal, invite/revoke, speculative decoding, and household RAG are **out of scope** here.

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
| Rust app, scripts, README, `static/`, `docs/screenshots/`, `docs/recordings/` | `.cache/llama.cpp`, `.cache/models/` |
