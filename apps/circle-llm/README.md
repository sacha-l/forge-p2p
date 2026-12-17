# Circle

**A private AI mesh on forge-p2p:** peers find each other, share trust and encrypted streams, and the **network shapes how inference runs** — not just a pipe to someone’s server.

| | |
|---|---|
| **Repo** | [`sacha-l/forge-p2p`](https://github.com/sacha-l/forge-p2p) |
| **Branch** | `dev/circle-llm` (fresh off `main`) |
| **Owner** | Sacha Lansky |
| **Engine** | [llama.cpp](https://github.com/ggml-org/llama.cpp) (RPC for local layer split; whole-model serve for remote peers) |
| **Transport** | forge-p2p / SwarmNL — discovery, identity, encrypted streams |
| **Status** | Iteration 1 planned — **whole circle simulated on one Mac** |

`main` stays templates only. **Do not build on parked clinic / home-bureau branches**; this app replaces the earlier “household LLM, simulation first” brief with the Circle framing.

---

## Demo thesis

If the P2P layer is only a VPN to a remote Ollama, this is a VPN demo. Circle is interesting only where the **mesh changes how the model runs**:

- **No machine is in charge.** Any peer can be the front door; if one sleeps, the rest still answer.
- **Peers find each other** and advertise memory / models; the plan adapts — no hard-coded IPs.
- **Identity and encryption per peer.** llama.cpp RPC has no auth/encryption (and CVE-2026-137567); bind engines to `127.0.0.1` and reach them **only through forge-p2p**.
- **Crossing networks** without a central server everyone must trust.

**Honest novelty (say this in write-ups):** remote access (Tailscale + Ollama) and in-house pooling (exo, prima.cpp, llama.cpp RPC) already exist; edge–cloud speculative decoding is published research. **What’s ours:** doing discovery, trust, local split, and cross-household whole-model routing on a serverless mesh — with **honest benchmarks as the content**.

---

## Three acts

| Act | Story |
|-----|--------|
| **1 — The house** | Mac + XPS find each other. A model too big for the Mac alone is layer-split over forge-p2p. Ask from either machine. Lid close → clean fail / re-plan; next question works. |
| **2 — The circle** | A trusted “cousin” peer joins by invite. Peers advertise whole models; requests route to the best peer. Revoke → access stops. UI says which peer saw the prompt. |
| **3 — Network shapes inference** | Weak laptop drafts locally; cousin verifies (speculative decoding). Benchmark vs plain remote across latency profiles. *(Iteration 2 spike — out of scope for Iteration 1.)* |

**Research rules:** never split one model across the internet (WAN RTT kills chat). Split layers only on a fast LAN; across households, share **whole** models and route.

---

## Hardware

| Machine | Facts | Role |
|---------|--------|------|
| MacBook Pro | M1, 16 GB unified, 256 GB SSD | Real head for Iteration 1; holds models |
| Dell XPS | 2017 Linux; RAM/GPU **TBD — ask Sacha** | Simulated in Iteration 1 (8/16 GB CPU profiles); real peer in M2 |
| “Cousin” | Doesn’t exist yet | Simulated remote peer + WAN latency profiles |

---

## Iteration 1 (current focus)

Prove Acts 1 and 2 end-to-end on the Mac alone with simulated peers and networks.

| Step | Goal |
|------|------|
| **1.0** | Survey forge-p2p capabilities; capability table + how llama.cpp rides on streams |
| **1.1** | Single-node baseline (Metal + RPC build ≥ b12658); tiny GGUF; `results/baseline.json` |
| **1.2** | Three localhost peers (`mac`, `xps-2017`, `cousin`); discovery + live peer list |
| **1.3** | Act 1: layer split through forge-p2p; port scan clean |
| **1.4** | Act 2: whole-model route to cousin; invite/revoke or log gap |
| **1.5** | Network profiles + household chaos (+ one cross-town split to show why we don’t WAN-shard) |
| **1.6** | `scripts/run-scenarios` + `ITERATION-1.md` |

Living plan: **[ROADMAP.md](./ROADMAP.md)**. Surprises: **[ISSUES.md](./ISSUES.md)**. Research: **[docs/research-artifact.md](./docs/research-artifact.md)**.

---

## Agent rules (every session)

1. Read **ROADMAP.md** first; update after every step.
2. Decision log before each step (best next? shows off forge-p2p? simpler/safer?).
3. Small, testable iterations; never leave the branch broken.
4. Keep **peer layer / inference / routing / privacy** as separate modules.
5. Log surprises in **ISSUES.md**.
6. Don’t invent facts — check `--help` / docs / version.
7. Ask before exposing ports beyond localhost, large downloads, or pushing to `main`.

---

## References (short)

- llama.cpp RPC security / CVE-2026-137567 → pin **b12658+ / v1.1.0+**
- peer-llm, exo, prima.cpp; PicoSpec / DSD / SpecEdge for Act 3
- Full list in the brief and research artifact
