# local-p2p-inference

Run one language model across a few laptops you own, on your own local network, so the prompt never has to leave the room.

Part of [ForgeP2P](https://github.com/sacha-l/forge-p2p) — Sacha Lansky’s cookbook of working peer-to-peer apps on [SwarmNL](https://github.com/algorealmInc/SwarmNL).

## 1. The problem

Some of the most useful things people want to do with language models involve data they can't send to someone else's server. Patient records in a clinic, contracts in a law firm, and internal documents in an air-gapped office are all examples. Cloud APIs are convenient, but they mean the data leaves the building.

Running a model locally solves the data problem, but one laptop only has so much memory. A model that's too big for one machine either won't run or runs too slowly to be useful. Meanwhile, most offices have several idle machines sitting on the same network.

## 2. The approach

**local-p2p-inference** splits one model across two or more machines on the same LAN, by layers. The first laptop runs the early layers, the second runs the later ones, and the answer comes back to the laptop where the prompt was typed.

**Inference: llama.cpp RPC.** Each helper laptop runs llama.cpp’s RPC server (`ggml-rpc-server`). The main laptop runs `llama-server` (or `llama-cli`) with `--rpc <helper-host>:<port>`. llama.cpp then spreads the model weights and the KV cache across the local device and the remote RPC devices, in proportion to each device's available memory, or according to a ratio you set with `--tensor-split`. The default split mode is layer split, which is pipeline parallelism: each device holds a contiguous block of layers. Build with `-DGGML_RPC=ON`.

**Peer discovery and live display: this ForgeP2P app.** ForgeP2P ships a shared web UI (`forge-ui`) that shows the mesh live. Its Mesh Chat app already demonstrates two machines on the same Wi‑Fi finding each other over mDNS and connecting. local-p2p-inference builds on that pattern: each helper announces the address and port of its llama.cpp RPC server over gossip, the main laptop discovers it on the LAN, and the live mesh view shows which machines are taking part.

**Networking layer: [SwarmNL](https://github.com/algorealmInc/SwarmNL).** SwarmNL is a Rust library for peer-to-peer networking, built on libp2p. Here it carries discovery and mesh communication. It does **not** run the model. Model computation travels over llama.cpp’s own RPC connection.

One detail from Mesh Chat: with swarm-nl v0.2.1, libp2p mDNS isn’t wired into SwarmNL, so `forge-ui` does the mDNS advertising and browsing at the HTTP layer. The peer connection itself still runs over libp2p TCP.

## 3. Why now

- **Small open models are capable enough to matter.** For example, Qwen3.5's 0.8B to 9B models were released under Apache 2.0 in March 2026, and Artificial Analysis rated the 9B the most capable model under 10B parameters on its Intelligence Index ([Artificial Analysis](https://artificialanalysis.ai/articles/qwen3-5-small-models)). A model in this range can run on ordinary laptops, and pooling two of them leaves room for bigger ones.
- **No prompt leaving the room.** All the machines are yours, on your network. Nothing needs an account, an API key or an internet connection.
- **Pipeline parallelism suits mixed hardware and ordinary networks.** Splitting by layers keeps the amount of data sent between machines small, which is why llama.cpp describes layer split as able to tolerate slow links between devices ([llama.cpp multi-GPU docs](https://github.com/ggml-org/llama.cpp/blob/master/docs/multi-gpu.md)). Tensor parallelism, by contrast, needs many small exchanges per layer and depends on a very low-latency link ([Apple MLX, Oct 2026](https://machinelearning.apple.com/research/mlx-distributed-inference)).
- **The ecosystem is moving this way.** Apple has shipped RDMA over Thunderbolt for distributed MLX inference, and exo and llama.cpp's RPC backend both support it. That mainly helps fast clusters, but it shows distributed local inference is being taken seriously.

## 4. Real-world scenario

A small clinic wants help summarising and drafting from patient notes, but can't send those notes to a cloud service. It has three office desktops on its internal network, and none of them can hold the model it wants on its own.

With local-p2p-inference, one desktop acts as the main node and runs `llama-server` / `llama-cli`. The other two run `ggml-rpc-server`. ForgeP2P finds the helpers on the LAN and shows them in the live mesh view. A staff member types a prompt on the main desktop, the model runs across all three machines, and the answer comes back there. The prompt, the patient data and the model all stay on the clinic's own machines.

The same setup works for an air-gapped office with no internet connection at all. See the **`clinic`** branch docs under [`docs/clinic/`](docs/clinic/) (when that branch is checked out).

## 5. Out of scope

**Training and fine-tuning aggregation** (for example, several machines each fine-tuning on their own data and combining the weight updates, as in federated averaging) is a separate, bigger idea. It needs a different stack from llama.cpp RPC and isn't part of this project. It may be explored later.

## Branches per use case

| Branch | Role |
|--------|------|
| **`dev/local-p2p-inference`** | Core of this app: llama.cpp RPC layer split, SwarmNL/forge-p2p discovery, forge-ui mesh view. Milestones **M1** and **M2** land here. (`main` stays templates/scaffolding only.) |
| **`clinic`** | Air-gapped setup docs on top of this core (offline llama.cpp, models, `cargo vendor`) and the trusted-network privacy narrative for clinics / offices that can’t send data to the cloud. |
| **`swarm`** | **Deferred / future work** — latency, packet-drop, and node-drop resilience tests for drone-mesh conditions (paused Dec 14; not required for M1). |

## Architecture

### Components

| Piece | Role |
|-------|------|
| **`llama-cli` / `llama-server` (main)** | Loads the GGUF, runs the prompt, spreads layers/KV across local + `--rpc` devices |
| **`ggml-rpc-server` (helper)** | Exposes CPU/GPU compute over llama.cpp’s RPC TCP port |
| **`local-p2p-inference` helper/main** | SwarmNL node: gossip announce / collect `host:port`, forge-ui app panel + mesh, spawns / supervises the binaries above |
| **`forge-ui`** | Split-pane web UI: app panel + live mesh / event log; dial via Peers tab or localhost/mDNS discovery |
| **SwarmNL (libp2p)** | Peer dial + gossip topic `p2p-inference` — **not** the model data plane |

### Data flow (inference)

1. User types a prompt on **laptop A (main)**.
2. Main runs `llama-cli`/`llama-server` with `--rpc` filled from discovered helpers.
3. Activations / tensor ops for remote layers travel on the **llama.cpp RPC** TCP links to helpers.
4. Completion tokens return to main’s stdout / server API — still on A.

### Discovery flow

1. Each helper joins gossip topic `p2p-inference` and periodically broadcasts a JSON `HelperAnnounce` (`rpc_host`, `rpc_port`, optional free RAM/VRAM).
2. Main joins the same topic (after dialing via bootnode, forge-ui dial, or `--dial-peer-id`).
3. Main dedupes announces and prints/spawns the exact llama.cpp command with `--rpc host:port[,…]`.
4. forge-ui shows both peers when each process pushes `MeshEvent`s (and when the Peers tab discovers the other UI).

### Trust boundary

```text
                    ┌──────── trusted LAN (clinic VLAN / home Wi‑Fi) ────────┐
                    │  prompts + activations stay here; no cloud LLM API     │
                    │  RPC is unencrypted — insiders on this LAN can snoop  │
                    └───────────────────────────────────────────────────────┘
```

“No prompt leaves the room” means **no prompt leaves this LAN**. It does **not** mean activations are confidential from other devices on the same network ([arXiv:2503.09291](https://arxiv.org/abs/2503.09291)).

### Diagram

```mermaid
flowchart LR
  subgraph laptopA [Laptop A — main]
    UI_A[forge-ui :8081]
    APP_A[local-p2p-inference main]
    CLI[llama-cli / llama-server]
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
  APP_A <-.->|SwarmNL gossip + dial\nHelperAnnounce host:port| APP_B
  CLI <-->|llama.cpp RPC\nlayer activations| RPC
```

## Milestones

- **M1:** One prompt, typed on laptop A, is answered by a model running across laptops A and B through llama.cpp RPC, with B's RPC address found through forge-p2p discovery and both laptops shown in the live mesh view.
- **M2:** A model too big to fit on one laptop runs across both, and the UI shows how the layers are split between them.
- **Later:** Encrypted transport between the laptops, so the activations on the LAN can't be read by other devices on the network.

## Ports (app index 3)

| Role   | SwarmNL TCP/UDP | forge-ui | llama.cpp |
|--------|-----------------|----------|-----------|
| helper | 53000 / 53001   | 8080     | RPC worker **50152** (default; avoid 50052 if occupied) |
| main   | 53100 / 53101   | 8081     | `llama-server` on **127.0.0.1:9081** in `--interactive` mode (`--engine-port`, default ui-port + 1000) |

## Using the UI

Run main with `--interactive` (or `INTERACTIVE=1 ./scripts/demo.sh`) and open **http://127.0.0.1:8081**. The left panel is the app; forge-ui's Mesh / Peers tabs and the event log sit around it as usual.

**Coordinator (main)**

1. **Find machines → Load the model across the pool → Ready.** A three-step status explains what is happening. Once `--wait-for-helpers` helpers are announcing, main starts `llama-server --rpc <helpers>` once. The model's layers are copied to the helpers a single time, so later prompts are fast.
2. **Pooled machines.** This machine plus every helper heard on gossip, with its RPC endpoint, memory hint and freshness. A split bar shows how many MiB of weights each machine actually holds, read from llama.cpp's own load log. If the set of helpers changes, a **Reload with N machines** button appears, because llama.cpp fixes its RPC devices at load time.
3. **Prompt.** Free-form, or one of the generic tasks (Summarise, Rewrite plainly, Extract key points, Draft a reply). **Run on pool** (⌘/Ctrl+Enter) streams the answer token by token. **Stop** cancels it.
4. **Receipt.** Every answer lists the model, the machines and helper endpoints used, tokens in and out, time and tok/s.
5. **This session.** Earlier prompts and answers, held only in the browser tab and cleared on reload. Nothing is written to disk.
6. **Where does my prompt go?** The trust boundary in plain words (see *Honest limits*).

If a helper's RPC worker can't be reached, llama.cpp would quietly fall back to local-only. The app treats that as an error and shows llama-server's output, so a pooled run is never claimed falsely.

**Helper.** The helper's UI (http://127.0.0.1:8080) shows whether this machine is lending compute: whether its RPC worker is running, when it last announced, and whether a coordinator is connected. If the worker dies, the helper stops announcing it.

App routes (merged into forge-ui via `with_routes`): `GET /api/inference/status`, `POST /api/inference/generate` (SSE stream), `POST /api/inference/restart`.

## One-machine demo (two processes)

From `apps/local-p2p-inference`:

```bash
# 1) Build llama.cpp with RPC (CPU is fine) — requires >= b12658
./scripts/build-llama.sh

# 2) Fetch a small GGUF (~400MB TinyLlama Q4) into ../../../.cache/models/
./scripts/fetch-model.sh

# 3) Run helper + main end-to-end
./scripts/demo.sh
```

For the web UI instead of a single prompt:

```bash
INTERACTIVE=1 ./scripts/demo.sh   # then open http://127.0.0.1:8081
```

`demo.sh` starts a helper that spawns `ggml-rpc-server`, dials it from main over SwarmNL, waits for a gossip announce, then (by default) runs:

```text
llama-cli -m …/tiny.gguf --rpc 127.0.0.1:50152 -p "…" -n 24 …
```

Open **http://127.0.0.1:8080** (helper) and **http://127.0.0.1:8081** (main) to see both peers in the mesh panel.

Override with env vars: `LLAMA_BIN_DIR`, `MODEL`, `PROMPT`, `N_PREDICT`, `INTERACTIVE`, `CTX_SIZE`, and ports `RPC_PORT`, `HELPER_TCP`, `MAIN_TCP`, `HELPER_UI`, `MAIN_UI`.

## Two real laptops on the same Wi‑Fi

### Shared setup

1. Install Rust stable.
2. On **both** machines, clone this repo (core / `clinic` / `swarm` branch as needed) and build the app:

   ```bash
   cd apps/local-p2p-inference
   cargo build --release
   ```

3. On **both**, build llama.cpp with RPC (**≥ b12658**):

   ```bash
   ./scripts/build-llama.sh
   # binaries: ../../../.cache/llama.cpp/build/bin/{ggml-rpc-server,llama-cli}
   ```

4. On the **main** laptop only, download a GGUF (`./scripts/fetch-model.sh` or your own).

5. Firewall: allow TCP for SwarmNL (`53000` helper / `53100` main), forge-ui (`8080`/`8081` if you want the UI across machines — usually localhost-only), and **RPC** (`50152` on the helper by default). UDP is used by SwarmNL’s transport config as well (`+1` ports).

### Laptop B — helper

Find your LAN IP (e.g. `192.168.1.20`). Then:

```bash
# Optional — ggml-rpc-server alone (llama.cpp >= b12658)
# ../../../.cache/llama.cpp/build/bin/ggml-rpc-server -H 192.168.1.20 -p 50152

cargo run --release -- helper \
  --rpc-host 192.168.1.20 \
  --rpc-port 50152 \
  --spawn-rpc-server \
  --llama-bin-dir ../../../.cache/llama.cpp/build/bin
```

Note the printed `PeerId` and listen multiaddr. Prefer announcing the **LAN IP**, not `127.0.0.1`, so laptop A can reach RPC. The RPC server listens on **localhost by default**; for a second machine to reach it you must pass a LAN bind host (`-H` / `--rpc-host`).

### Laptop A — main

```bash
cargo run --release -- main \
  --model ../../../.cache/models/tiny.gguf \
  --prompt "Say hello in one short sentence." \
  --spawn \
  --llama-bin-dir ../../../.cache/llama.cpp/build/bin \
  --dial-peer-id '<HELPER_PEER_ID>' \
  --dial-addr '/ip4/192.168.1.20/tcp/53000'
```

forge-ui’s Peers tab can also dial (localhost scan / mDNS). For a headless two-laptop run, `--dial-peer-id` / `--dial-addr` is the reliable path.

Main prints the exact `llama-cli … --rpc 192.168.1.20:50152 …` line, then (with `--spawn`) the completion.

### Building llama.cpp yourself

**Require tag `b12658` or newer** (CVE-2026-137567). Prefer the helper script (`./scripts/build-llama.sh`, pins `b12699` by default) or:

```bash
git clone --branch b12699 https://github.com/ggml-org/llama.cpp
cd llama.cpp
cmake -B build -DGGML_RPC=ON -DCMAKE_BUILD_TYPE=Release
cmake --build build -j --target ggml-rpc-server llama-cli llama-server
```

GPU backends (`GGML_CUDA`, etc.) are optional; RPC works with CPU. The worker binary is named `ggml-rpc-server` on current llama.cpp (older checkouts used `rpc-server`).

## CLI summary

```text
local-p2p-inference helper --rpc-port 50152 [--rpc-host LAN_IP] [--spawn-rpc-server]
local-p2p-inference main --model path.gguf --interactive [--ctx-size 4096] [--wait-for-helpers N] [--dial-peer-id …]
local-p2p-inference main --model path.gguf [--spawn] [--prompt …] [--dial-peer-id …]
```

`--interactive` keeps main running with `llama-server` loaded across the pool and takes prompts from the web UI. Without it, main does one run: it prints the `llama-cli` command, and with `--spawn` it runs it (no model is needed for a print-only coordination smoke test).

## Tests

```bash
cargo test
cargo clippy --all-targets -- -D warnings
```

The core integration test boots two SwarmNL nodes in-process and asserts the main side learns the helper RPC address from gossip (no llama.cpp required). The **`swarm`** branch adds lossy/delayed TCP proxy tests for drone-mesh-like conditions.

## What is / isn’t in git

| In git                         | Not in git                          |
|--------------------------------|-------------------------------------|
| Rust app, scripts, README      | `.cache/llama.cpp` build trees      |
| forge-ui panel under `static/` | GGUF models under `.cache/models/`  |
| Clinic/swarm docs on those branches | `vendor/` from `cargo vendor`     |

## Honest limits

- **No speed-up.** Splitting a model this way is mainly about fitting a bigger model than one machine can hold. It doesn't make generation faster. Apple reports that pipeline parallelism "leaves decode speed essentially unchanged" compared with one machine ([Apple MLX](https://machinelearning.apple.com/research/mlx-distributed-inference)).
- **llama.cpp RPC is a proof of concept and insecure.** Its own README says it is "fragile and insecure" and says never to run the RPC server on an open network ([RPC README](https://github.com/ggml-org/llama.cpp/blob/master/tools/rpc/README.md)). A critical bug in the RPC server (CVE-2026-137567, CVSS 9.3) allowed unauthenticated remote writes and was fixed in build b12658 ([VulnCheck advisory](https://www.vulncheck.com/advisories/llama-cpp-b11450-before-b12658-out-of-bounds-write-via-rpc-copy-tensor)). Use llama.cpp **b12658 or later**, and only on a trusted LAN.
- **The RPC server listens on localhost by default.** In the current source, `ggml-rpc-server` binds to `127.0.0.1` on port 50052 unless you pass `--host` / `-H`. For a second laptop to reach it, start it on the helper's LAN address, and make sure the firewall allows that port. This app defaults the coordination CLI to port **50152** (some environments already claim 50052).
- **Activations cross the LAN unencrypted, and they can leak the prompt.** The intermediate values sent between the two laptops are not the plain prompt, but research shows they carry enough information for an attacker who sees them to reconstruct the input ([Prompt Inference Attack, CCS 2025](https://arxiv.org/abs/2503.09291); [Prompt Inversion Attack](https://arxiv.org/abs/2503.09022)). **"No prompt leaves the room" holds only if the room's network is trusted.** Encrypting the transport is a later milestone.
- **Discovery is a convenience, not a security control.** Anyone on the same network can see mDNS announcements.
- SwarmNL gossip mesh formation can be one-way until a re-join; this app re-announces and re-joins periodically.

## Sources

The three most credible, recent sources for this project:

- [Prima.cpp: Fast 30-70B LLM Inference on Heterogeneous and Low-Resource Home Clusters](https://arxiv.org/abs/2504.08791) (Li et al., 2025; revised Jul 2026). Distributed inference across mixed consumer devices, including Wi‑Fi links, with a scheduler that decides how many layers each device runs.
- [Prompt Inference Attack on Distributed Large Language Model Inference Frameworks](https://arxiv.org/abs/2503.09291) (Luo, Yu and Xiao, CCS 2025). Shows that the intermediate outputs sent between machines in split inference can be used to reconstruct the prompt.
- [llama.cpp RPC README](https://github.com/ggml-org/llama.cpp/blob/master/tools/rpc/README.md). The official description of how the RPC backend distributes weights, its caching and RDMA options, and its security warning.
