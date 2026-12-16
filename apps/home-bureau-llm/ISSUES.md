# home-bureau-llm — Issues log

Surprising failures and design inputs. Each entry: **what happened**, **how to reproduce**, **what it means for the design**.

Format:

```
## YYYY-MM-DD — short title

- **What:** …
- **Repro:** …
- **Implication:** …
- **Status:** open | noted | fixed
```

---

## Seed (2026-12-16)

No runtime issues yet — Iteration 1 not started.

### Known constraints (from brief / public sources, not failures)

- **rpc-server has no auth / no encryption.** Maintainers warn against open networks. Iteration 1 binds `127.0.0.1` only; real LAN waits for M2.
- **CVE-2026-137567** (unauthenticated OOB write, CVSS 9.8): builds b11450 through but not including b12658, and v1.0.0. **Require b12658+ / v1.1.0+.**
- **Research artifact Cloudflare:** headless fetch hit “Just a moment…”; headed Chrome cleared it. Full text now in `docs/research-artifact.md` (imported 2026-12-16). Public URL `/public/artifacts/...` returned Page not found.
