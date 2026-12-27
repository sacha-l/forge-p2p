//! Helper role: announce local `rpc-server` endpoint over gossip + forge-ui.

use std::collections::HashMap;
use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use forge_ui::{DialRequest, ForgeUI, MeshEvent, UiHandle};
use swarm_nl::core::{AppData, Core, NetworkEvent};
use swarm_nl::PeerId;
use tokio::process::Child;
use tokio::sync::mpsc;

use crate::api::{self, ApiState};
use crate::command::{rpc_probe_host, rpc_server_binary, rpc_server_command};
use crate::node::{build_node, drain_listen_info, shutdown_signal};
use crate::protocol::{CoordinatorBeat, HelperAnnounce, TOPIC};
use crate::session::{SessionState, Shared, STALE_AFTER};

/// CLI knobs for the helper process.
pub struct HelperOpts {
    pub tcp_port: u16,
    pub udp_port: u16,
    pub ui_port: u16,
    pub rpc_host: String,
    /// Listen address for ggml-rpc-server (`-H`). Default localhost.
    pub rpc_bind: String,
    pub rpc_port: u16,
    pub free_ram_mb: Option<u64>,
    pub free_vram_mb: Option<u64>,
    pub announce_every: Duration,
    pub boot_peer_id: Option<String>,
    pub boot_addr: Option<String>,
    pub spawn_rpc_server: bool,
    pub llama_bin_dir: Option<PathBuf>,
}

/// Run the helper until Ctrl-C.
pub async fn run(opts: HelperOpts) -> Result<()> {
    let mut bootnodes = HashMap::new();
    if let (Some(pid), Some(addr)) = (&opts.boot_peer_id, &opts.boot_addr) {
        bootnodes.insert(pid.clone(), addr.clone());
    }

    let mut node = build_node(opts.tcp_port, opts.udp_port, bootnodes).await?;
    let (peer_id, listen_addrs) = drain_listen_info(&mut node).await;

    println!("=== local-p2p-inference :: helper ===");
    println!("PeerId:     {peer_id}");
    for a in &listen_addrs {
        println!("Listen:     {a}");
    }
    println!("RPC announce: {}:{}", opts.rpc_host, opts.rpc_port);
    println!("RPC bind:     {}:{}", opts.rpc_bind, opts.rpc_port);
    if opts.rpc_bind != "127.0.0.1" && opts.rpc_bind != "::1" && opts.rpc_bind != "localhost" {
        println!(
            "WARNING: --rpc-bind {} exposes unauthenticated llama.cpp RPC beyond localhost. \
             Prefer a WireGuard/SSH forward (see docs/security.md).",
            opts.rpc_bind
        );
    }
    println!("UI:         http://127.0.0.1:{}", opts.ui_port);

    let mut rpc_child: Option<Child> = None;
    if opts.spawn_rpc_server {
        let std_cmd =
            rpc_server_command(opts.llama_bin_dir.as_deref(), &opts.rpc_bind, opts.rpc_port);
        let mut cmd = tokio::process::Command::from(std_cmd);
        cmd.stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .kill_on_drop(true);
        let rpc_bin = rpc_server_binary(opts.llama_bin_dir.as_deref());
        println!(
            "Spawning {}: {} -H {} -p {}",
            rpc_bin
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("ggml-rpc-server"),
            rpc_bin.display(),
            opts.rpc_bind,
            opts.rpc_port
        );
        let mut child = cmd
            .spawn()
            .with_context(|| "failed to spawn ggml-rpc-server; set --llama-bin-dir")?;
        wait_for_rpc_ready(rpc_probe_host(&opts.rpc_bind), opts.rpc_port, &mut child).await?;
        rpc_child = Some(child);
    }

    let session = SessionState::new_helper(
        format!("{}:{}", opts.rpc_host, opts.rpc_port),
        rpc_child.is_some(),
        opts.announce_every,
    );
    let api_state = ApiState::new(session.clone(), None, 0);

    let (dial_tx, mut dial_rx) = mpsc::channel::<DialRequest>(64);
    let static_dir = format!("{}/static", env!("CARGO_MANIFEST_DIR"));
    let ui = ForgeUI::new()
        .with_port(opts.ui_port)
        .with_app_name("local-p2p-inference :: helper")
        .with_app_static_dir(&static_dir)
        .with_local_peer_id(&peer_id)
        .with_discovery_port_range(
            opts.ui_port.saturating_sub(1),
            opts.ui_port.saturating_add(2),
        )
        .with_routes(api::router(api_state.clone()))
        .with_dial_sender(dial_tx)
        .start()
        .await?;
    let _ = api_state.ui.set(ui.clone());

    ui.push(MeshEvent::NodeStarted {
        peer_id: peer_id.clone(),
        listen_addrs: listen_addrs.clone(),
    })
    .await;

    join_topic(&mut node, &ui).await?;

    let announce = HelperAnnounce {
        peer_id: peer_id.clone(),
        rpc_host: opts.rpc_host.clone(),
        rpc_port: opts.rpc_port,
        free_ram_mb: opts.free_ram_mb,
        free_vram_mb: opts.free_vram_mb,
    };

    let mut announce_tick = tokio::time::interval(opts.announce_every);
    // Fire immediately so the first announce is not delayed by a full period.
    announce_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    let shutdown = shutdown_signal();
    tokio::pin!(shutdown);
    let result = async {
        loop {
            tokio::select! {
                _ = &mut shutdown => {
                    println!("helper shutting down");
                    break;
                }
                Some(req) = dial_rx.recv() => {
                    dial_peer(&mut node, &ui, req.peer_id, req.addr).await;
                }
                _ = announce_tick.tick() => {
                    check_rpc_worker(&mut rpc_child, &session, &ui).await;
                    // Stop advertising a worker that is gone, so coordinators
                    // mark this machine stale instead of failing to connect.
                    let worker_down = session.read().await.rpc_worker_up == Some(false);
                    if !worker_down && broadcast_announce(&mut node, &ui, &announce).await {
                        session.write().await.last_announce = Some(Instant::now());
                    }
                }
                _ = tokio::time::sleep(Duration::from_millis(100)) => {
                    while let Some(event) = node.next_event().await {
                        handle_net_event(event, &ui, &session).await;
                    }
                    mark_coordinator_if_stale(&session, &ui).await;
                }
            }
        }
        Ok::<(), anyhow::Error>(())
    }
    .await;

    if let Some(mut child) = rpc_child {
        let _ = child.kill().await;
        let _ = child.wait().await;
    }

    result
}

/// Poll until `ggml-rpc-server` accepts TCP, or fail if the child exits early.
async fn wait_for_rpc_ready(host: &str, port: u16, child: &mut Child) -> Result<()> {
    let addr = format!("{host}:{port}");
    let deadline = Instant::now() + Duration::from_secs(60);
    while Instant::now() < deadline {
        if let Ok(Some(status)) = child.try_wait() {
            return Err(anyhow!(
                "ggml-rpc-server exited before accepting connections ({status}). \
                 Is port {port} free? Try --rpc-port 50152 (or another free port)."
            ));
        }
        let resolved: Vec<_> = addr
            .to_socket_addrs()
            .with_context(|| format!("resolve rpc addr {addr}"))?
            .collect();
        let reachable = resolved
            .iter()
            .any(|sa| TcpStream::connect_timeout(sa, Duration::from_millis(200)).is_ok());
        if reachable {
            println!("rpc-server ready on {addr}");
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let _ = child.kill().await;
    Err(anyhow!(
        "timed out waiting for ggml-rpc-server on {addr}; check bind host/port"
    ))
}

async fn join_topic(node: &mut Core, ui: &UiHandle) -> Result<()> {
    match node
        .query_network(AppData::GossipsubJoinNetwork(TOPIC.to_string()))
        .await
    {
        Ok(_) => {
            ui.push(MeshEvent::GossipJoined {
                topic: TOPIC.to_string(),
            })
            .await;
            println!("Joined gossip topic: {TOPIC}");
            Ok(())
        }
        Err(e) => Err(anyhow!("failed to join gossip topic: {e:?}")),
    }
}

/// Flag the UI if the spawned RPC worker died; stop advertising it.
async fn check_rpc_worker(child: &mut Option<Child>, session: &Shared, ui: &UiHandle) {
    let Some(c) = child.as_mut() else { return };
    if let Ok(Some(status)) = c.try_wait() {
        *child = None;
        session.write().await.rpc_worker_up = Some(false);
        ui.push(MeshEvent::Custom {
            label: "RPC".to_string(),
            detail: format!("ggml-rpc-server exited ({status}) — stopped announcing"),
        })
        .await;
    }
}

/// Returns `true` if the announce was published.
async fn broadcast_announce(node: &mut Core, ui: &UiHandle, announce: &HelperAnnounce) -> bool {
    let bytes = announce.encode();
    let size = bytes.len();
    let req = AppData::GossipsubBroadcastMessage {
        topic: TOPIC.to_string(),
        message: vec![bytes],
    };
    match node.query_network(req).await {
        Ok(_) => {
            ui.push(MeshEvent::MessageSent {
                to: TOPIC.to_string(),
                topic: TOPIC.to_string(),
                size_bytes: size,
            })
            .await;
            ui.push(MeshEvent::Custom {
                label: "ANNOUNCE".to_string(),
                detail: announce.rpc_endpoint(),
            })
            .await;
            tracing::info!(endpoint = %announce.rpc_endpoint(), "announced rpc endpoint");
            true
        }
        Err(e) => {
            // Mesh often not ready yet — retry on next tick.
            tracing::debug!(?e, "announce broadcast deferred");
            false
        }
    }
}

async fn dial_peer(node: &mut Core, ui: &UiHandle, peer_id_str: String, addr: String) {
    let peer_id: PeerId = match peer_id_str.parse() {
        Ok(p) => p,
        Err(e) => {
            ui.push(MeshEvent::Custom {
                label: "DIAL".to_string(),
                detail: format!("invalid peer_id {peer_id_str:?}: {e}"),
            })
            .await;
            return;
        }
    };
    ui.push(MeshEvent::Custom {
        label: "DIAL".to_string(),
        detail: format!("dialing {peer_id_str} @ {addr}"),
    })
    .await;
    match node
        .query_network(AppData::DailPeer(peer_id, addr.clone()))
        .await
    {
        Ok(_) => {
            ui.push(MeshEvent::Custom {
                label: "DIAL".to_string(),
                detail: format!("dial ok: {peer_id_str}"),
            })
            .await;
        }
        Err(e) => {
            ui.push(MeshEvent::Custom {
                label: "DIAL".to_string(),
                detail: format!("dial failed: {e:?}"),
            })
            .await;
        }
    }
}

async fn handle_net_event(event: NetworkEvent, ui: &UiHandle, session: &Shared) {
    match event {
        NetworkEvent::ConnectionEstablished {
            peer_id, endpoint, ..
        } => {
            session.write().await.connected.insert(peer_id.to_string());
            ui.push(MeshEvent::PeerConnected {
                peer_id: peer_id.to_string(),
                addr: format!("{endpoint:?}"),
            })
            .await;
        }
        NetworkEvent::ConnectionClosed {
            peer_id,
            num_established,
            ..
        } => {
            // forge-ui discovery can open a second connection to a peer we
            // already dialed; only the last one closing means it is gone.
            if num_established == 0 {
                session.write().await.connected.remove(&peer_id.to_string());
                ui.push(MeshEvent::PeerDisconnected {
                    peer_id: peer_id.to_string(),
                })
                .await;
            }
        }
        NetworkEvent::GossipsubIncomingMessageHandled { source, data } => {
            let raw = data.into_iter().next().unwrap_or_default();
            ui.push(MeshEvent::MessageReceived {
                from: source.to_string(),
                topic: TOPIC.to_string(),
                size_bytes: raw.len(),
            })
            .await;
            if let Some(beat) = CoordinatorBeat::decode(&raw) {
                let mut s = session.write().await;
                let was_offline = s.coordinator_offline;
                s.record_coordinator(beat.peer_id);
                drop(s);
                if was_offline {
                    ui.push(MeshEvent::Custom {
                        label: "COORD".to_string(),
                        detail: "coordinator heartbeat restored".into(),
                    })
                    .await;
                }
            }
        }
        _ => {}
    }
}

/// Helpers cannot rely on `connected_peers` (gossip relay often shows 0).
/// Coordinator heartbeats are the source of truth once one has been seen.
async fn mark_coordinator_if_stale(session: &Shared, ui: &UiHandle) {
    let mut s = session.write().await;
    let Some(seen) = s.last_coordinator else {
        return;
    };
    if seen.elapsed() >= STALE_AFTER && !s.coordinator_offline {
        s.coordinator_offline = true;
        drop(s);
        println!(
            "coordinator offline (no heartbeat for {}s)",
            STALE_AFTER.as_secs()
        );
        ui.push(MeshEvent::Custom {
            label: "COORD".to_string(),
            detail: "coordinator offline — generation is not offered on helpers".into(),
        })
        .await;
    }
}
