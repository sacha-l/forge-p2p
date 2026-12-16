# Offline install (air-gapped clinic)

Do the heavy downloads on a **connected** staging machine, then copy artifacts into the clinic LAN. Nothing below invents mirror URLs beyond what the core scripts already use.

## 1. Staging machine (has internet)

### 1a. llama.cpp ≥ b12658 with RPC

```bash
# From apps/local-p2p-inference on this repo
./scripts/build-llama.sh
# Default pin: b12699 (>= b12658 / CVE-2026-137567)
# Override: LLAMA_TAG=b12658 ./scripts/build-llama.sh
```

Copy the whole tree or at least:

```text
.cache/llama.cpp/build/bin/ggml-rpc-server
.cache/llama.cpp/build/bin/llama-cli
# plus the shared libs next to them (libggml*.so, libllama.so, …)
```

Prefer copying the entire `build/bin/` directory so runtime linker paths resolve. On the clinic PCs you only need a CPU build (`-DGGML_RPC=ON`); GPU flags are optional.

Manual equivalent:

```bash
git clone --branch b12699 https://github.com/ggml-org/llama.cpp
cd llama.cpp
cmake -B build -DGGML_RPC=ON -DCMAKE_BUILD_TYPE=Release
cmake --build build -j --target ggml-rpc-server llama-cli
```

### 1b. Pre-download GGUF models

```bash
./scripts/fetch-model.sh
# → ../../../.cache/models/tiny.gguf  (TinyLlama Q4, ~638MB)
```

For a clinic you will likely choose a larger instruct GGUF (still Apache-licensed where required). Download it on the staging box the same way — **do not** commit GGUF files to git. Copy the file(s) to each main desktop’s model directory (helpers do not need the GGUF for RPC offload; only main loads weights).

### 1c. Vendor Rust dependencies

On the staging machine, with network:

```bash
cd apps/local-p2p-inference
cargo fetch
mkdir -p .cargo
cargo vendor vendor > .cargo/config.toml
```

Typical `.cargo/config.toml` snippet written by `cargo vendor`:

```toml
[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"
```

Copy into the clinic repo checkout:

- `apps/local-p2p-inference/vendor/`
- `apps/local-p2p-inference/.cargo/config.toml`
- `apps/local-p2p-inference/Cargo.lock`

Then on an offline PC:

```bash
cd apps/local-p2p-inference
cargo build --release --offline
```

**Do not commit `vendor/`** to the public forge-p2p remote unless maintainers explicitly want that bulk; treat it as a clinic USB/artifact. The core `.gitignore` already keeps `.cache/` out of git.

### 1d. Bundle checklist (USB / encrypted drive)

| Artifact | Needed on |
|----------|-----------|
| `ggml-rpc-server` + libs | every helper (+ optional on main) |
| `llama-cli` / `llama-server` + libs | main |
| GGUF model file(s) | main |
| forge-p2p checkout (this app) | all three |
| `vendor/` + `.cargo/config.toml` | all three (for rebuilds) |
| release binary `target/release/local-p2p-inference` | all three (if you skip rebuilding) |

## 2. Clinic machines (no internet)

1. Install a matching **Rust** toolchain from offline media if you rebuild; or ship only the release binary.
2. Place llama.cpp binaries where `--llama-bin-dir` points (same path on each box simplifies scripts).
3. Place the GGUF on main only.
4. Configure LAN bind/firewall per [lan-config.md](./lan-config.md).
5. Verify with a non-clinical prompt before any patient text.

## 3. Updates

Security fixes (especially llama.cpp RPC) require a new staging build of **≥ b12658**, re-copy binaries, and re-test. Re-vendor crates when `Cargo.lock` changes on the core branch.
