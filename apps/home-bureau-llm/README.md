# home-bureau-llm

**A household LLM:** several machines at home pool their memory to run one open-weight model that is too big for any single machine — and **no prompt leaves the home network**.

| | |
|---|---|
| **Repo** | [`sacha-l/forge-p2p`](https://github.com/sacha-l/forge-p2p) |
| **Branch** | `dev/home-bureau-llm` |
| **Owner** | Sacha Lansky |
| **Engine** | [llama.cpp](https://github.com/ggml-org/llama.cpp) RPC (`llama-server` head + `rpc-server` / `ggml-rpc-server` workers) |
| **Status** | Iteration 1 planned — **simulation first** on one Mac |

`main` in this repo stays templates and scaffolding only. This app lives entirely on **`dev/home-bureau-llm`**.

---

## What this project is about

Cloud APIs are convenient, but household prompts (notes, drafts, private chat) should not need to leave the building. Running a model on one laptop hits a hard memory wall — especially on an M1 MacBook with fixed 16 GB unified memory.

**home-bureau-llm** splits one GGUF model **by layers** across machines on a trusted home LAN:

1. A **head node** holds the model file and runs `llama-server` (or `llama-cli`).
2. One or more **workers** run llama.cpp’s RPC server and hold contiguous blocks of layers.
3. Activations travel over llama.cpp’s RPC TCP link. Discovery, UI, and secure tunnels are later milestones — Iteration 1 does **not** invent those yet.

Sharding (fitting a bigger model) and privacy (nothing leaves the home) are **separate** concerns. Code and claims for each stay separate; see [ROADMAP.md](./ROADMAP.md).

---

## Hardware (planned)

| Machine | Facts | Role |
|---------|--------|------|
| **MacBook Pro** | Apple M1, 16 GB unified, 256 GB SSD, macOS | **Head.** Downloads and holds models. Runs everything in Iteration 1. |
| **Dell XPS** | 2017-ish Linux; RAM/GPU **TBD — ask Sacha** (`free -h`, `lspci`) | Real worker at milestone **M1**. In Iteration 1 it is **simulated** as an old CPU-only laptop (e.g. 8 GB / 16 GB memory profiles). |

Memory on the M1 cannot be upgraded; an external drive only stores files and is too slow to run a model from.

---

## Non-negotiable constraints

- **llama.cpp ≥ b12658 / v1.1.0+** (CVE-2026-137567; RPC has no auth/encryption — maintainers say never expose it on an open network).
- Iteration 1: bind RPC and servers to **`127.0.0.1` only**. Never `0.0.0.0`.
- **Same llama.cpp commit** on every node; pin and record it in the roadmap.
- **SHA-256** every GGUF against Hugging Face before use (`models.lock`).
- **No telemetry / cloud calls** at runtime; downloads only in explicit setup.
- **Reproducible:** one setup command, one scenarios command.

---

## Iteration 1 (current focus): one Mac, simulated second machine

Goal: on the MacBook alone, run a model split between the real Mac (head, Metal) and one or more **simulated workers**, then apply realistic network conditions and household chaos — **before** wiring the XPS.

| Step | Goal |
|------|------|
| **1.0** | Repo survey, llama.cpp build with Metal + `-DGGML_RPC=ON`, `scripts/setup` |
| **1.1** | Single-node baseline (M0) on a tiny ~0.5–1B GGUF → `results/baseline.json` |
| **1.2** | Localhost `rpc-server` as “node B”; confirm layer split; optional Linux container with memory cap |
| **1.3** | Network emulation (Toxiproxy or similar): ethernet / wifi-good / wifi-bad profiles |
| **1.4** | Household chaos scripts (sleep, kill, restart, version mismatch, port exposure, model-too-big) |
| **1.5** | `scripts/run-scenarios` + `ITERATION-1.md` write-up |

**Out of scope for Iteration 1:** real second machine, tunnels/encryption, discovery, UI, auto-updates. Park ideas in the roadmap.

Living plan: **[ROADMAP.md](./ROADMAP.md)**. Surprises: **[ISSUES.md](./ISSUES.md)**. Research: **[docs/research-artifact.md](./docs/research-artifact.md)** (piece 1 — the why) · index **[docs/research.md](./docs/research.md)**.

---

## Agent rules (every session)

1. Read **ROADMAP.md** before doing anything; update it after every step.
2. Before each step, write a **Decision log** entry (still best next step? simpler option? skip/reorder?).
3. Small, testable iterations; never leave the repo broken between steps.
4. Keep **sharding** and **privacy** modules/claims separate.
5. Log failures in **ISSUES.md** with repro and design implications.
6. Don’t invent tool behaviour — check `--help` / docs / version.
7. Ask before irreversible or external actions (expose ports beyond localhost, push to `main`, delete data).

---

## How this relates to `local-p2p-inference`

ForgeP2P already has [`dev/local-p2p-inference`](https://github.com/sacha-l/forge-p2p/tree/dev/local-p2p-inference) — SwarmNL gossip + forge-ui discovery coordinating llama.cpp RPC. **home-bureau-llm** is a **new** app branch focused on the **household simulation → real second box** path (Metal head, chaos scenarios, benchmarks). It may later reuse discovery/UI ideas from that sibling; Iteration 1 does not depend on merging them.

---

## Quick links

- llama.cpp RPC README (security warning): see [docs/research.md](./docs/research.md)
- CVE-2026-137567: fixed from **b12658** / **v1.1.0** onward
- prima.cpp (home clusters): https://arxiv.org/abs/2504.08791
