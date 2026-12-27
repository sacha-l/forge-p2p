# Split proof / bench

## Hardware skip (this implementation environment)

Step 14 asks for a model that does **not** fit one machine, on real household hardware (Mac + XPS: `free -h`, `lspci`), Ethernet vs Wi-Fi, TTFT, tok/s, RAM.

This Cloud Agent VM does not have that pair of machines, the XPS facts, or a too-large GGUF. No new multi-machine numbers were measured here.

## What is already measured

[`reports/3-node-p2p-test.md`](../reports/3-node-p2p-test.md) is the existing **localhost** 3-process run on tiny.gguf:

- Split **works** (weights land on RPC devices).
- Split is **slower** than local-only on a model that already fits (22.02 / 15.00 / 11.55 tok/s).

Tiny remains the do-not-split example. Re-run on a machine with llama.cpp + the model:

```bash
./scripts/setup.sh
./scripts/three-node-scenario.sh
```

The harness now passes `--split always` so `auto` does not collapse the tiny run to local-only.

## When household hardware is available

1. Record `free -h` and GPU info on each machine.
2. Pick a GGUF that fails the [fit check](split.md) on the coordinator alone.
3. Measure local fail/swap vs split, Ethernet vs Wi-Fi: TTFT, tok/s, RAM.
4. Add `reports/` and update this page. Do not claim a speed-up for models that already fit.
