# Infra plan — mesh split, CLI, docs

Living plan for the next stage of `local-p2p-inference` on `dev/local-p2p-inference`.  
Goal: make **layer-split over the mesh** easy to run and honest to measure. Do **not** start a second app (Circle stays parked).

## Thesis

Split is for **fitting a model that does not fit on one machine**. The mesh is what makes that split usable (discover helpers, show the pool, fail cleanly). Tiny models already run **faster local-only** (see `reports/3-node-p2p-test.md`: 22 / 15 / 12 tok/s). Infra work must expose that choice, not hide it.

## Rules for this work

1. **Reuse.** Keep `helper` / `main`, `command.rs`, `engine.rs`, `session.rs`, `node.rs`, `protocol.rs`. Scripts call the binary; they do not reimplement spawn/RPC.
2. **Refactor before adding.** Shared paths, ports, preflight, and clap structs move to one place. No second copy of `CACHE` / `BIN_DIR` / `MODEL` / `free_port`.
3. **Every new knob is a CLI flag** with `--help` text, a default, and a docs section.
4. **One step, one commit.** `cargo check && clippy && test` stays green. Scripts that today wrap the demo must keep working.
5. **Security and split land together** for any “easy join” path: do not advertise a LAN-open RPC port as the household default.
6. **Do not rewrite** the UI, gossip protocol, or llama.cpp supervisor unless a step names a specific gap.

## What already exists (do not duplicate)

| Piece | Where | Keep |
|---|---|---|
| Roles `helper` / `main` | `src/main.rs` | Yes — extend, don’t replace |
| llama.cpp argv (`--rpc`, `-ngl 99`, `-c`) | `src/command.rs` | Yes — add flags here |
| Spawn/supervise `llama-server` | `src/engine.rs` | Yes |
| Spawn `ggml-rpc-server` | `src/helper.rs` + `rpc_server_command` | Yes — change bind via CLI |
| Pool / TTL / missing helpers | `src/session.rs` | Yes |
| SwarmNL boot | `src/node.rs` | Yes |
| Build llama.cpp ≥ b12658 | `scripts/build-llama.sh` | Yes |
| Fetch tiny GGUF | `scripts/fetch-model.sh` | Extend with hash + catalog |
| One-machine demo | `scripts/demo.sh` | Thin wrapper around new CLI |
| 3-node harness | `scripts/three-node-scenario.sh` | Keep; share `scripts/lib.sh` |

Known duplication today: `demo.sh` and `three-node-scenario.sh` each define cache paths, binary checks, ports, and helper/main argv. `main.rs` holds two large clap structs. `fetch-model.sh` downloads with no SHA-256.

## Target CLI (additive)

Existing invocations stay valid. New subcommands and flags:

```text
local-p2p-inference preflight [--llama-bin-dir DIR] [--model PATH|ID]
local-p2p-inference models list
local-p2p-inference models fetch <id>
local-p2p-inference join helper [helper flags…]
local-p2p-inference join main --model <id|path> [main flags…]
local-p2p-inference helper …          # unchanged
local-p2p-inference main …            # unchanged
```

`join` fills defaults (cache bin dir, LAN IP for helper, model id → path) and then calls the **same** `helper::run` / `main_role::run`. It is not a second runtime.

### Split and placement flags (on `main`, later `join main`)

| Flag | Default | Meaning |
|---|---|---|
| `--split auto\|always\|never` | `auto` | `never` = local-only. `always` = wait for helpers and use `--rpc`. `auto` = split only if the fit check says the model does not fit here. |
| `--wait-for-helpers N` | `1` (today) | With `--split never`, default becomes `0`. |
| `--ngl N` | `99` when splitting, else omit/`0` as documented | Layers offloaded; expose today’s hard-coded `99`. |
| `--ctx-size N` | `512` / interactive `4096` | Already exists; document. |
| `--model` | required on main | Path or catalog id. |

### Helper / security flags

| Flag | Default after security step | Meaning |
|---|---|---|
| `--rpc-bind ADDR` | `127.0.0.1` | Where `ggml-rpc-server` listens. Replaces using `--rpc-host` as the bind address. |
| `--rpc-host ADDR` | detected LAN IP or `127.0.0.1` | Address **announced** to the mesh (what others dial). |
| `--rpc-port` | `50152` | Unchanged. |
| `--spawn-rpc-server` | off unless `join helper` | Unchanged. |

Until the tunnel exists, docs still say: trusted LAN only; `--rpc-bind` other than localhost is opt-in and unsafe.

### Shared / ops flags (both roles)

`--llama-bin-dir`, `--tcp-port`, `--udp-port`, `--ui-port`, `--boot-peer-id`, `--boot-addr` stay. Add `--config PATH` only if env + flags become unreadable; prefer flags first.

Env vars used by scripts (`MODEL`, `LLAMA_BIN_DIR`, `INTERACTIVE`, …) keep working; the CLI is the source of truth, scripts only set env and call the binary.

## Docs to add (one page per surface)

| File | Covers |
|---|---|
| `docs/cli.md` | Every subcommand and flag, defaults, examples |
| `docs/split.md` | When to split, `--split`, `-ngl`, fit check, expected slowdown |
| `docs/models.md` | Catalog, `models fetch`, SHA-256, `models.lock` |
| `docs/security.md` | RPC bind, CVE pin, tunnel/allowlist when built, port-scan check |
| `docs/join.md` | Two-laptop household path using `join` |
| README | Short “CLI” + “When to split” sections linking the pages above |

Each new flag lands in `docs/cli.md` in the **same step** as the code.

Implementation of steps 6–14 landed together on this branch. `demo.sh` / `three-node-scenario.sh` pass `--split always` because the binary default is now `auto`. Step 14 household hardware proof is documented as a skip in [`bench.md`](bench.md).

## Steps

Each step is small. Refactors that only move code still get a test or a script smoke check.

### Step 6 — Shared script lib + preflight CLI
- Add `scripts/lib.sh` (cache paths, `need_bin`, `free_port`). Point `demo.sh`, `setup.sh`, `three-node-scenario.sh` at it. **No behaviour change.**
- Add `src/cli.rs` (move clap types out of `main.rs`).
- Add `preflight`: binaries, llama.cpp tag ≥ b12658 if detectable, model file exists, ports free.
- Docs: `docs/cli.md` (preflight + existing helper/main flags, copied from `--help`).
- **Exit:** `demo.sh` and `three-node-scenario.sh` still run; `preflight` fails clearly when the model is missing.

### Step 7 — Model catalog + hashed fetch
- Add `models.lock` (id, repo, file, revision, sha256, size).
- `models list` / `models fetch`; `fetch-model.sh` calls the same hasher (script or binary — pick one, don’t do both).
- Docs: `docs/models.md`.
- **Exit:** fetch refuses a bad hash; tiny demo id still produces `.cache/models/tiny.gguf`.

### Step 8 — Expose split knobs (no new policy yet)
- `--ngl`, keep `--ctx-size`, document `-ngl 99`.
- `--split never` maps to empty `--rpc` and `wait_for_helpers=0` unless overridden.
- Docs: `docs/split.md`.
- **Exit:** unit tests on argv for `never` vs default; local-only path unchanged.

### Step 9 — Fit check + `--split auto`
- Probe local RAM (and model file size + headroom). If it fits, `auto` stays local-only and the UI says so.
- If it does not fit, `auto` waits for helpers like today.
- Docs: update `docs/split.md` with the rule and the 3-node numbers.
- **Exit:** unit tests for the fit predicate; demo tiny → local-only under `auto`.

### Step 10 — `join` wrappers
- `join helper` / `join main` resolve bin dir, model id, default ports.
- Helper: detect LAN IP for `--rpc-host`; bind policy from step 11 if already merged, else keep today’s bind but print a warning.
- Docs: `docs/join.md` + README quickstart uses `join` (keep old 3-command demo as “one machine”).
- **Exit:** two processes on localhost via `join` reach the same Ready state as `demo.sh`.

### Step 11 — RPC bind vs announce
- Split `--rpc-bind` (listen) from `--rpc-host` (advertise).
- Default bind `127.0.0.1`. LAN bind is explicit.
- Docs: `docs/security.md` (this step: bind + CVE + “no auth yet”).
- **Exit:** helper test or smoke: default listen is localhost; announce host can differ.

### Step 12 — Tunnel + allowlist (security floor)
- Survey whether SwarmNL streams can carry a TCP forward; if not, document the gap and use a household WireGuard/SSH forward as the supported path — **do not invent a crypto protocol**.
- Allowlist of PeerIds; unknown peers do not get RPC.
- Port scan: default join does not leave RPC on the LAN.
- Docs: `docs/security.md` completed.
- **Exit:** scan + a rejected unknown peer; allowed helper still splits.

### Step 13 — Coordinator gone
- Helpers show coordinator missing; generation is not offered on helpers.
- Docs: `docs/join.md` “if the Mac sleeps”.
- **Exit:** kill main; helper UI/CLI states coordinator offline; no hang.

### Step 14 — Real split proof (needs hardware facts)
- XPS: `free -h`, `lspci`. Pick a model that does not fit the Mac alone.
- Script or `docs/bench.md`: local-only vs split, Ethernet vs Wi-Fi, TTFT, tok/s, RAM.
- **Exit:** report checked in under `reports/`; README cites numbers. Tiny remains the “do not split” example.

### Later (not this plan)
Household RAG + fallback retrieval ladder; second coordinator with the model on disk; speculative decoding.

## Out of scope

Rewriting forge-ui chrome, replacing llama.cpp RPC, merging Circle, exposing RPC to the internet, claiming split speeds up models that already fit.

## Assessment before step 6

- Best next? Yes: shared lib + preflight unblocks every later CLI without new behaviour risk.
- Shows the mesh? Indirectly — later steps do.
- Simpler? Jumping to `join` first would copy more script logic. Refactor first.
