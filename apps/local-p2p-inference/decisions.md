# local-p2p-inference — design decisions

## Step 1 — Gossip for helper announcements (not SwarmNL RPC)

- **Context**: Helpers must advertise `host:port` for llama.cpp's `rpc-server` to the main node.
- **Options**: Gossip broadcast vs SwarmNL `SendRpc` vs DHT record.
- **Decision**: Gossip on a fixed topic (`p2p-inference`).
- **Trade-off**: No per-peer delivery guarantee; mitigated by periodic re-announce. Avoids SwarmNL RPC handler limitations (bare `fn` pointer, no peer id on receive, 3s poll floor).

## Step 1 — Skip forge-ui for this POC

- **Context**: Repo apps usually embed forge-ui; the task marks UI as nice-to-have.
- **Decision**: CLI-only like the early echo-gossip shape — keep the demo focused on coordination + llama.cpp command printing.
- **Trade-off**: No mesh visualizer; stdout shows PeerId, announces, and the final command.

## Step 1 — Optional `--spawn` only

- **Context**: Running llama.cpp needs a local build with `-DGGML_RPC=ON` and a GGUF model.
- **Decision**: Default is print the command; `--spawn` optionally execs it.
- **Trade-off**: Tests never need llama.cpp or model downloads.

## Step 1 — Port base 53000

- **Context**: Port formula is `50000 + (app_index * 1000) + (node_index * 100)`. This is the 4th registered app (index 3).
- **Decision**: Default helper TCP/UDP `53000`/`53001`; main `53100`/`53101`. Tests use `49000+`.

## Security — pin llama.cpp >= b12658 (CVE-2026-137567)

- **Context**: Nov 26, 2026 disclosure of a critical unauthenticated OOB write in ggml RPC (`copy_tensor`) for builds b11450–b12657.
- **Decision**: `scripts/build-llama.sh` defaults to tag `b12699`, refuses numeric tags `< b12658`, and README documents the floor + trusted-LAN requirement.
- **Trade-off**: Demo tracks a release tag rather than floating `master`, so rebuilds are reproducible and patched.

## Default RPC port 50152 (not 50052)

- **Context**: On this cloud VM, TCP `50052` is already LISTEN with no owning process (env/infra), so `ggml-rpc-server` failed to bind and llama-cli silently fell back to local CPU.
- **Decision**: Default `--rpc-port` / demo script to `50152`; helper waits for TCP accept before announcing; main treats `Failed to connect` on stderr as a hard error.
