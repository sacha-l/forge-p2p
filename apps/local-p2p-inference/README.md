# local-p2p-inference

Proof-of-concept: **split one LLM across two machines on a trusted LAN** using [llama.cpp](https://github.com/ggml-org/llama.cpp)’s RPC backend, with [SwarmNL](https://github.com/algorealmInc/SwarmNL) only for **discovery and coordination**.

SwarmNL does **not** run inference. Helpers announce `ggml-rpc-server` `host:port` (plus optional free RAM/VRAM) over gossip. The main node collects announces, fills `--rpc`, and prints or spawns `llama-cli`. Both roles embed **forge-ui** so peers show up in the mesh view.

> **Security (two layers):**
>
> 1. **Trusted LAN only.** `ggml-rpc-server` has **no auth** (llama.cpp documents RPC as an insecure PoC). Bind with `-H 0.0.0.0` only on a home/office LAN; **never** expose it to the public internet. Treat the LAN as the trust boundary — prompts must not leave the room.
> 2. **Minimum llama.cpp version: `b12658`.** CVE-2026-137567 (disclosed 2026-11-26) is a critical unauthenticated out-of-bounds write in ggml RPC (`RPC_CMD_COPY_TENSOR`) affecting builds **b11450 … b12657**. Use **`b12658` or newer** (this repo’s `scripts/build-llama.sh` defaults to `b12699`). See [GHSA-8fqh-8p37-cc5h](https://github.com/advisories/GHSA-8fqh-8p37-cc5h) / [b12658 release notes](https://github.com/ggml-org/llama.cpp/releases/tag/b12658).

## Ports (app index 3)

| Role   | SwarmNL TCP/UDP | forge-ui | llama.cpp RPC (`ggml-rpc-server`) |
|--------|-----------------|----------|-------------------------------------|
| helper | 53000 / 53001   | 8080     | **50152** (default; avoid 50052 if occupied) |
| main   | 53100 / 53101   | 8081     | — (client via `--rpc`) |

## One-machine demo (two processes)

From `apps/local-p2p-inference`:

```bash
# 1) Build llama.cpp with RPC (CPU is fine)
./scripts/build-llama.sh

# 2) Fetch a small GGUF (~400MB TinyLlama Q4) into ../../../.cache/models/
./scripts/fetch-model.sh

# 3) Run helper + main end-to-end
./scripts/demo.sh
```

`demo.sh` starts a helper that spawns `ggml-rpc-server`, dials it from main over SwarmNL, waits for a gossip announce, then runs:

```text
llama-cli -m …/tiny.gguf --rpc 127.0.0.1:50152 -p "…" -n 24 …
```

Open **http://127.0.0.1:8080** (helper) and **http://127.0.0.1:8081** (main) to see both peers in the mesh panel.

Override paths with env vars: `LLAMA_BIN_DIR`, `MODEL`, `PROMPT`, `N_PREDICT`.

## Two real laptops on the same Wi‑Fi

### Shared setup

1. Install Rust stable.
2. On **both** machines, clone this repo branch and build the app:

   ```bash
   cd apps/local-p2p-inference
   cargo build --release
   ```

3. On **both**, build llama.cpp with RPC:

   ```bash
   ./scripts/build-llama.sh
   # binaries: ../../.cache/llama.cpp/build/bin/{ggml-rpc-server,llama-cli}
   ```

4. On the **main** laptop only, download a GGUF (`./scripts/fetch-model.sh` or your own).

5. Firewall: allow TCP for SwarmNL (`53000` helper / `53100` main), forge-ui (`8080`/`8081` if you want the UI across machines — usually localhost-only), and **RPC** (`50152` on the helper by default). UDP is used by SwarmNL’s transport config as well (`+1` ports).

### Laptop B — helper

Find your LAN IP (e.g. `192.168.1.20`). Then:

```bash
# Terminal A: optional — ggml-rpc-server alone (llama.cpp >= b12658)
# ../../../.cache/llama.cpp/build/bin/ggml-rpc-server -H 0.0.0.0 -p 50152

cargo run --release -- helper \
  --rpc-host 192.168.1.20 \
  --rpc-port 50152 \
  --spawn-rpc-server \
  --llama-bin-dir ../../../.cache/llama.cpp/build/bin
```

Note the printed `PeerId` and listen multiaddr. Prefer announcing the **LAN IP**, not `127.0.0.1`, so laptop A can reach RPC.

### Laptop A — main

```bash
cargo run --release -- main \
  --model ../../.cache/models/tiny.gguf \
  --prompt "Say hello in one short sentence." \
  --spawn \
  --llama-bin-dir ../../.cache/llama.cpp/build/bin \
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
cmake --build build -j --target ggml-rpc-server llama-cli
```

GPU backends (`GGML_CUDA`, etc.) are optional; RPC works with CPU. The worker binary is named `ggml-rpc-server` on current llama.cpp (older checkouts used `rpc-server`).

## CLI summary

```text
local-p2p-inference helper --rpc-port 50152 [--rpc-host LAN_IP] [--spawn-rpc-server]
local-p2p-inference main --model path.gguf [--spawn] [--prompt …] [--dial-peer-id …]
```

Requires **llama.cpp ≥ b12658** (CVE-2026-137567). `scripts/build-llama.sh` pins `b12699` by default.

Without `--spawn`, main only prints the command (no model required for a coordination smoke test).

## Tests

```bash
cargo test
cargo clippy --all-targets -- -D warnings
```

The integration test boots two SwarmNL nodes in-process and asserts the main side learns `127.0.0.1:50052` from gossip (no llama.cpp required).

## What is / isn’t in git

| In git                         | Not in git                          |
|--------------------------------|-------------------------------------|
| Rust app, scripts, README      | `.cache/llama.cpp` build trees      |
| forge-ui panel under `static/` | GGUF models under `.cache/models/`  |

## Limitations / next milestone ideas

- Mesh formation can be one-way until a re-join; the app re-announces and re-joins periodically.
- No auth on `rpc-server` — trusted LAN only.
- Next milestone: multi-helper selection by free RAM/VRAM, optional `llama-server` HTTP UI, and automatic LAN-IP detection for `--rpc-host`.
