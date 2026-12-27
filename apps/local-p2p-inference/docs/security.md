# Security floor

llama.cpp RPC is **unauthenticated and unencrypted**. Anyone who can open the helper’s RPC port can send work and observe activations. Research shows activations can leak prompts ([arXiv:2503.09291](https://arxiv.org/abs/2503.09291)).

## CVE pin

Builds before **b12658** are affected by CVE-2026-137567 (unauthenticated OOB write in ggml RPC). `scripts/build-llama.sh` defaults to **b12699** and refuses numeric tags below b12658. `preflight` fails when a detectable tag is older than that.

## Bind vs announce

| Flag | Default | Role |
|---|---|---|
| `--rpc-bind` | `127.0.0.1` | Where `ggml-rpc-server` listens |
| `--rpc-host` | `127.0.0.1` (`join helper`: LAN IP) | What the helper **announces** for others to dial |

Default join does **not** leave RPC on the LAN. Binding `0.0.0.0` or a LAN address is opt-in and prints a warning.

Check:

```bash
# After join helper, RPC should listen on loopback only:
ss -ltnp | grep 50152
# expect 127.0.0.1:50152, not 0.0.0.0:50152
```

## Tunnel survey (no homemade crypto)

SwarmNL 0.2.1 has gossip, Kademlia, and `SendRpc` (app request/response bytes). It does **not** provide a TCP byte-pipe that `llama-cli --rpc host:port` can use. See `src/tunnel.rs`.

This crate does **not** invent a crypto tunnel.

Supported two-machine paths:

1. **Trusted LAN, explicit bind:** helper `--rpc-bind 0.0.0.0 --rpc-host <LAN_IP>` and firewall RPC to household hosts only.
2. **WireGuard** (or similar overlay): bind RPC on the overlay address, or keep localhost and route the overlay.
3. **SSH forward:** helper keeps `--rpc-bind 127.0.0.1`; coordinator runs  
   `ssh -L 50152:127.0.0.1:50152 helper`  
   and announces / dials `127.0.0.1:50152` only on the coordinator after the forward. (The helper announce host must match what main can dial.)

## Peer allowlist

`--allow-peer <PeerId>` (repeatable) makes main ignore helper announces from anyone else. Empty list keeps today’s trusted-LAN default (every announce is eligible).

Allowlist is **not** RPC authentication. It only decides whose announced `host:port` enters `--rpc`. A stranger who can reach an open RPC port is still a problem — keep the bind on localhost or an overlay.

Gossip join is discovery, not access control.
