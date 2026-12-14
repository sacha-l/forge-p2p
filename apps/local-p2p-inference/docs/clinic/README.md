# Clinic use case — air-gapped LAN inference

This folder documents how to run **local-p2p-inference** in a small clinic (or similar office) that **must not send patient notes to a cloud API**, and that may have **no internet at all** on the consulting-room network.

These docs live on the **`clinic`** branch of [forge-p2p](https://github.com/sacha-l/forge-p2p). The app core (llama.cpp RPC split + SwarmNL/forge-ui discovery) lives on **`dev/local-p2p-inference`**; `main` is templates/scaffolding only. See the [app README](../../README.md).

## Run the demo (same machine, two processes)

From this branch (or from `dev/local-p2p-inference`), the verified localhost path is:

```bash
git checkout clinic
cd apps/local-p2p-inference

# llama.cpp >= b12658 with -DGGML_RPC=ON (script defaults to b12699)
./scripts/build-llama.sh

# ~638MB TinyLlama Q4 → ../../../.cache/models/tiny.gguf
./scripts/fetch-model.sh

# helper (ggml-rpc-server on :50152) + main (discovers --rpc via gossip, spawns llama-cli)
./scripts/demo.sh
```

What `demo.sh` exercises (flags match the CLI):

| Step | Command / flag |
|------|----------------|
| Helper | `local-p2p-inference helper --rpc-host 127.0.0.1 --rpc-port 50152 --spawn-rpc-server --llama-bin-dir … --tcp-port 53000 --ui-port 8080` |
| Main | `… main --model …/tiny.gguf --spawn --dial-peer-id <helper> --dial-addr /ip4/127.0.0.1/tcp/53000 --tcp-port 53100 --ui-port 8081` |

UIs: helper http://127.0.0.1:8080 · main http://127.0.0.1:8081  

For **three real clinic desktops**, skip `demo.sh` and follow [lan-config.md](./lan-config.md) (`--rpc-host <LAN_IP>`, firewall, `--wait-for-helpers 2`).

## Who this is for

Three office desktops on an **internal** network:

| Role | Machine | Runs |
|------|---------|------|
| Main | Front-desk / clinician PC | `local-p2p-inference main` + `llama-cli` / `llama-server` + GGUF |
| Helper 1 | Spare desktop | `local-p2p-inference helper` + `ggml-rpc-server` |
| Helper 2 | Spare desktop | same as Helper 1 |

None of the three needs enough RAM alone for the chosen model; together they share layers via llama.cpp RPC.

## Privacy narrative (read this first)

**Goal:** prompts and patient text never leave the clinic’s machines.

**What this setup actually guarantees:**

- No cloud account, API key, or outbound model API is required.
- Weights and prompts stay on clinic-owned disks and RAM **if** the LAN is closed and RPC is not exposed beyond it.

**What it does *not* guarantee:**

- llama.cpp RPC sends **activations** (intermediate tensors) between main and helpers **unencrypted**.
- Research shows those intermediates can be enough to **reconstruct the prompt** ([Prompt Inference Attack, CCS 2025, arXiv:2503.09291](https://arxiv.org/abs/2503.09291); related [arXiv:2503.09022](https://arxiv.org/abs/2503.09022)).
- Therefore **“no prompt leaves the room” holds only on a trusted network** — staff Wi‑Fi / wired VLAN where you trust every device and operator. Discovery (mDNS/gossip) is a convenience, not access control.
- Encrypting the RPC transport is a **later** milestone on the core roadmap, not part of this clinic docs branch.

Also use **llama.cpp ≥ b12658** (CVE-2026-137567) and never expose `ggml-rpc-server` to the public internet ([RPC README](https://github.com/ggml-org/llama.cpp/blob/master/tools/rpc/README.md)).

## Doc map

1. [Offline install](./offline-install.md) — build llama.cpp offline, pre-download GGUFs, `cargo vendor`
2. [LAN-only configuration](./lan-config.md) — bind RPC to LAN IP, firewall, three-desktop checklist
3. [Trusted-network narrative](./privacy.md) — short briefing you can hand to clinic IT

## Quick path (when the room *does* have a one-time internet window)

1. On a connected staging PC: run the [demo steps above](#run-the-demo-same-machine-two-processes) (or the same scripts from [app README](../../README.md)).
2. Copy `../../../.cache/llama.cpp/build/bin/`, the GGUF, and (for rebuilds) a `cargo vendor` tree onto clinic PCs — see [offline-install.md](./offline-install.md).
3. Disconnect from the internet and use [lan-config.md](./lan-config.md) only.
