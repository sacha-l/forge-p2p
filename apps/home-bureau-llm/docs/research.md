# Research notes — home-bureau-llm

**Owner:** Sacha Lansky  
**Primary research artifact:** [Local P2P inference: research brief, piece 1 (the why)](https://claude.ai/artifact/BqbWLxp4NQyfgW8QyJhtMm#d9d33192-4de3)

**In-repo copy:** [`research-artifact.md`](./research-artifact.md) (imported Dec 16, 2026 from the rendered Claude artifact).

---

## How to use this

- For **why** A (sharding) and B (privacy) are separate, and what combining them means: read the artifact.
- For **what we build next**: [`../ROADMAP.md`](../ROADMAP.md) and the Iteration 1 agent brief in the project README.
- Do not invent facts that contradict the artifact; if unsure, re-check a linked source.

## TL;DR (from the artifact)

- **Sharding buys capacity, not speed** for a single user — usually slower than one machine that can hold the model.
- **Privacy is a network boundary**, not a property of the split. Activations between shards can leak prompts if peers are untrusted.
- **Household LLM = A + B:** idle home machines pool memory for a 30–70B-class model; nothing leaves the LAN. Expect ~1–2 tok/s for 70B over Wi-Fi on modest hardware (prima.cpp).
- Honest framing: fun, private, useful with spare machines — a single good machine wins whenever the model fits.

## Working model plan (Iteration 1+)

| Phase | Model | Notes |
|-------|--------|--------|
| Iteration 1 tests | Tiny ~0.5–1B GGUF Q4 | Fast scenarios |
| M1 PoC (later) | Qwen 3 30B A3B Q4 (~17 GB) | Confirm XPS RAM before download |

Pin repo / file / revision / SHA-256 in [`../models.lock`](../models.lock).

## Sibling ForgeP2P work

`dev/local-p2p-inference` explores SwarmNL discovery + forge-ui around the same RPC engine. Reuse is an M3/M4 question, not Iteration 1.
