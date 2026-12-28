# CLI — local-p2p-inference

Every subcommand and flag. Defaults match `local-p2p-inference --help`.

Scripts (`demo.sh`, `setup.sh`, `three-node-scenario.sh`, `fetch-model.sh`) call this binary. They share paths via `scripts/lib.sh` (`LLAMA_CACHE`, `LLAMA_BIN_DIR`, `MODEL`).

## Subcommands

| Command | Purpose |
|---|---|
| `preflight` | Check RPC binary, optional model, optional free ports |
| `models list` | Print `models.lock` ids and whether the file is present |
| `models fetch <id>` | Download a catalog GGUF and verify SHA-256 |
| `join helper` | Helper with cache defaults, spawn RPC, detect LAN announce IP |
| `join main --model <id\|path>` | Main with cache defaults; catalog id resolves to a path |
| `helper` | Existing helper role |
| `main --model <id\|path>` | Existing coordinator role |
| `notes ingest\|list\|search\|sync` | Household notes index (see [notes-pool.md](notes-pool.md)) |

```bash
local-p2p-inference preflight --llama-bin-dir ../../../.cache/llama.cpp/build/bin --model tiny
local-p2p-inference models list
local-p2p-inference models fetch tiny
local-p2p-inference join helper
local-p2p-inference join main --model tiny --interactive --split auto
```

## `preflight`

| Flag | Default | Meaning |
|---|---|---|
| `--llama-bin-dir DIR` | `.cache/llama.cpp/build/bin` or `LLAMA_BIN_DIR` | Directory with `ggml-rpc-server` / `llama-server` / `llama-cli` |
| `--model PATH\|ID` | none | File must exist; catalog id must already be fetched |
| `--port N` | none (repeatable) | Localhost TCP port must be free |

Fails if the RPC binary is missing, the model is missing, a listed port is busy, or a detectable llama.cpp tag is older than **b12658** (CVE-2026-137567).

## `helper` and `join helper`

| Flag | Default | Meaning |
|---|---|---|
| `--rpc-host ADDR` | `127.0.0.1` (`join helper`: detected LAN IP) | Address **announced** to the mesh |
| `--rpc-bind ADDR` | `127.0.0.1` | Address `ggml-rpc-server` **listens** on |
| `--rpc-port N` | `50152` | llama.cpp RPC port |
| `--tcp-port` / `--udp-port` | `53000` / `53001` | SwarmNL |
| `--ui-port` | `8080` | forge-ui |
| `--free-ram-mb` / `--free-vram-mb` | none | Optional hints in the announce |
| `--announce-every-secs` | `3` | Heartbeat interval |
| `--boot-peer-id` / `--boot-addr` | none | SwarmNL bootnode |
| `--spawn-rpc-server` | off (`join helper`: on) | Spawn `ggml-rpc-server` |
| `--llama-bin-dir` | cache bin dir if unset after join/fill | llama.cpp binaries |

`join helper` never binds RPC on the LAN by itself. Two laptops need `--rpc-bind 0.0.0.0` on a trusted LAN, or a WireGuard/SSH forward (see [security.md](security.md)).

## `main` and `join main`

| Flag | Default | Meaning |
|---|---|---|
| `--model PATH\|ID` | required unless `--notes-demo` | GGUF path or catalog id (`tiny`) |
| `--notes-dir DIR` | none (`fixtures/notes` with `--notes-demo`) | Folder to retrieve into prompts; first-level dirs are device names |
| `--notes-device NAME` | `coordinator` | Label when `--notes-dir` is a flat folder |
| `--notes-demo` | off | Interactive notes pool; extractive answers if llama.cpp is missing |
| `--ui-bind ADDR` | `127.0.0.1` | forge-ui listen address. `0.0.0.0` needs a password and serves HTTPS |
| `--ui-password TOKEN` | none | Required for app APIs when set. Auto-generated on LAN bind. Header only, never a URL query |
| `--ui-tls-cert PATH` | none | PEM cert for UI HTTPS. LAN bind generates `.cache/ui-tls/` if omitted |
| `--ui-tls-key PATH` | none | PEM key; required with `--ui-tls-cert` |
| `--prompt` | `Say hello in one short sentence.` | One-shot prompt |
| `--n-predict` | `32` | One-shot token cap |
| `--ctx-size` | `512` | Context window (`4096` is typical for interactive paste) |
| `--tcp-port` / `--udp-port` | `53100` / `53101` | SwarmNL |
| `--ui-port` | `8081` | forge-ui |
| `--wait-for-helpers N` | `1` | With local-only (`--split never`, or `auto` when the model fits) the default becomes `0` unless you pass this flag |
| `--discovery-timeout-secs` | `45` | One-shot wait |
| `--spawn` | off | Run `llama-cli` (otherwise print the command) |
| `--llama-bin-dir` | cache bin dir if unset | llama.cpp binaries |
| `--boot-peer-id` / `--boot-addr` | none | SwarmNL bootnode |
| `--dial-peer-id` / `--dial-addr` | none | Immediate dial (used by `demo.sh`) |
| `--interactive` | off | Keep `llama-server` loaded; prompts from the UI |
| `--engine-port` | `ui-port + 1000` | Local `llama-server` HTTP port |
| `--split auto\|always\|never` | `auto` | See [split.md](split.md) |
| `--ngl N` | `99` | llama.cpp `-ngl` (layers offloaded) |
| `--allow-peer ID` | empty = everyone | Repeatable PeerId allowlist |

`demo.sh` and `three-node-scenario.sh` pass `--split always` so the tiny demo still exercises the pool. A bare `main --model tiny` uses `auto` and stays local when the model fits.

## `notes`

| Command | Flags | Meaning |
|---|---|---|
| `notes ingest` | `--dir` `--device` `--index` `--household` | Scan a folder into the JSON index |
| `notes list` | `--index` | Print indexed notes |
| `notes search` | `--query` `--index` `--limit` | Keyword search |
| `notes sync` | `--to URL` `--dir` `--device` `--index` `--token` `--household` `--ca-cert` `--tls-insecure` | POST records to a coordinator |

Default index: `.cache/notes-index.json`. Details: [notes-pool.md](notes-pool.md).

## Environment used by scripts

| Variable | Default |
|---|---|
| `LLAMA_CACHE` | `<repo>/.cache` |
| `LLAMA_BIN_DIR` | `$LLAMA_CACHE/llama.cpp/build/bin` |
| `MODEL` | `$LLAMA_CACHE/models/tiny.gguf` |
| `INTERACTIVE` | `0` (`demo.sh`) |
