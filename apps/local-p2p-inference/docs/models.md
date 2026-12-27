# Model catalog

Pinned GGUF files live in [`models.lock`](../models.lock). Each entry has `id`, Hugging Face `repo` / `file` / `revision`, `sha256`, `size_bytes`, and `local_name`.

## Commands

```bash
local-p2p-inference models list
local-p2p-inference models fetch tiny
./scripts/fetch-model.sh          # builds the binary if needed, then `models fetch tiny`
```

`models fetch` downloads to `.cache/models/<local_name>` (override cache with `LLAMA_CACHE`), writes a `.partial` file, checks SHA-256, then renames. A wrong hash deletes the partial file and fails.

If the file is already present, fetch **re-checks** the hash instead of trusting the filename.

`--model tiny` on `main` / `join main` resolves the catalog id to that path and verifies the hash. A filesystem path is used as-is.

## Demo model

| Field | Value |
|---|---|
| id | `tiny` |
| file | TinyLlama-1.1B-Chat Q4_K_M |
| sha256 | `9fecc3b3cd76bba89d504f29b616eedf7da85b96540e490ca5824d3f7d2776a0` |
| size | 668788096 bytes |
| local | `.cache/models/tiny.gguf` |

The hash is the Hugging Face LFS oid for that file. Scripts and the CLI share this one hasher (the Rust binary). Bash does not keep a second copy of the digest logic.
