//! Main role: discover helpers via gossip, then either
//! - **interactive** (`--interactive`): keep a `llama-server` loaded across the
//!   pool and take prompts from the forge-ui app panel, or
//! - **one-shot** (default): print / spawn a single `llama-cli` run and exit.

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use forge_ui::{DialRequest, ForgeUI, MeshEvent, UiHandle};
use swarm_nl::core::{AppData, Core, NetworkEvent};
use swarm_nl::PeerId;
use tokio::sync::mpsc;

use crate::allowlist::peer_allowed;
use crate::api::{self, ApiState};
use crate::command::{InferenceCommand, LlamaBinary};
use crate::engine::{self, EngineCmd, EngineConfig};
use crate::node::{build_node, drain_listen_info, shutdown_signal};
use crate::protocol::{CoordinatorBeat, HelperAnnounce, TOPIC};
use crate::session::{SessionState, Shared};
use crate::split::SplitMode;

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
    /// True when the user passed `--wait-for-helpers` on the command line.
    pub wait_for_helpers_explicit: bool,
    pub discovery_timeout: Duration,
    pub spawn: bool,
    pub llama_bin_dir: Option<PathBuf>,
    pub boot_peer_id: Option<String>,
    pub boot_addr: Option<String>,
    /// When set (e.g. by demo.sh), dial this peer immediately instead of
    /// waiting only on forge-ui localhost discovery.
    pub dial_peer_id: Option<String>,
    pub dial_addr: Option<String>,
    /// Keep running with a loaded llama-server and accept prompts from the UI.
    pub interactive: bool,
    /// Localhost port for the managed llama-server (interactive only).
    pub engine_port: u16,
    pub split: SplitMode,
    /// Resolved after the fit check (`auto`) or from `--split always|never`.
    pub use_split: bool,
    pub ngl: u32,
    /// When true, this run stayed local because the model fits / `--split never`.
    pub ngl_when_local: bool,
    /// Empty = admit every helper (trusted LAN default).
    pub allow_peer: Vec<String>,
    /// Household notes folder. `None` disables retrieval.
    pub notes_dir: Option<PathBuf>,
    pub notes_device: String,
    /// Extractive answers when llama.cpp is not loaded.
    pub notes_demo: bool,
    /// forge-ui bind host. Default localhost.
    pub ui_bind: String,
    /// Token required for app APIs when set.
    pub ui_password: Option<String>,
    /// Optional PEM cert for UI HTTPS.
    pub ui_tls_cert: Option<PathBuf>,
    /// Optional PEM key for UI HTTPS.
    pub ui_tls_key: Option<PathBuf>,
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
    println!(
        "Split:   {} (use_split={}, wait_for_helpers={})",
        opts.split, opts.use_split, opts.wait_for_helpers
    );
    println!("ngl:     {}", opts.ngl);
    if opts.ngl_when_local {
        println!("Placement: local layers use -ngl {} (no --rpc).", opts.ngl);
    }
    let ui_tls = crate::ui_tls::ensure_ui_tls(
        &opts.ui_bind,
        opts.ui_tls_cert.clone(),
        opts.ui_tls_key.clone(),
    )?;
    let ui_scheme = if ui_tls.is_some() { "https" } else { "http" };
    println!("UI:      {ui_scheme}://127.0.0.1:{}", opts.ui_port);
    if !crate::notes::is_loopback_bind(&opts.ui_bind) {
        let lan = crate::join::detect_lan_ip();
        println!(
            "UI LAN:  {ui_scheme}://{lan}:{}  (bind {})",
            opts.ui_port, opts.ui_bind
        );
        if let Some(tls) = &ui_tls {
            println!("UI TLS cert: {}", tls.cert.display());
            if let Ok(fp) = crate::ui_tls::cert_fingerprint_sha256(&tls.cert) {
                println!("UI TLS SHA-256: {fp}");
            }
            println!("LAN UI uses HTTPS. Accept the certificate warning, or trust the cert above.");
        }
        if let Some(pw) = &opts.ui_password {
            println!("UI password / X-Notes-Token: {pw}");
            println!("Enter the password in the page form. Do not put it in the URL.");
        }
    }
    if opts.notes_demo {
        println!("Notes demo: retrieve fixture notes; llama.cpp optional.");
    }
    if opts.wait_for_helpers == 0 {
        println!("Local-only: not waiting for helper announces.");
    } else {
        println!(
            "Waiting for {} helper announce(s) (timeout {}s)…",
            opts.wait_for_helpers,
            opts.discovery_timeout.as_secs()
        );
    }

    let session = SessionState::new_main(
        opts.model.clone(),
        opts.wait_for_helpers,
        opts.interactive,
        opts.split,
        opts.use_split,
    );
    let load_llama = opts.interactive && should_load_llama(&opts);
    let (engine_tx, engine_rx) = if load_llama {
        let (tx, rx) = mpsc::channel::<EngineCmd>(8);
        (Some(tx), Some(rx))
    } else {
        (None, None)
    };
    let mut api_state = ApiState::new(session.clone(), engine_tx.clone(), opts.engine_port);
    if opts.notes_dir.is_some() || opts.notes_demo {
        let index_path = crate::notes::default_index_path();
        let mut index = crate::notes::NotesIndex::load(&index_path).unwrap_or_default();
        if let Some(dir) = &opts.notes_dir {
            let n = crate::notes::ingest_household(&mut index, dir, &opts.notes_device)
                .with_context(|| format!("ingest notes from {}", dir.display()))?;
            index.save(&index_path)?;
            println!("Notes:   ingested {n} record(s) from {}", dir.display());
        }
        api_state = api_state.with_notes(
            index,
            opts.notes_dir.clone(),
            opts.notes_device.clone(),
            index_path,
            opts.notes_demo,
            opts.ui_password.clone(),
        );
        if opts.notes_demo && !load_llama {
            session.write().await.engine = crate::session::EngineStatus::Ready;
        }
    } else if opts.ui_password.is_some() {
        api_state = api_state.with_notes(
            crate::notes::NotesIndex::default(),
            None,
            opts.notes_device.clone(),
            crate::notes::default_index_path(),
            false,
            opts.ui_password.clone(),
        );
    }

    let (dial_tx, mut dial_rx) = mpsc::channel::<DialRequest>(64);
    let static_dir = format!("{}/static", env!("CARGO_MANIFEST_DIR"));
    let mut ui_builder = ForgeUI::new()
        .with_port(opts.ui_port)
        .with_bind(&opts.ui_bind)
        .with_app_name("local-p2p-inference :: main")
        .with_app_static_dir(&static_dir)
        .with_local_peer_id(&peer_id)
        .with_discovery_port_range(
            opts.ui_port.saturating_sub(2),
            opts.ui_port.saturating_add(1),
        )
        .with_routes(api::router(api_state.clone()))
        .with_dial_sender(dial_tx);
    if let Some(tls) = ui_tls {
        ui_builder = ui_builder.with_tls(tls.cert, tls.key);
    }
    let ui = ui_builder.start().await?;
    let _ = api_state.ui.set(ui.clone());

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

    if opts.interactive {
        if let (Some(tx), Some(rx)) = (engine_tx.clone(), engine_rx) {
            let cfg = EngineConfig {
                bin_dir: opts.llama_bin_dir.clone(),
                model: opts.model.clone(),
                ctx_size: opts.ctx_size,
                port: opts.engine_port,
                ngl: opts.ngl,
            };
            tokio::spawn(engine::supervise(cfg, session.clone(), ui.clone(), rx));
            let _ = tx;
        }
        return run_interactive(
            node,
            ui,
            session,
            engine_tx,
            dial_rx,
            InteractiveCfg {
                wait_for_helpers: opts.wait_for_helpers,
                peer_id,
                allow_peer: opts.allow_peer,
            },
        )
        .await;
    }

    let mut helpers: HashMap<String, HelperAnnounce> = HashMap::new();
    let deadline = Instant::now() + opts.discovery_timeout;
    let mut last_rejoin = Instant::now();
    let mut last_beat = Instant::now() - Duration::from_secs(10);
    let beat = CoordinatorBeat::new(peer_id.clone());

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
                if last_beat.elapsed() > Duration::from_secs(3) {
                    let _ = broadcast_beat(&mut node, &beat).await;
                    last_beat = Instant::now();
                }
                while let Some(event) = node.next_event().await {
                    if let Some(a) = handle_net_event(event, &ui, &session).await {
                        if !peer_allowed(&a.peer_id, &opts.allow_peer) {
                            tracing::info!(peer = %a.peer_id, "ignored helper announce (not on allowlist)");
                            continue;
                        }
                        if record_helper(&session, &ui, a.clone()).await {
                            helpers.insert(a.peer_id.clone(), a);
                        }
                    }
                }
            }
        }
    }

    if opts.wait_for_helpers > 0 && helpers.is_empty() {
        return Err(anyhow!(
            "no helper RPC announces received within {:?}",
            opts.discovery_timeout
        ));
    }
    if opts.use_split && helpers.len() < opts.wait_for_helpers {
        return Err(anyhow!(
            "needed {} helper(s) for --split {}, got {}",
            opts.wait_for_helpers,
            opts.split,
            helpers.len()
        ));
    }

    let mut announces: Vec<HelperAnnounce> = helpers.into_values().collect();
    announces.sort_by(|a, b| a.peer_id.cmp(&b.peer_id));
    let endpoints = if opts.use_split {
        InferenceCommand::endpoints_from(&announces)
    } else {
        Vec::new()
    };

    let inf = InferenceCommand {
        bin_dir: opts.llama_bin_dir.clone(),
        binary: LlamaBinary::Cli,
        model: opts.model.clone(),
        rpc_endpoints: endpoints.clone(),
        prompt: opts.prompt.clone(),
        n_predict: opts.n_predict,
        ctx_size: opts.ctx_size,
        ngl: opts.ngl,
    };

    println!("--- llama.cpp command ---");
    println!("{}", inf.display());
    println!("-------------------------");

    ui.push(MeshEvent::Custom {
        label: "INFER".to_string(),
        detail: if endpoints.is_empty() {
            "LOCAL ONLY — llama-cli without --rpc".into()
        } else {
            format!("--rpc {}", endpoints.join(","))
        },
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
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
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
    if !endpoints.is_empty() && stderr.contains("Failed to connect") {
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

struct InteractiveCfg {
    wait_for_helpers: usize,
    peer_id: String,
    allow_peer: Vec<String>,
}

/// Interactive session: keep discovering, auto-load the model once enough
/// helpers are live, and serve prompts from the app panel until Ctrl-C.
fn should_load_llama(opts: &MainOpts) -> bool {
    if !opts.notes_demo {
        return true;
    }
    if !opts.model.is_file() {
        return false;
    }
    let server = "llama-server";
    let bin = match &opts.llama_bin_dir {
        Some(dir) => dir.join(server),
        None => PathBuf::from(server),
    };
    bin.is_file() || which_bin(server)
}

fn which_bin(name: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| {
            std::env::split_paths(&paths).any(|dir| dir.join(name).is_file())
        })
        .unwrap_or(false)
}

async fn run_interactive(
    mut node: Core,
    ui: UiHandle,
    session: Shared,
    engine_tx: Option<mpsc::Sender<EngineCmd>>,
    mut dial_rx: mpsc::Receiver<DialRequest>,
    cfg: InteractiveCfg,
) -> Result<()> {
    let wait_for_helpers = cfg.wait_for_helpers;
    let allow_peer = cfg.allow_peer;
    if engine_tx.is_none() {
        println!("Interactive mode: notes demo — answer from retrieved notes (no llama-server).");
    } else if wait_for_helpers == 0 {
        println!("Interactive mode: local-only — loading the model on this machine.");
    } else {
        println!("Interactive mode: the model loads once {wait_for_helpers} helper(s) are live.");
    }
    let mut last_rejoin = Instant::now();
    let mut last_beat = Instant::now() - Duration::from_secs(10);
    let mut auto_started = false;
    let beat = CoordinatorBeat::new(cfg.peer_id);
    let shutdown = shutdown_signal();
    tokio::pin!(shutdown);
    loop {
        tokio::select! {
            _ = &mut shutdown => {
                // Returning drops the engine supervisor, whose child has
                // kill_on_drop, so llama-server stops with us.
                println!("main shutting down");
                break;
            }
            Some(req) = dial_rx.recv() => {
                dial_peer(&mut node, &ui, req.peer_id, req.addr).await;
            }
            _ = tokio::time::sleep(Duration::from_millis(100)) => {
                if last_rejoin.elapsed() > Duration::from_secs(4) {
                    let _ = node
                        .query_network(AppData::GossipsubJoinNetwork(TOPIC.to_string()))
                        .await;
                    last_rejoin = Instant::now();
                }
                if last_beat.elapsed() > Duration::from_secs(3) {
                    let _ = broadcast_beat(&mut node, &beat).await;
                    last_beat = Instant::now();
                }
                while let Some(event) = node.next_event().await {
                    if let Some(a) = handle_net_event(event, &ui, &session).await {
                        if !peer_allowed(&a.peer_id, &allow_peer) {
                            tracing::info!(peer = %a.peer_id, "ignored helper announce (not on allowlist)");
                            continue;
                        }
                        record_helper(&session, &ui, a).await;
                    }
                }
                if !auto_started
                    && session.read().await.live_endpoints().len() >= wait_for_helpers
                {
                    auto_started = true;
                    if let Some(tx) = &engine_tx {
                        tx.send(EngineCmd::Start)
                            .await
                            .map_err(|_| anyhow!("engine supervisor stopped"))?;
                    }
                }
            }
        }
    }
    Ok(())
}

async fn broadcast_beat(node: &mut Core, beat: &CoordinatorBeat) -> bool {
    let bytes = beat.encode();
    let req = AppData::GossipsubBroadcastMessage {
        topic: TOPIC.to_string(),
        message: vec![bytes],
    };
    node.query_network(req).await.is_ok()
}

/// Store an announce in the session; log + push a UI event the first time.
/// Returns `true` when the helper was not known before.
async fn record_helper(session: &Shared, ui: &UiHandle, a: HelperAnnounce) -> bool {
    let endpoint = a.rpc_endpoint();
    let peer = a.peer_id.clone();
    let is_new = session.write().await.record_helper(a);
    if is_new {
        println!("Discovered helper {peer} → {endpoint}");
        ui.push(MeshEvent::Custom {
            label: "HELPER".to_string(),
            detail: endpoint,
        })
        .await;
    }
    is_new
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

async fn handle_net_event(
    event: NetworkEvent,
    ui: &UiHandle,
    session: &Shared,
) -> Option<HelperAnnounce> {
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
            None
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
