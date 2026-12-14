# Clinic use case — air-gapped LAN inference

This folder documents how to run **local-p2p-inference** in a small clinic (or similar office) that **must not send patient notes to a cloud API**, and that may have **no internet at all** on the consulting-room network.

These docs live on the **`clinic`** branch of [forge-p2p](https://github.com/sacha-l/forge-p2p). The shared core (llama.cpp RPC split + SwarmNL/forge-ui discovery) lives on the core / `main` line; see the [app README](../../README.md).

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

On a connected machine, follow the core [README](../../README.md) `scripts/build-llama.sh` + `fetch-model.sh` + `demo.sh`, then copy `.cache/llama.cpp/build/bin/`, the GGUF, and a vendored crate tree onto the clinic PCs (see offline-install). After that, disconnect and use [lan-config](./lan-config.md) only.
