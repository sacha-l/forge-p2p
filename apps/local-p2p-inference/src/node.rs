//! Shared SwarmNL boot helpers.

use std::collections::HashMap;
use std::time::Duration;

use anyhow::{anyhow, Result};
use swarm_nl::core::{Core, CoreBuilder, NetworkEvent};
use swarm_nl::setup::BootstrapConfig;

/// Build a SwarmNL core with optional bootnodes (`PeerId` string → multiaddr).
pub async fn build_node(
    tcp_port: u16,
    udp_port: u16,
    bootnodes: HashMap<String, String>,
) -> Result<Core> {
    let config = BootstrapConfig::new()
        .with_tcp(tcp_port)
        .with_udp(udp_port)
        .with_bootnodes(bootnodes);
    CoreBuilder::with_config(config)
        .build()
        .await
        .map_err(|e| anyhow!("failed to build swarm-nl core: {e:?}"))
}

/// Drain early listen-addr events; returns `(peer_id, listen_addrs)`.
pub async fn drain_listen_info(node: &mut Core) -> (String, Vec<String>) {
    let mut peer_id: Option<String> = None;
    let mut listen_addrs: Vec<String> = Vec::new();
    for _ in 0..20 {
        if let Some(event) = node.next_event().await {
            if let NetworkEvent::NewListenAddr {
                local_peer_id,
                address,
                ..
            } = event
            {
                peer_id.get_or_insert_with(|| local_peer_id.to_string());
                listen_addrs.push(address.to_string());
            }
        } else {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
    (
        peer_id.unwrap_or_else(|| "unknown".to_string()),
        listen_addrs,
    )
}

/// Resolves on Ctrl-C, or SIGTERM on Unix (e.g. `kill`, process managers).
pub async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        match signal(SignalKind::terminate()) {
            Ok(mut term) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = term.recv() => {}
                }
            }
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}
