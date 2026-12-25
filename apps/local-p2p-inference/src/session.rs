//! Shared, UI-facing state for one helper or main process.
//!
//! The SwarmNL event loop, the llama-server supervisor and the axum handlers
//! all hold a [`Shared`] handle. [`SessionState::snapshot`] is what
//! `GET /api/inference/status` returns to the app panel.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::RwLock;

use crate::command::InferenceCommand;
use crate::protocol::HelperAnnounce;

/// A helper is shown as stale when no announce arrived for this long.
pub const STALE_AFTER: Duration = Duration::from_secs(15);

/// Lines of llama-server stderr kept for error display.
const ENGINE_TAIL_LINES: usize = 30;

/// Which side of the pool this process is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Main,
    Helper,
}

/// Lifecycle of the main node's `llama-server`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum EngineStatus {
    /// Waiting for helpers before loading the model.
    Idle,
    /// llama-server is starting and copying layers to the helpers.
    Loading,
    /// llama-server answers `/health`; prompts can run.
    Ready,
    /// Start failed or the process died.
    Error { message: String },
    /// Main was started without `--interactive`: one llama-cli run, no prompt box.
    OneShot,
}

/// A helper announce plus when we last heard it.
#[derive(Debug, Clone)]
pub struct HelperSeen {
    pub announce: HelperAnnounce,
    pub last_seen: Instant,
}

/// Everything the app panel needs to render either role.
#[derive(Debug)]
pub struct SessionState {
    pub role: Role,
    pub interactive: bool,
    pub model: Option<PathBuf>,
    pub wait_for_helpers: usize,

    // ---- main ----
    pub engine: EngineStatus,
    /// Bumped on every llama-server start so stale stderr readers stay quiet.
    pub engine_gen: u64,
    pub helpers: BTreeMap<String, HelperSeen>,
    /// `--rpc` list the running llama-server was started with.
    pub active_rpc: Vec<String>,
    /// MiB of model weights per device key (`"local"` or `"rpc:host:port"`).
    pub split: BTreeMap<String, f64>,
    pub engine_tail: VecDeque<String>,
    pub runs: u64,

    // ---- helper ----
    pub rpc_endpoint: Option<String>,
    /// `Some(true)` = this process spawned the RPC worker and it is up;
    /// `Some(false)` = spawned but exited; `None` = run externally.
    pub rpc_worker_up: Option<bool>,
    pub announce_every: Option<Duration>,
    pub last_announce: Option<Instant>,

    // ---- both ----
    pub connected: HashSet<String>,
}

/// Handle shared between the event loop, engine supervisor and HTTP handlers.
pub type Shared = Arc<RwLock<SessionState>>;

impl SessionState {
    fn base(role: Role) -> Self {
        Self {
            role,
            interactive: false,
            model: None,
            wait_for_helpers: 0,
            engine: EngineStatus::Idle,
            engine_gen: 0,
            helpers: BTreeMap::new(),
            active_rpc: Vec::new(),
            split: BTreeMap::new(),
            engine_tail: VecDeque::new(),
            runs: 0,
            rpc_endpoint: None,
            rpc_worker_up: None,
            announce_every: None,
            last_announce: None,
            connected: HashSet::new(),
        }
    }

    /// State for the main (prompt-side) node.
    pub fn new_main(model: PathBuf, wait_for_helpers: usize, interactive: bool) -> Shared {
        let mut s = Self::base(Role::Main);
        s.model = Some(model);
        s.wait_for_helpers = wait_for_helpers;
        s.interactive = interactive;
        if !interactive {
            s.engine = EngineStatus::OneShot;
        }
        Arc::new(RwLock::new(s))
    }

    /// State for a helper (compute-lending) node.
    pub fn new_helper(
        rpc_endpoint: String,
        spawned_worker: bool,
        announce_every: Duration,
    ) -> Shared {
        let mut s = Self::base(Role::Helper);
        s.rpc_endpoint = Some(rpc_endpoint);
        s.rpc_worker_up = spawned_worker.then_some(true);
        s.announce_every = Some(announce_every);
        Arc::new(RwLock::new(s))
    }

    /// Record a helper announce. Returns `true` the first time a peer is seen.
    pub fn record_helper(&mut self, announce: HelperAnnounce) -> bool {
        let is_new = !self.helpers.contains_key(&announce.peer_id);
        self.helpers.insert(
            announce.peer_id.clone(),
            HelperSeen {
                announce,
                last_seen: Instant::now(),
            },
        );
        is_new
    }

    /// RPC endpoints of helpers heard from within [`STALE_AFTER`], in a stable order.
    pub fn live_endpoints(&self) -> Vec<String> {
        let live: Vec<HelperAnnounce> = self
            .helpers
            .values()
            .filter(|h| h.last_seen.elapsed() < STALE_AFTER)
            .map(|h| h.announce.clone())
            .collect();
        InferenceCommand::endpoints_from(&live)
    }

    /// Keep the last few llama-server stderr lines for error display.
    pub fn push_engine_line(&mut self, line: String) {
        self.engine_tail.push_back(line);
        while self.engine_tail.len() > ENGINE_TAIL_LINES {
            self.engine_tail.pop_front();
        }
    }

    /// JSON body for `GET /api/inference/status`.
    pub fn snapshot(&self) -> Value {
        match self.role {
            Role::Main => self.main_snapshot(),
            Role::Helper => self.helper_snapshot(),
        }
    }

    fn main_snapshot(&self) -> Value {
        let model_name = self
            .model
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned());

        let mut machines = vec![json!({
            "kind": "local",
            "label": "This machine",
            "endpoint": Value::Null,
            "in_use": true,
            "stale": false,
            "mib": self.split.get("local").copied(),
        })];

        let mut listed: HashSet<String> = HashSet::new();
        for h in self.helpers.values() {
            let ep = h.announce.rpc_endpoint();
            listed.insert(ep.clone());
            machines.push(json!({
                "kind": "helper",
                "label": short_peer(&h.announce.peer_id),
                "peer_id": h.announce.peer_id,
                "endpoint": ep,
                "free_ram_mb": h.announce.free_ram_mb,
                "free_vram_mb": h.announce.free_vram_mb,
                "last_seen_secs": h.last_seen.elapsed().as_secs(),
                "stale": h.last_seen.elapsed() >= STALE_AFTER,
                "connected": self.connected.contains(&h.announce.peer_id),
                "in_use": self.active_rpc.contains(&ep),
                "mib": self.split.get(&format!("rpc:{ep}")).copied(),
            }));
        }
        // Endpoints the running engine uses whose helper we no longer track.
        for ep in self.active_rpc.iter().filter(|ep| !listed.contains(*ep)) {
            machines.push(json!({
                "kind": "helper",
                "label": ep,
                "endpoint": ep,
                "stale": true,
                "in_use": true,
                "mib": self.split.get(&format!("rpc:{ep}")).copied(),
            }));
        }

        let live = self.live_endpoints();
        let engine_started = matches!(
            self.engine,
            EngineStatus::Loading | EngineStatus::Ready | EngineStatus::Error { .. }
        );
        let pool_changed = self.interactive && engine_started && live != self.active_rpc;
        // Endpoints the running engine still depends on that are no longer live.
        let missing_endpoints: Vec<String> = self
            .active_rpc
            .iter()
            .filter(|ep| !live.contains(ep))
            .cloned()
            .collect();
        // True when the loaded engine has no --rpc list (local-only). Never
        // silent: the UI must show this so a pooled run is never claimed falsely.
        let local_only = self.interactive
            && matches!(
                self.engine,
                EngineStatus::Loading | EngineStatus::Ready | EngineStatus::Error { .. }
            )
            && self.active_rpc.is_empty();

        json!({
            "role": self.role,
            "interactive": self.interactive,
            "model": model_name,
            "wait_for_helpers": self.wait_for_helpers,
            "live_helpers": live.len(),
            "live_endpoints": live,
            "engine": self.engine,
            "active_rpc": self.active_rpc,
            "pool_changed": pool_changed,
            "missing_endpoints": missing_endpoints,
            "local_only": local_only,
            "machines": machines,
            "engine_tail": self.engine_tail,
            "runs": self.runs,
            "connected_peers": self.connected.len(),
        })
    }

    fn helper_snapshot(&self) -> Value {
        json!({
            "role": self.role,
            "rpc_endpoint": self.rpc_endpoint,
            "rpc_worker_up": self.rpc_worker_up,
            "announce_every_secs": self.announce_every.map(|d| d.as_secs()),
            "last_announce_secs": self.last_announce.map(|t| t.elapsed().as_secs()),
            "connected_peers": self.connected.len(),
        })
    }
}

/// `12D3KooWAbc…xyz` → `…xyz` style short label.
fn short_peer(peer_id: &str) -> String {
    let n = peer_id.chars().count();
    if n <= 10 {
        return peer_id.to_string();
    }
    let tail: String = peer_id.chars().skip(n - 6).collect();
    format!("Helper …{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn announce(peer: &str, port: u16) -> HelperAnnounce {
        HelperAnnounce {
            peer_id: peer.into(),
            rpc_host: "10.0.0.2".into(),
            rpc_port: port,
            free_ram_mb: None,
            free_vram_mb: None,
        }
    }

    #[test]
    fn pool_change_detected_after_new_helper() {
        let shared = SessionState::new_main(PathBuf::from("m.gguf"), 1, true);
        let mut s = shared.try_write().expect("lock");
        assert!(s.record_helper(announce("peer-a", 50152)));
        assert!(!s.record_helper(announce("peer-a", 50152)));
        s.active_rpc = s.live_endpoints();
        s.engine = EngineStatus::Ready;
        assert_eq!(s.snapshot()["pool_changed"], false);
        assert_eq!(s.snapshot()["local_only"], false);
        assert!(s.snapshot()["missing_endpoints"]
            .as_array()
            .is_some_and(|a| a.is_empty()));

        s.record_helper(announce("peer-b", 50153));
        let snap = s.snapshot();
        assert_eq!(snap["pool_changed"], true);
        assert_eq!(snap["live_helpers"], 2);
        assert_eq!(snap["machines"].as_array().map(Vec::len), Some(3));
    }

    #[test]
    fn local_only_flag_when_engine_has_no_rpc() {
        let shared = SessionState::new_main(PathBuf::from("m.gguf"), 1, true);
        let mut s = shared.try_write().expect("lock");
        s.engine = EngineStatus::Ready;
        s.active_rpc.clear();
        let snap = s.snapshot();
        assert_eq!(snap["local_only"], true);
        assert_eq!(snap["pool_changed"], false);
    }

    #[test]
    fn missing_endpoints_when_helper_goes_stale() {
        let shared = SessionState::new_main(PathBuf::from("m.gguf"), 1, true);
        let mut s = shared.try_write().expect("lock");
        s.record_helper(announce("peer-a", 50152));
        s.active_rpc = vec!["10.0.0.2:50152".into()];
        s.engine = EngineStatus::Ready;
        // Force the announce past STALE_AFTER without waiting wall-clock time.
        if let Some(h) = s.helpers.get_mut("peer-a") {
            h.last_seen = Instant::now() - STALE_AFTER - Duration::from_secs(1);
        }
        let snap = s.snapshot();
        assert_eq!(snap["pool_changed"], true);
        assert_eq!(snap["local_only"], false);
        assert_eq!(
            snap["missing_endpoints"],
            serde_json::json!(["10.0.0.2:50152"])
        );
        let machines = snap["machines"].as_array().expect("machines");
        let helper = machines
            .iter()
            .find(|m| m["kind"] == "helper")
            .expect("helper row");
        assert_eq!(helper["stale"], true);
        assert_eq!(helper["in_use"], true);
    }
}
