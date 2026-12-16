# Trusted-network privacy narrative (clinic briefing)

**Audience:** clinic IT / compliance-minded staff evaluating local-p2p-inference.

## One-sentence pitch

We run a language model across the clinic’s own desktops so notes used in prompts do not need a cloud API — **but only while we trust every device on that LAN.**

## What stays local

- Model weights on clinic disks  
- The typed prompt and any pasted notes, on the main desktop’s process memory  
- Layer computation shared with helper desktops over **llama.cpp RPC on the LAN**

No OpenAI / Anthropic / other hosted API key is required for the inference path described in the ForgeP2P app README.

## Honest residual risk

llama.cpp’s RPC path is documented as a **fragile, insecure proof of concept**. There is **no TLS** on that link in the stock server.

Intermediate **activations** cross the switch. They are not the raw UTF-8 prompt, yet peer-reviewed work shows an attacker who can observe split-inference traffic may **recover the input** ([CCS 2025 — arXiv:2503.09291](https://arxiv.org/abs/2503.09291)).

So:

| Claim | Status |
|-------|--------|
| “We don’t call a cloud LLM API” | True for this architecture |
| “No prompt leaves the building” | True only if the **building network** is the trust boundary |
| “Safe on guest Wi‑Fi / flat office LAN with unknown devices” | **False** — treat as out of policy |
| “Discovery prevents eavesdropping” | **False** — mDNS/gossip are not access control |

## Controls that match the threat model

1. Dedicated VLAN or physically isolated switch for the three desktops  
2. Firewall: RPC port only from those hosts  
3. llama.cpp **≥ b12658** (critical RPC fix)  
4. No port-forward of RPC to the internet  
5. Defer real PHI until encrypted RPC (core “Later” milestone) is available — or accept LAN-insider risk in writing  

## What we are not claiming

- Faster generation than one machine (pipeline split is about **capacity**, not speedup)  
- Federated training / weight averaging  
- HIPAA certification of this POC  

For install steps see [offline-install.md](./offline-install.md) and [lan-config.md](./lan-config.md).
