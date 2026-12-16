# Local P2P inference (home-bureau-llm) — Roadmap (living document)

Last updated: 2026-12-16 by agent (consolidated PoC branches)

## Status

| ID | Milestone | Status | Exit criteria |
|---|---|---|---|
| M0 | Single-machine baseline | Not started | Benchmark numbers on the Mac for a tiny model |
| M0.5 | Simulated cluster on one Mac | Not started | Split run works; network profiles and chaos scenarios run from one command |
| M1 | Two-machine PoC (Mac + XPS) | Not started | A model too big for either runs across both over Ethernet, then Wi-Fi; compare with M0 and CPU offload |
| M2 | Secure link | Not started | RPC reachable only through an authenticated, encrypted tunnel; port scan finds nothing |
| M3 | Auto-cluster | Not started | Discovery, automatic layer map, re-plan on join/leave; sleep/unplug handled |
| M4 | Front door + status | Not started | OpenAI-compatible endpoint, chat UI, plain-language status a non-technical person understands |
| M5 | Model + software lifecycle | Not started | Catalog with fit check and hashes; lockstep updates with rollback |
| M6 | Old PCs + speed-ups | Not started | Join-time hardware probe and tiers; wake-on-LAN; speculative decoding; MoE models |
| M7 | Household pilot | Not started | Weeks of real use with logs on speed, failures and power |

## Current step

**Consolidated (2026-12-16):** `apps/local-p2p-inference` (core + clinic docs + swarm lossy/failover) folded onto this branch alongside `apps/home-bureau-llm`. Extra PoC PRs closed; only PR #5 remains. **Next:** Step 1.0 when green-lit; XPS facts still open.

## Before each step: assessment

- Is this still the best next step? Why?
- Simpler or safer alternative?
- What would make us reorder, split or skip it?

### Pre-step note (seed → 1.0)

- **Still best next?** Yes: simulation-on-one-Mac finds integration bugs before the XPS is required.
- **Simpler alternative?** Skip simulation and go straight to two boxes — rejected: XPS RAM/GPU unknown; localhost simulation is cheaper and safer (bind 127.0.0.1).
- **Reorder/split?** If Metal+RPC build is painful on this agent VM (Linux), do 1.0 binary/docs on Linux CPU first and defer Metal verification to Sacha’s Mac — log in ISSUES if so.

## Decision log

| Date | Decision | Why | Alternatives considered |
|---|---|---|---|
| 2026-12-16 | New app folder `apps/home-bureau-llm` on branch `dev/home-bureau-llm` (not continue only on `dev/local-p2p-inference`) | Sacha asked for a distinct household/simulation project branch; `main` stays templates-only | Extending local-p2p-inference in place — rejected for this outline |
| 2026-12-16 | Iteration 1 = localhost simulation before real XPS | XPS specs unknown; RPC must stay loopback until M2 | Jump to M1 — blocked on hardware facts |
| 2026-12-16 | Research artifact URL noted; full text not yet in-repo | Claude artifact behind Cloudflare from this environment | Inventing research content — forbidden |
| 2026-12-16 | Import full research brief into `docs/research-artifact.md` | Sacha shared artifact URL; headed browser cleared Cloudflare; content is source of truth for “the why” | Leaving stub only — rejected |
| 2026-12-16 | Fold local-p2p-inference + clinic + swarm into `dev/home-bureau-llm`; close extra PoC PRs | Sacha: one branch only, no extra PRs into main | Leaving work split across #3/#4 — rejected |

## Known facts and pinned versions

- llama.cpp commit: *not pinned yet* (must be **b12658+ / v1.1.0+**)
- Models: see [models.lock](./models.lock) (empty until Step 1.1)
- Head: MacBook Pro M1, 16 GB, macOS
- Worker (later): Dell XPS 2017 Linux — **RAM/GPU ask Sacha**

## Open questions

- XPS: how much RAM, and does it have a GPU?
- Does forge-p2p / SwarmNL already give authenticated encrypted channels RPC can tunnel through? (Check before M2; sibling `dev/local-p2p-inference` is discovery-oriented.)
- Can the two laptops be wired with Ethernet for M1?
- ~~Full research write-up~~ → done: [`docs/research-artifact.md`](./docs/research-artifact.md)

## Ideas parked for later

- Mac Thunderbolt 5 RDMA "turbo" path (not available on M1)
- Prefill on one machine, decode on another
- Old-computer tier, power monitoring
- Reuse forge-ui / SwarmNL discovery from `local-p2p-inference` after Iteration 1
