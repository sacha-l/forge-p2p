# Notes pool — plan

Niche layer **on top of** the merged `local-p2p-inference` infra (`dev/local-p2p-inference` after PR #11). Do not rewrite helper/main/engine/RPC split. Do not train weights in the first stage.

## Goal

A household pool of handwritten notes scattered across computer A, laptop B, and a phone. Ask questions from a laptop or phone. The coordinator retrieves matching note text into the context window, then generates with the existing llama.cpp path.

Later (not this first build): LoRA / fine-tune from the same corpus and ship a new GGUF.

## What the mesh already does

- Discovers helpers, splits layers when needed, serves prompts on the coordinator UI.
- Gossip carries discovery and heartbeats only.
- forge-ui binds `127.0.0.1` — a phone cannot open the UI yet.
- Helpers never offer generation.

## What this layer adds

1. **Ingest** — photos or text from a watched folder (and later a phone export).
2. **OCR** — handwriting → text, stored with source device + context tag (e.g. “scattered notes”).
3. **Index** — local search over OCR text (keyword first; embeddings optional).
4. **Retrieve** — before generate, pull top snippets into the prompt. Do not dump the whole corpus into the window (default ctx 512 / interactive ~4096).
5. **Sync** — laptop B and the phone send OCR text (and optionally images) to the coordinator. SwarmNL is for discovery; photo bytes should not ride gossip.
6. **Mobile ask** — serve the prompt UI/API on LAN or WireGuard with a password or device allowlist. Phones talk to the coordinator only. Do not expose helper RPC.

If a device is asleep, its notes are missing unless a copy already lives on the coordinator. Prefer syncing OCR text to the coordinator.

## Non-goals (first stage)

- Updating model weights
- Native iOS/Android store apps
- NAT traversal / internet exposure
- Sending note text or activations to helpers as a second data path
- Replacing llama.cpp

## Steps

### Step 1 — Plan (this document)
Branch `cursor/notes-pool-mesh-e2bd` from merged infra.

### Step 2 — Local ingest + OCR stub
Watched folder on the coordinator. Accept `.txt` immediately; photos go through a pluggable OCR command. Persist a simple index (JSON or SQLite). Tests with fixture notes, no phone required.

### Step 3 — Retrieve into context
`main --interactive` prepends retrieved snippets. UI shows which notes were used. Tests: query hits the right fixture; prompt stays under ctx budget.

### Step 4 — Peer sync
A second process (or CLI `notes sync`) pushes OCR records to the coordinator over an authenticated localhost/LAN HTTP or SwarmNL RPC for **small text**, not gossip floods. Tests: record from “device B” becomes searchable on the coordinator.

### Step 5 — Mobile ask path
Optional `--ui-bind` (default still localhost). Password or allowlist. Document phone browser URL. Tests: bind flag; unauthenticated LAN generate rejected when auth is on.

### Step 6 — Phone ingest notes
Document export/share into the watched folder or sync API. No store app required for v1.

## Success

From the coordinator (then from a phone on the LAN): ask about a fact that exists only in a fixture “laptop B” note and get an answer that cites that note. Helpers still only lend compute.
