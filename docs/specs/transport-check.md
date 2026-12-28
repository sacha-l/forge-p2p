# Spec: transport check — iroh vs SwarmNL (libp2p) on real home networks

Status: ready to build · Owner: Sacha · Written 28 Dec 2026
Research context: Sacha's P2P-for-AI research notebook, Study plan 3 and F16.

## Branch

Build this on its own branch, created from `main`:

```
git checkout main && git pull
git checkout -b dev/transport-check
```

Do not merge into `main` or any other branch. Open a PR only when asked.

## Why

We need to decide whether SwarmNL should keep libp2p as its transport (and be built out) or move to iroh. Opinions differ, so we measure. The question:

> On the networks a family actually uses, does iroh connect peers directly more often, faster, and more reliably than libp2p, when libp2p is configured properly with hole punching on?

This is a throwaway proof of concept. It is not a product and it should not change SwarmNL's public API.

## Hypotheses (fixed before any data)

- **H7a:** iroh gets a direct (hole-punched) connection more often than libp2p across the same network pairs. Published reference points: libp2p DCUtR about 70% ± 7.1% (Trautwein et al., IMC '26, peer-reviewed); iroh about 90% (vendor-reported).
- **H7b:** iroh reaches a working connection (direct or relayed) faster, and recovers faster after a wifi-to-mobile switch.
- **H7c:** when direct fails, both relays carry a 50 MB file at over 2 MB/s.

## Kill lines (fixed before any data)

- iroh's direct-connection rate is not at least 10 percentage points above libp2p, and connect times are similar → stay on libp2p and build out SwarmNL.
- Neither stack gets direct connections from mobile data → the family plan needs relays by design; relay cost and privacy become the main question.
- iroh only wins with n0's hosted relays, not with our self-hosted relay → the advantage is n0's infrastructure, not iroh.

## What to build

One Cargo workspace at `apps/transport-check/` with three crates:

```
apps/transport-check/
  probe-iroh/       # binary: iroh endpoint
  probe-libp2p/     # binary: libp2p swarm, via SwarmNL if possible
  common/           # shared CLI, test protocol, JSONL output
  analyze/          # script or small binary that turns JSONL into a table
  README.md         # how to run, configs used, results
```

Both probes must behave identically from the outside: same CLI, same test protocol, same output format.

### CLI (both probes)

```
probe-<stack> listen  --name <label> --out results.jsonl
probe-<stack> dial    --peer <addr-or-ticket> --name <label> --network <label> \
                      --attempts 30 --out results.jsonl
```

- `listen` prints the address or ticket to give to the dialer, then waits.
- `--network` is a free-text label for the dialer's network (e.g. `home-paris`, `mobile-4g`, `cafe-wifi`).
- Both sides write JSONL.

### Test protocol per attempt

1. Fresh endpoint/swarm (no warm connection reuse between attempts).
2. Dial the peer. Record time to first working connection (`t_connect_ms`) and whether that first path is direct or relayed.
3. Wait up to 15 s for an upgrade to a direct path. Record `t_direct_ms` (null if it never upgrades).
4. Ping 10 times; record median RTT.
5. Send 1 MB, then 50 MB, receiver verifies a BLAKE3 hash. Record throughput and which path carried the bytes.
6. Close cleanly. Wait 20 s before the next attempt.

### Optional roaming test (dial side on a laptop tethered to a phone)

Start a 50 MB transfer on wifi, switch the laptop to the phone hotspot mid-transfer. Record whether the transfer survives and the time until bytes flow again (`t_recover_ms`).

### Output: one JSON object per attempt

```json
{
  "stack": "iroh|libp2p",
  "relay": "n0|self|libp2p-self",
  "dialer_network": "home-paris",
  "listener_network": "home-lyon",
  "attempt": 7,
  "ts": "2027-01-04T19:12:03Z",
  "connected": true,
  "first_path": "direct|relay",
  "t_connect_ms": 812,
  "t_direct_ms": 2310,
  "final_path": "direct|relay",
  "rtt_ms_median": 34,
  "mb_s_1mb": 4.1,
  "mb_s_50mb": 11.8,
  "bytes_over_relay": 0,
  "hash_ok": true,
  "t_recover_ms": null,
  "error": null
}
```

## Stack configuration

### probe-libp2p

- First check whether SwarmNL 0.2.x enables circuit relay v2 (client), DCUtR, AutoNAT and QUIC. Write the answer in the README.
- If SwarmNL exposes them, use SwarmNL. If not, use rust-libp2p directly with those behaviours. We are testing libp2p, not a missing feature in SwarmNL. Note any SwarmNL gaps found; they are useful findings.
- Transports: QUIC and TCP (Noise + Yamux).
- Relay: one self-hosted libp2p relay on a small cloud VM.
- Write the full behaviour config into the README before the first run.

### probe-iroh

- Use the current stable iroh 1.x with default endpoint settings.
- Run twice:
  1. With n0's default relays and discovery (`relay: "n0"`).
  2. With our own iroh relay (`relay: "self"`) on the same VM/region as the libp2p relay.
- Transfer with `iroh-blobs` or a plain QUIC stream plus BLAKE3; either is fine, but say which.

### Fairness rules

- Both relays in the same cloud region.
- Same machines, same networks, same time windows for both stacks (alternate stacks attempt by attempt, or block by block, within a session).
- No manual port forwarding or UPnP tweaking on any router. If a router has UPnP on by default, leave it and note it.
- Record versions of iroh, rust-libp2p and SwarmNL.

## Run plan

- Networks: home (Paris); a second home; phone on mobile data (hotspot); a public or office wifi; optional cloud VM as a control.
- Devices: 2–3 laptops; the existing forge-p2p nodes can be reused.
- For each network pair and each configuration (`libp2p-self`, `iroh-n0`, `iroh-self`): 30 attempts, split between morning and evening.

## Analysis

`analyze` reads all JSONL files and prints, per configuration and per network pair:

- direct-connection rate (with a 95% confidence interval; small samples, so show it)
- median and p90 `t_connect_ms` and `t_direct_ms`
- share of bytes over relay
- median 50 MB throughput (direct and relayed separately)
- failure count and error types
- roaming survival rate and median `t_recover_ms` if run

Then a short verdict against each kill line, in `apps/transport-check/README.md`.

## Out of scope

- Running either stack on the phone itself (later test).
- Any change to SwarmNL's public API or to other apps.
- Model inference, adapters, trust layer.

## Honesty notes for the write-up

- 4–5 networks can't confirm or refute the 70% or 90% figures; the result speaks only for these networks.
- We went in leaning towards iroh. The kill lines above were fixed before the data; don't move them.
- If libp2p looks bad, double-check its config before concluding.

## Done when

- [ ] Both probes build and pass a local loopback test.
- [ ] README lists versions, configs and the SwarmNL relay/DCUtR finding.
- [ ] JSONL results from at least 4 network pairs × 3 configurations × 30 attempts.
- [ ] Analysis table and verdict against the kill lines in the README.
- [ ] Everything is on `dev/transport-check`; nothing merged.
