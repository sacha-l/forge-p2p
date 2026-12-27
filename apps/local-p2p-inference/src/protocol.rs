//! Wire format for helper announcements on the gossip topic.

use serde::{Deserialize, Serialize};

/// Gossip topic shared by helpers and the main coordinator.
pub const TOPIC: &str = "p2p-inference";

/// Announcement published by a helper that is (or will be) running `rpc-server`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HelperAnnounce {
    /// SwarmNL peer id of the helper (string form).
    pub peer_id: String,
    /// Reachable host for llama.cpp RPC (LAN IP or hostname, not loopback across machines).
    pub rpc_host: String,
    /// TCP port `rpc-server` listens on.
    pub rpc_port: u16,
    /// Optional free system RAM hint in MiB.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub free_ram_mb: Option<u64>,
    /// Optional free VRAM hint in MiB.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub free_vram_mb: Option<u64>,
}

impl HelperAnnounce {
    /// Encode as UTF-8 JSON for gossip (`ByteVector` element).
    pub fn encode(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    /// Parse a gossip string payload into an announce, if it looks like ours.
    pub fn decode(raw: &str) -> Option<Self> {
        serde_json::from_str(raw).ok()
    }

    /// `host:port` form expected by llama.cpp `--rpc`.
    pub fn rpc_endpoint(&self) -> String {
        format!("{}:{}", self.rpc_host, self.rpc_port)
    }
}

/// Periodic coordinator heartbeat so helpers can tell when main is gone.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CoordinatorBeat {
    /// Always `"main"` so helpers can tell this apart from a helper announce.
    pub role: String,
    pub peer_id: String,
}

impl CoordinatorBeat {
    pub fn new(peer_id: impl Into<String>) -> Self {
        Self {
            role: "main".into(),
            peer_id: peer_id.into(),
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    pub fn decode(raw: &str) -> Option<Self> {
        let beat: Self = serde_json::from_str(raw).ok()?;
        if beat.role == "main" {
            Some(beat)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn announce_round_trips() {
        let a = HelperAnnounce {
            peer_id: "12D3KooWTest".into(),
            rpc_host: "192.168.1.20".into(),
            rpc_port: 50052,
            free_ram_mb: Some(8192),
            free_vram_mb: None,
        };
        let raw = String::from_utf8(a.encode()).expect("utf8");
        let b = HelperAnnounce::decode(&raw).expect("decode");
        assert_eq!(a, b);
        assert_eq!(b.rpc_endpoint(), "192.168.1.20:50052");
    }

    #[test]
    fn coordinator_beat_round_trips_and_is_not_a_helper() {
        let beat = CoordinatorBeat::new("12D3KooWMain");
        let raw = String::from_utf8(beat.encode()).expect("utf8");
        assert_eq!(CoordinatorBeat::decode(&raw).unwrap(), beat);
        assert!(HelperAnnounce::decode(&raw).is_none());
    }
}
