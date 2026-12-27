//! Peer allowlist for helper announces.
//!
//! Empty list = allow every helper (today's default, trusted LAN).
//! Non-empty = ignore announces whose `peer_id` is not listed.

/// True when `peer_id` may join the pool.
pub fn peer_allowed(peer_id: &str, allow: &[String]) -> bool {
    allow.is_empty() || allow.iter().any(|p| p == peer_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_allowlist_admits_everyone() {
        assert!(peer_allowed("abc", &[]));
    }

    #[test]
    fn nonempty_allowlist_rejects_unknown() {
        let allow = vec!["peer-a".into(), "peer-b".into()];
        assert!(peer_allowed("peer-a", &allow));
        assert!(!peer_allowed("peer-z", &allow));
    }
}
