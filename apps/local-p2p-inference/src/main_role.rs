//! Main role: discover helpers via gossip, print/spawn llama.cpp with `--rpc`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use forge_ui::{DialRequest, ForgeUI, MeshEvent, UiHandle};
use swarm_nl::core::{AppData, Core, NetworkEvent};
use swarm_nl::PeerId;
use tokio::sync::mpsc;

use crate::command::{InferenceCommand, LlamaBinary};
use crate::node::{build_node, drain_listen_info};
use crate::protocol::{HelperAnnounce, TOPIC};

/// CLI knobs for the main coordinator / inference process.
pub struct MainOpts {
    pub tcp_port: u16,
    pub udp_port: u16,
    pub ui_port: u16,
    pub model: PathBuf,
    pub prompt: String,
    pub n_predict: i32,
    pub ctx_size: u32,
    pub wait_for_helpers: usize,
    pub discovery_timeout: Duration,
    pub spawn: bool,
    pub llama_bin_dir: Option<PathBuf>,
    pub boot_peer_id: Option<String>,
    pub boot_addr: Option<String>,
    /// When set (e.g. by demo.sh), dial this peer immediately instead of
    /// waiting only on forge-ui localhost discovery.
    pub dial_peer_id: Option<String>,
    pub dial_addr: Option<String>,
}

/// Run main: discover helpers, then print or spawn inference.
pub async fn run(opts: MainOpts) -> Result<()> {
    let mut bootnodes = HashMap::new();
    if let (Some(pid), Some(addr)) = (&opts.boot_peer_id, &opts.boot_addr) {
        bootnodes.insert(pid.clone(), addr.clone());
    }

    let mut node = build_node(opts.tcp_port, opts.udp_port, bootnodes).await?;
    let (peer_id, listen_addrs) = drain_listen_info(&mut node).await;

    println!("=== local-p2p-inference :: main ===");
    println!("PeerId:  {peer_id}");
    for a in &listen_addrs {
        println!("Listen:  {a}");
    }
    println!("Model:   {}", opts.model.display());
    println!("UI:      http://127.0.0.1:{}", opts.ui_port);
    println!(
        "Waiting for {} helper announce(s) (timeout {}s)…",
        opts.wait_for_helpers,
        opts.discovery_timeout.as_secs()
    );

    let (dial_tx, mut dial_rx) = mpsc::channel::<DialRequest>(64);
    let static_dir = format!("{}/static", env!("CARGO_MANIFEST_DIR"));
    let ui = ForgeUI::new()
        .with_port(opts.ui_port)
        .with_app_name("local-p2p-inference :: main")
        .with_app_static_dir(&static_dir)
        .with_local_peer_id(&peer_id)
        .with_discovery_port_range(opts.ui_port.saturating_sub(2), opts.ui_port.saturating_add(1))
        .with_dial_sender(dial_tx)
        .start()
        .await?;

    ui.push(MeshEvent::NodeStarted {
        peer_id: peer_id.clone(),
        listen_addrs: listen_addrs.clone(),
    })
    .await;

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
        }
        Err(e) => return Err(anyhow!("failed to join gossip topic: {e:?}")),
    }

    if let (Some(pid), Some(addr)) = (&opts.dial_peer_id, &opts.dial_addr) {
        dial_peer(&mut node, &ui, pid.clone(), addr.clone()).await;
    }

    let mut helpers: HashMap<String, HelperAnnounce> = HashMap::new();
    let deadline = Instant::now() + opts.discovery_timeout;
    let mut last_rejoin = Instant::now();

    while helpers.len() < opts.wait_for_helpers && Instant::now() < deadline {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                println!("main shutting down before inference");
                return Ok(());
            }
            Some(req) = dial_rx.recv() => {
                dial_peer(&mut node, &ui, req.peer_id, req.addr).await;
            }
            _ = tokio::time::sleep(Duration::from_millis(100)) => {
                // Periodic re-join helps one-way mesh formation (see library-feedback).
                if last_rejoin.elapsed() > Duration::from_secs(4) {
                    let _ = node
                        .query_network(AppData::GossipsubJoinNetwork(TOPIC.to_string()))
                        .await;
                    last_rejoin = Instant::now();
                }
                while let Some(event) = node.next_event().await {
                    if let Some(a) = handle_net_event(event, &ui).await {
                        println!(
                            "Discovered helper {} → {}",
                            a.peer_id,
                            a.rpc_endpoint()
                        );
                        ui.push(MeshEvent::Custom {
                            label: "HELPER".to_string(),
                            detail: a.rpc_endpoint(),
                        })
                        .await;
                        helpers.insert(a.peer_id.clone(), a);
                    }
                }
            }
        }
    }

    if helpers.is_empty() {
        return Err(anyhow!(
            "no helper RPC announces received within {:?}",
            opts.discovery_timeout
        ));
    }

    let mut announces: Vec<HelperAnnounce> = helpers.into_values().collect();
    announces.sort_by(|a, b| a.peer_id.cmp(&b.peer_id));
    let endpoints = InferenceCommand::endpoints_from(&announces);

    let inf = InferenceCommand {
        bin_dir: opts.llama_bin_dir.clone(),
        binary: LlamaBinary::Cli,
        model: opts.model.clone(),
        rpc_endpoints: endpoints.clone(),
        prompt: opts.prompt.clone(),
        n_predict: opts.n_predict,
        ctx_size: opts.ctx_size,
    };

    println!("--- llama.cpp command ---");
    println!("{}", inf.display());
    println!("-------------------------");

    ui.push(MeshEvent::Custom {
        label: "INFER".to_string(),
        detail: format!("--rpc {}", endpoints.join(",")),
    })
    .await;

    if !opts.spawn {
        println!("(print-only; pass --spawn to run llama-cli)");
        // Keep UI up briefly so mesh view is usable during manual demos.
        tokio::time::sleep(Duration::from_secs(2)).await;
        return Ok(());
    }

    println!("Spawning llama-cli…");
    let mut cmd = inf.to_command();
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let output = tokio::task::spawn_blocking(move || {
        cmd.output()
            .with_context(|| "failed to spawn llama-cli; set --llama-bin-dir")
    })
    .await
    .context("join llama-cli task")??;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    // llama-cli often continues on local CPU if --rpc is unreachable; treat that
    // as failure for this demo so we don't claim a split-inference win.
    if stderr.contains("Failed to connect") {
        eprint!("{stderr}");
        return Err(anyhow!(
            "llama-cli could not reach --rpc {}; refusing local-only fallback",
            endpoints.join(",")
        ));
    }
    if !stderr.is_empty() {
        eprint!("{stderr}");
    }

    println!("=== model output ===");
    print!("{stdout}");
    if !stdout.ends_with('\n') {
        println!();
    }
    println!("====================");

    ui.push(MeshEvent::Custom {
        label: "ANSWER".to_string(),
        detail: stdout.chars().take(240).collect::<String>(),
    })
    .await;

    if !output.status.success() {
        return Err(anyhow!("llama-cli exited with {}", output.status));
    }

    // Leave the UI up a moment so the mesh / answer event is visible.
    tokio::time::sleep(Duration::from_secs(3)).await;
    Ok(())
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
    match node
        .query_network(AppData::DailPeer(peer_id, addr.clone()))
        .await
    {
        Ok(_) => {
            ui.push(MeshEvent::Custom {
                label: "DIAL".to_string(),
                detail: format!("dial ok: {peer_id_str} @ {addr}"),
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

async fn handle_net_event(event: NetworkEvent, ui: &UiHandle) -> Option<HelperAnnounce> {
    match event {
        NetworkEvent::ConnectionEstablished {
            peer_id, endpoint, ..
        } => {
            ui.push(MeshEvent::PeerConnected {
                peer_id: peer_id.to_string(),
                addr: format!("{endpoint:?}"),
            })
            .await;
            None
        }
        NetworkEvent::ConnectionClosed { peer_id, .. } => {
            ui.push(MeshEvent::PeerDisconnected {
                peer_id: peer_id.to_string(),
            })
            .await;
            None
        }
        NetworkEvent::GossipsubIncomingMessageHandled { source, data } => {
            let raw = data.into_iter().next().unwrap_or_default();
            ui.push(MeshEvent::MessageReceived {
                from: source.to_string(),
                topic: TOPIC.to_string(),
                size_bytes: raw.len(),
            })
            .await;
            HelperAnnounce::decode(&raw)
        }
        _ => None,
    }
}
