# Research index — Circle

**Primary artifact:** [Local P2P inference: research brief, piece 1 (the why)](https://claude.ai/artifact/BqbWLxp4NQyfgW8QyJhtMm)

**In-repo copy:** [`research-artifact.md`](./research-artifact.md)

Circle’s brief v2 **reframes** that research into a forge-p2p mesh demo (house → circle → speculative decoding). Use the artifact for A vs B (sharding vs privacy), WAN-vs-LAN split rules, and prior art. Use **[../ROADMAP.md](../ROADMAP.md)** for what we build next.

## TL;DR for implementers

- Sharding buys **capacity**, not single-user speed.
- Privacy is a **network boundary** (“nothing leaves the circle”), not encryption from layer-splitting.
- Split layers only on a fast LAN; across households, route to **whole** models.
- Measurements are the content.

## Brief v2 references (Act 3 / security)

- llama.cpp RPC README / SECURITY / CVE-2026-137567 (b12658+)
- peer-llm, exo, prima.cpp
- PicoSpec, DSD, SpecEdge (edge–cloud speculative decoding)
