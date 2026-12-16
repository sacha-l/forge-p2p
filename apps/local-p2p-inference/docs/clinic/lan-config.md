# LAN-only configuration (three desktops)

Assume a private subnet, e.g. `192.168.50.0/24`, with **no** default route to the internet on clinic endpoints (or a firewall that denies outbound model APIs).

Example addresses:

| Host | LAN IP | SwarmNL TCP | RPC |
|------|--------|-------------|-----|
| main | `192.168.50.10` | `53100` | client |
| helper-a | `192.168.50.11` | `53000` | `50152` |
| helper-b | `192.168.50.12` | `53200` (pick unique) | `50152` |

Use unique SwarmNL ports per process if multiple helpers share one box; on separate desktops the defaults are fine if only one node runs per machine (second helper should pass `--tcp-port` / `--udp-port` / `--ui-port` explicitly).

## Bind RPC to the LAN IP

`ggml-rpc-server` defaults to **127.0.0.1**. Other desktops cannot connect unless you bind a reachable address:

```bash
# On helper-a (LAN IP 192.168.50.11)
ggml-rpc-server -H 192.168.50.11 -p 50152
# or via the app (from apps/local-p2p-inference):
cargo run --release -- helper \
  --rpc-host 192.168.50.11 \
  --rpc-port 50152 \
  --spawn-rpc-server \
  --llama-bin-dir /opt/llama/bin \
  --tcp-port 53000 \
  --ui-port 8080
```

Announce the **same** host you bind (`--rpc-host`), never `127.0.0.1`, or main will discover an unusable endpoint.

Prefer binding the specific LAN IP over `0.0.0.0` when the machine has multiple interfaces; if you must use `0.0.0.0`, still **announce** the LAN IP and rely on firewall rules to block non-LAN sources.

## Firewall

Allow only clinic subnet sources:

```text
TCP 50152  — ggml-rpc-server (helpers)
TCP 53000  — SwarmNL helper (adjust per node)
TCP 53100  — SwarmNL main
UDP 53001 / 53101 — SwarmNL UDP companions
TCP 8080 / 8081 — forge-ui (optional; often localhost-only)
```

Example nftables sketch (adapt interface names):

```nft
table inet clinic_p2p {
  chain input {
    type filter hook input priority 0;
    ct state established,related accept
    iif "lo" accept
    ip saddr 192.168.50.0/24 tcp dport { 50152, 53000, 53100, 53200 } accept
    ip saddr 192.168.50.0/24 udp dport { 53001, 53101, 53201 } accept
    # drop RPC from elsewhere
    tcp dport 50152 drop
  }
}
```

**Do not** forward 50152 through the building edge firewall.

## Main node

```bash
cargo run --release -- main \
  --model /models/clinic-instruct.gguf \
  --prompt "Summarise this note in one sentence." \
  --spawn \
  --llama-bin-dir /opt/llama/bin \
  --dial-peer-id '<helper-a PeerId>' \
  --dial-addr '/ip4/192.168.50.11/tcp/53000' \
  --wait-for-helpers 2 \
  --tcp-port 53100 \
  --ui-port 8081
```

Main does not take `--rpc-host`; it fills `--rpc` from gossip announces after dialing helpers. Helper CLI uses `--spawn-rpc-server` (not a separate flag name on main).

After both helpers announce, main should print something like:

```text
llama-cli … --rpc 192.168.50.11:50152,192.168.50.12:50152 …
```

## No internet needed at runtime

Once binaries, model, and (if rebuilding) `vendor/` are present:

- Discovery uses LAN mDNS/gossip only.
- Inference uses llama.cpp RPC on the LAN only.
- forge-ui is local HTTP on each desktop.

If DNS or NTP are blocked, that is fine for this stack; use numeric IPs in `--dial-addr` / `--rpc-host`.

## Operational checklist

- [ ] llama.cpp build ≥ b12658 on every helper and main  
- [ ] Helpers bind and announce LAN IPs  
- [ ] Firewall limits RPC to the clinic subnet  
- [ ] Test prompt with synthetic text before patient notes  
- [ ] Staff understand activations are readable on the LAN ([privacy.md](./privacy.md))  
