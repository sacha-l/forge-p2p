# Circle — Issues log

Surprising failures and design inputs. Each entry: **what**, **repro**, **implication**, **status**.

```
## YYYY-MM-DD — short title

- **What:** …
- **Repro:** …
- **Implication:** …
- **Status:** open | noted | fixed
```

---

## Seed (2026-12-17)

No runtime issues yet — Iteration 1 not started.

### Known constraints (from brief / research, not failures)

- **rpc-server has no auth / no encryption.** Bind `127.0.0.1` only; reach only through forge-p2p streams. Real LAN/WAN exposure waits until the mesh is the only path.
- **CVE-2026-137567** — require llama.cpp **b12658+ / v1.1.0+**.
- **Never layer-split across the internet** — demonstrate once under `cross-town` in Step 1.5 with numbers.
- **Parked prior work:** `dev/home-bureau-llm`, `clinic`, `swarm` — not the build base for Circle.
