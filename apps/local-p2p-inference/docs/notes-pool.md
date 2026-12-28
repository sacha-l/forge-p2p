# Household notes pool

Retrieve scattered notes into the prompt. Weights are **not** updated in this stage.

## What you can test

Fixture notes live in [`../fixtures/notes/`](../fixtures/notes/):

| Device folder | Fact |
|---|---|
| `computer-a/kitchen.txt` | spare key in the blue tin |
| `laptop-b/garden.txt` | tomatoes planted on **12 April** |
| `phone/wifi.txt` | guest wifi `maple-leaf` |
| `phone/slip.png` + sidecar | plumber on Tuesday |

```bash
cd apps/local-p2p-inference
./scripts/notes-demo.sh
# open http://127.0.0.1:8081
# ask: When were the tomatoes planted?
```

The demo starts a coordinator with `--notes-demo`. If llama.cpp and `tiny.gguf` are present, the loaded model answers from the retrieved notes. If llama.cpp is missing, answers quote the matching notes and the UI says **No language model loaded**. Helpers are not required.

## CLI

```bash
local-p2p-inference notes ingest --household --dir fixtures/notes
local-p2p-inference notes search --query "tomatoes planted"
local-p2p-inference notes list
local-p2p-inference notes sync --to http://127.0.0.1:8081 --dir fixtures/notes/laptop-b --device laptop-b
```

`main --notes-demo` defaults `--notes-dir` to the fixture tree. Pass `--notes-dir ~/Notes` for your own folder. First-level directories are treated as device names.

OCR: set `NOTES_OCR` to a command that prints text for an image path, or install `tesseract`, or drop `photo.png.txt` next to the photo.

## Phone / LAN

Default UI bind is localhost. A phone on the same Wi-Fi needs:

```bash
UI_BIND=0.0.0.0 UI_PASSWORD=choose-a-token ./scripts/notes-demo.sh
```

Then open `https://<coordinator-lan-ip>:8081`, accept the self-signed certificate warning (or trust `.cache/ui-tls/cert.pem`), and type the password in the page form.

LAN bind always serves HTTPS so the password and notes are encrypted on the Wi-Fi. The password is accepted only as `X-Notes-Token` or `Authorization: Bearer`. It is not accepted in the URL.

LAN bind without `--ui-password` generates a token and prints it. Helper RPC is not exposed by this flag.

For `notes sync` against the LAN HTTPS UI:

```bash
local-p2p-inference notes sync --to https://<coordinator-lan-ip>:8081 \
  --dir fixtures/notes/laptop-b --device laptop-b \
  --token "$UI_PASSWORD" --ca-cert .cache/ui-tls/cert.pem
```

## Sync

Laptop B (or a phone export dropped in a folder) sends **OCR text**, not photos, to the coordinator:

`POST /api/notes/sync` with `{ "device": "laptop-b", "records": [ ... ] }`.

Gossip still carries discovery only. If a device is asleep, its notes are missing unless they were already synced.

## Later

LoRA / fine-tune from the same corpus is out of scope here. See [`notes-pool-plan.md`](notes-pool-plan.md).
