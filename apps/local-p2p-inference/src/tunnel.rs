//! Survey of whether SwarmNL can carry llama.cpp RPC.
//!
//! llama.cpp `ggml-rpc-server` speaks a raw TCP protocol on `--rpc-port`.
//! SwarmNL 0.2.1 offers gossip, Kademlia, and `SendRpc` (app-level
//! request/response bytes). It does **not** expose a TCP byte-pipe or
//! port-forward that `llama-cli --rpc host:port` can dial.
//!
//! This module records that gap. It does **not** invent a crypto tunnel.
//! Supported household path: keep RPC on localhost and forward it with
//! WireGuard or SSH (`ssh -L`). See `docs/security.md`.

/// SwarmNL 0.2.1 cannot forward llama.cpp's TCP RPC stream.
pub const SWARMNL_CARRIES_LLAMA_RPC: bool = false;

/// True when a homemade crypto tunnel must not be added in this crate.
pub const NO_HOMEMADE_CRYPTO: bool = true;

/// Documented forward when two machines need a split without LAN-open RPC.
pub fn recommended_forward() -> &'static str {
    "WireGuard overlay, or SSH local forward: ssh -L 50152:127.0.0.1:50152 helper"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swarmnl_does_not_tunnel_llama_rpc() {
        const {
            assert!(!SWARMNL_CARRIES_LLAMA_RPC);
            assert!(NO_HOMEMADE_CRYPTO);
        }
        let path = recommended_forward();
        assert!(path.contains("SSH") || path.contains("WireGuard"));
    }
}
