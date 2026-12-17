# Circle: private AI mesh on forge-p2p — Roadmap (living document)

Last updated: 2026-12-17 by agent (project seed from brief v2)

## Thesis

The network shapes how inference happens. Every milestone should exercise forge-p2p.

## Status

| ID | Milestone | Status | Exit criteria |
|---|---|---|---|
| M0 | Baseline on the Mac | Not started | Benchmark numbers for tiny models |
| M1 | Simulated circle on one Mac (Acts 1+2) | Not started | 3 simulated peers; layer split over forge-p2p; routing to "cousin"; profiles + chaos from one command |
| M2 | Real house: Mac + XPS | Not started | Split model over LAN through forge-p2p; Ethernet vs Wi-Fi numbers |
| M3 | No boss: any front door + failover | Not started | Ask from either machine; lid close recovers or fails cleanly |
| M4 | Real circle across households | Not started | A remote trusted peer joins by invite through NATs; revoke works |
| M5 | Act 3: speculative decoding across peers | Not started | Benchmarks vs plain remote across latency profiles |
| M6 | Trust and status UI | Not started | Plain-language view: who's in the circle, who saw which prompt, health |
| M7 | Lifecycle | Not started | Model catalog with fit check and hashes; lockstep updates with rollback |
| M8 | Pilot with family | Not started | Weeks of real use; logs on speed, failures, power |

## Current step

**Project seed (2026-12-17):** create `dev/circle-llm` off `main`, README, this roadmap, ISSUES, research copy, forge-state/plan stubs. **Next:** Step 1.0 — survey forge-p2p capabilities and fill the table below (before any llama.cpp build).

## forge-p2p capability table

| Need | Supported? | Notes / gap |
|---|---|---|
| Discovery on LAN | *TBD Step 1.0* | forge-ui mDNS is HTTP-layer; swarm-nl v0.2.1 does not wire libp2p mDNS — verify |
| Peer identity / keys | *TBD Step 1.0* | SwarmNL / libp2p PeerId + keypairs (`.pk8`) |
| Encrypted streams | *TBD Step 1.0* | Confirm Noise (or equivalent) on app streams; tunnel llama.cpp RPC only over these |
| NAT traversal / relay | *TBD Step 1.0* | Critical for Act 2 / M4 |
| Membership: invite / revoke | *TBD Step 1.0* | If missing, log gap for 1.4 |
| Capability advertisement | *TBD Step 1.0* | Memory, models served — likely app-level gossip on top of forge-p2p |

## Before each step: assessment

- Still the best next step? Why?
- Does it show off forge-p2p?
- Simpler or safer alternative? What would make us reorder or skip it?

### Pre-step note (seed → 1.0)

- **Still best?** Yes: without a capability table we risk building features that don’t exercise the library.
- **Shows forge-p2p?** Survey itself maps demo needs to library APIs.
- **Simpler alternative?** Jump to llama.cpp baseline — rejected until we know how traffic will ride on streams.
- **Skip/reorder?** If agent VM is Linux-only, document Metal verification as Mac-side; still do capability survey here.

## Decision log

| Date | Decision | Why | Alternatives considered |
|---|---|---|---|
| 2026-12-17 | New app `apps/circle-llm` on fresh branch `dev/circle-llm` off `main` | Brief v2: reframe to Circle; do not build on parked clinic / home-bureau | Continue `dev/home-bureau-llm` — rejected per brief |
| 2026-12-17 | Iteration 1 = whole circle simulated on one Mac (Acts 1+2) | Prove mesh + routing before real XPS / cousin | Jump to M2 — blocked on XPS specs and real remote peer |
| 2026-12-17 | App path: `apps/circle-llm/` | Matches forge convention; separate from parked `local-p2p-inference` / home-bureau trees | Reuse home-bureau folder name — rejected (new framing) |

## Pinned versions

- llama.cpp commit: *not pinned yet* (must be **b12658+ / v1.1.0+**)
- Models: see [models.lock](./models.lock)

## Open questions

- XPS: RAM and GPU?
- Does llama.cpp expose anything usable for remote draft verification, or do we build a verify service? (Act 3 / M5)
- Real remote peer for M4: who, and where?
- Exact forge-p2p surface for invite/revoke and NAT (fill in Step 1.0)

## Parked ideas

- Old-computer tier (join-time hardware probe, wake-on-LAN, power monitoring)
- Hospital / multi-site case study (same mesh, more buildings)
- Mac Thunderbolt 5 RDMA turbo path (not available on M1)
- Speculative decoding across peers (Act 3) until Iteration 2 spike
- Ideas from parked `dev/home-bureau-llm` / clinic branches — consult only; do not merge unless Sacha asks
