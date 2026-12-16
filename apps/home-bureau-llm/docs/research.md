# Research notes — home-bureau-llm

**Owner:** Sacha Lansky  
**Primary research artifact (Claude):** https://claude.ai/artifact/BqbWLxp4NQyfgW8QyJhtMm  

> **Status:** The artifact URL could not be fetched from the agent environment (Cloudflare challenge).  
> **Action for Sacha:** paste the research doc here, or drop a file under `docs/` (e.g. `docs/research-artifact.md`) and link it from this page. Until then, the agent brief in the project kickoff is the working source of truth.

---

## Working summary (from agent brief — Iteration 1)

### Problem

Run an open-weight LLM that is **too large for one household machine** by **sharding layers** across machines, while keeping **prompts and completions on the home network**.

### Engine choice

**llama.cpp RPC:**

- Head: holds the GGUF, runs `llama-server` / `llama-cli` with `--rpc host:port`.
- Workers: `rpc-server` / `ggml-rpc-server` hold layer blocks.
- Same **commit** of llama.cpp on every node.
- Security: no auth/encryption on the RPC path → localhost-only until a tunnel (M2).

### Why simulation first

1. XPS RAM/GPU unknown.
2. Find hang / clean-fail behaviour (sleep, kill, version skew) before depending on a second box.
3. Measure how Wi-Fi-like latency/jitter hurts tokens/s vs Ethernet assumptions.

### Model plan

| Phase | Model | Notes |
|-------|--------|--------|
| Iteration 1 tests | Tiny ~0.5–1B GGUF Q4 | Fast scenarios |
| M1 PoC (later) | Qwen 3 30B A3B Q4 (~17 GB) | Needs ~16 GB+ on XPS as well as Mac; confirm before download |

Always record repo, file, revision, SHA-256 in `models.lock`.

### Related work (reference links)

- llama.cpp RPC README (security, `-c` cache): https://sources.debian.org/src/llama.cpp/8064%2Bdfsg-1/tools/rpc/README.md
- llama.cpp SECURITY.md: https://sources.debian.org/src/llama.cpp/8064%2Bdfsg-2/SECURITY.md
- CVE-2026-137567: https://www.oflight.co.jp/en/columns/llama-cpp-cve-2026-137567-rpc-server-fix-2026
- Mixed Metal + CUDA RPC benchmarks: https://github.com/kjaiswal/llama-cpp-distributed-benchmarks
- prima.cpp (home clusters over Wi-Fi): https://arxiv.org/abs/2504.08791
- peer-llm (encrypted P2P mesh on llama.cpp RPC): https://github.com/p2plabsxyz/peer-llm
- exo: https://github.com/exo-explore/exo

### Sibling ForgeP2P work

`dev/local-p2p-inference` explores SwarmNL discovery + forge-ui around the same RPC engine. Reuse is an M3/M4 question, not Iteration 1.

---

## Placeholder for full research document

_Paste the Claude artifact (or export) below this line once available._

```
[research document — pending]
```
