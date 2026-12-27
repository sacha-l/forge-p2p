# Household join

`join` fills cache paths and then calls the same `helper` / `main` runtimes.

## One machine (still the demo)

```bash
./scripts/setup.sh
INTERACTIVE=1 ./scripts/demo.sh
# http://127.0.0.1:8081
```

`demo.sh` forces `--split always` so you can see the pool even though tiny.gguf fits one machine.

## Two laptops

On both: checkout this branch, `./scripts/setup.sh` (model only needed on the coordinator).

Default `--rpc-bind` is localhost, so a second laptop **cannot** dial RPC until you choose a path from [security.md](security.md).

Trusted LAN example (opt-in, unsafe on café Wi-Fi):

```bash
# Laptop B — helper
local-p2p-inference join helper --rpc-bind 0.0.0.0
# prints PeerId, announces detected LAN IP

# Laptop A — coordinator
local-p2p-inference join main --model tiny --interactive --split always \
  --dial-peer-id '<HELPER_PEER_ID>' \
  --dial-addr '/ip4/<HELPER_LAN_IP>/tcp/53000'
```

Prefer WireGuard or SSH if the LAN is shared.

`--split auto` on tiny stays local on A. Pass `--split always` when you want to prove the pool.

## If the Mac sleeps (coordinator offline)

The coordinator **is** the service: it holds the GGUF, `llama-server`, and the prompt UI. Helpers only run `ggml-rpc-server`.

Helpers listen for a gossip heartbeat (`role: main`) on topic `p2p-inference`. They do **not** use `connected_peers` (that count is often 0 even when gossip works).

If a heartbeat was seen and then nothing arrives for 15 seconds (`STALE_AFTER`):

- Helper CLI prints `coordinator offline`
- Helper UI headline: **Coordinator offline**
- Helpers never offer a prompt box (`offers_generation: false`)

Generation stops until the coordinator is back. There is no second coordinator in this plan.
