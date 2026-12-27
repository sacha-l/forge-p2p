# When to split

Layer-split is for **fitting a model that does not fit on one machine**. It is not a speed-up. The 3-node tiny run measured:

| Pool | tok/s (tiny.gguf, same prompt) |
|---|---|
| Local-only | 22.02 |
| 2-node | 15.00 |
| 3-node | 11.55 |

Source: [`reports/3-node-p2p-test.md`](../reports/3-node-p2p-test.md). TinyLlama Q4_K_M is the “do not split” example.

## `--split`

| Value | Behaviour |
|---|---|
| `auto` (default) | Local-only if the [fit check](#fit-check) says the model fits this machine. Otherwise wait for helpers and pass `--rpc`. |
| `always` | Wait for helpers (default `--wait-for-helpers 1`) and pass `--rpc`. Used by `demo.sh`. |
| `never` | Never pass `--rpc`. Default `--wait-for-helpers` becomes `0` unless you override it. |

## `-ngl`

`--ngl` (default **99**) is llama.cpp’s layer-offload count. The coordinator used to hard-code `99` whenever `--rpc` was set. It is now a flag. Local-only runs still pass `-ngl` so a local GPU can take layers.

## Fit check

A model **fits** when:

```text
file_bytes + 20% of file_bytes + 512 MiB  ≤  available RAM
```

- Linux: `MemAvailable` from `/proc/meminfo`.
- macOS: `hw.memsize` (total RAM, an upper bound — not free RAM).
- If RAM cannot be probed, or the model file is missing, the check reports **does not fit**, so `auto` prefers the pool rather than guessing.

The UI local-only banner states when the loaded engine has an empty `--rpc` list. `--split auto` on a fitting model is expected local-only, not a failed pool.

## Demo vs household

- One-machine demo of the mesh: `INTERACTIVE=1 ./scripts/demo.sh` (`--split always`).
- Household coordinator with a model that already fits: `join main --model tiny --interactive` (`auto` → local).
- Model that does not fit: `auto` waits for helpers. See [bench.md](bench.md) for hardware proof status.
