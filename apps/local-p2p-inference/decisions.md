# local-p2p-inference — design decisions

## Notes pool LAN auth (2026-12-28)

- **Decision**: Non-loopback `--ui-bind` serves HTTPS with rustls. A self-signed cert is generated under `.cache/ui-tls/` unless `--ui-tls-cert` / `--ui-tls-key` are set. The UI password is compared in constant time after SHA-256, and only from `X-Notes-Token` or `Authorization`. Query-string tokens are rejected.
- **Why**: A LAN password on plain HTTP is visible on the Wi-Fi. A password in the URL lands in browser history and logs. `==` can leak a matching prefix through timing.
- **Extractive demo**: When no model is loaded, the panel banners **No language model loaded** and quoted answers start with `Quoted notes (no language model loaded)`.

## Notes pool — retrieve, do not train (2026-12-27)

- **Decision**: First stage indexes OCR/text from household devices and prepends matching snippets to the prompt. No weight updates.
- **Why**: The user asked for photos/notes from computer A, laptop B, and a phone to be askable now; training is a later step.
- **Demo**: `--notes-demo` answers extractively when llama.cpp is absent so the pool can be tested on this VM.
- **Mobile**: `--ui-bind` plus password. Default remains localhost.
- **Sync**: HTTP OCR records to the coordinator, not gossip floods.



## Next stage — infra CLI (2026-12-27)

- **Decision**: Implement the infra plan on this app: shared CLI, hashed models, `--split`, RPC bind vs announce, allowlist, coordinator heartbeat. Do not start Circle or rewrite helper/main/engine.
- **Why**: The 3-node report already shows split works and is slower on tiny.gguf. The gap is usability, honest `--split auto`, and RPC exposure — not a second codebase.
- **Reuse**: `join` / `preflight` / `models` call existing run paths. Scripts share `lib.sh`. `fetch-model.sh` calls `models fetch` (one hasher).
- **Tunnel**: SwarmNL 0.2.1 cannot carry llama.cpp TCP. No homemade crypto; document WireGuard/SSH.
- **Step 14**: Real too-large-model LAN bench skipped here (no XPS/Mac pair). Existing 3-node tiny report stands.
- **Plan**: [`docs/infra-plan.md`](docs/infra-plan.md).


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

## Step 5 — forge-ui app panel (supersedes "Skip forge-ui for this POC")

- **Context**: The app panel was a placeholder and main exited after one llama-cli run, so the UI had nothing to use.
- **Decision**: A generic "local inference pool" panel, not tied to one industry. Main shows a status stepper, the pooled machines with the measured weight split, a prompt workspace with generic presets, streaming output with a run receipt, and in-tab history. Helper shows "lending compute" status. Per workflow §1a the panel has no peer list or dial form, because forge-ui's chrome owns those.
- **Trade-off**: History lives only in the browser tab (it is lost on reload) so prompts are never written to disk.

## Step 5 — Interactive mode keeps llama-server loaded (not llama-cli per prompt)

- **Context**: Each llama-cli run reloads the model and copies every remote layer to the helpers again.
- **Decision**: `main --interactive` starts `llama-server --rpc … -ngl 99` once, bound to 127.0.0.1, and proxies `/v1/chat/completions` (streamed) through `POST /api/inference/generate` as SSE. One-shot llama-cli mode is unchanged for `demo.sh` and scripting.
- **Trade-off**: llama.cpp fixes RPC devices at load time, so a changed pool needs an explicit reload (the UI offers it). If the pool shrinks, the next prompt can fail until you reload.

## Step 5 — Weight split comes from llama.cpp's own log

- **Decision**: Run llama-server with `-lv 4` and parse `… <DEVICE> model buffer size = N MiB`. `RPC[host:port]` maps to that helper; every other device (CPU, Metal, CUDA…) counts as this machine.
- **Why**: At the default verbosity llama.cpp b12699 prints no buffer lines. Parsing gives real numbers without patching llama.cpp. It is best-effort: if the format changes, the bar hides and the rest still works.

## Step 5 — Connection tracking uses `num_established`

- **Context**: forge-ui's discovery can dial a peer the app already dialed. When the duplicate connection closes, `ConnectionClosed` fires while another connection is still open.
- **Decision**: Treat a peer as disconnected only when `num_established == 0`. Before this, both sides reported 0 peers (and the mesh dropped the node) while gossip was still flowing.

## Step 5 — Shut down on SIGTERM as well as Ctrl-C

- **Context**: On SIGTERM the process died without dropping its children, which orphaned `llama-server` / `ggml-rpc-server`. An orphaned llama-server kept holding the helper's single RPC client slot.
- **Decision**: Both roles stop on Ctrl-C or SIGTERM (`node::shutdown_signal`). That runs the normal teardown: the helper kills its worker, and main's supervisor drops its `kill_on_drop` child.

## Polish — llama-cli `--single-turn` + `-ngl 99` for one-shot

- **Context**: llama.cpp ≥ b12699 made `llama-cli` conversational; `-p` alone left an interactive session after the first answer. Without `-ngl`, RPC helpers often got no layers.
- **Decision**: One-shot argv always includes `--single-turn`; when `--rpc` is set it also passes `-ngl 99` (same intent as interactive `llama-server`).

## Polish — explicit local-only / helper-lost UI

- **Context**: Requirement: never silently claim a pooled run when the engine has an empty `--rpc` list or helpers dropped after load.
- **Decision**: Status JSON gains `local_only` and `missing_endpoints`; the panel shows banners + confirm-before-reload when no helpers are live. Engine log line says `LOCAL ONLY` when starting without RPC.

## Polish — demo process-group cleanup

- **Context**: Orphaned `ggml-rpc-server` after Ctrl-C / crash blocked the next demo on the RPC port.
- **Decision**: `demo.sh` starts the helper under `setsid`, kills the process group on EXIT/INT/TERM, and frees demo-owned ports at start and teardown. `setup.sh` wraps build-llama + fetch-model for the 3-command quickstart.

## Polish — reap crashed llama-server (no zombies)

- **Context**: When a helper's RPC worker dies mid-session, llama.cpp aborts `llama-server`. The stderr reader already flipped `engine` to `error`, but the supervisor only `wait()`ed the child on the next `Start` or on shutdown, leaving a `<defunct>` zombie until then.
- **Decision**: The engine supervisor periodically `try_wait()`s the running child and clears it (updating status if needed) so a helper dropout cannot leave a zombie while the UI shows the failure.

## 3-node scenario harness — gossip relay without discovery dial

- **Context**: Measuring whether helper-2 announces reach main through the mesh (not only via forge-ui localhost auto-dial).
- **Decision**: `scripts/three-node-scenario.sh` places helper-2’s UI on `:8095` (outside main’s discovery probe range `8079..=8082`), boots helper-2 onto helper-1, and dials only helper-1 from main. Success criterion: main sees `127.0.0.1:50153` while `machines[].connected` for that endpoint is `false`.
- **Trade-off**: Slightly less convenient multi-UI demo layout; clearer proof of gossipsub relay for the report.
