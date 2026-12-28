//! Clap CLI for local-p2p-inference.
//!
//! Existing `helper` / `main` stay valid. `preflight`, `models`, and `join`
//! are additive wrappers around the same runtimes.

use std::path::PathBuf;
use std::time::Duration;

use clap::{Parser, Subcommand};

use crate::helper::HelperOpts;
use crate::main_role::MainOpts;
use crate::split::SplitMode;

/// App index 3 → base port 53000 (see CLAUDE.md port allocation).
pub const HELPER_TCP: u16 = 53000;
pub const MAIN_TCP: u16 = 53100;
pub const HELPER_UI: u16 = 8080;
pub const MAIN_UI: u16 = 8081;
/// Default llama.cpp RPC port. Avoid 50052 on some cloud VMs.
pub const DEFAULT_RPC_PORT: u16 = 50152;

#[derive(Parser, Debug)]
#[command(
    name = "local-p2p-inference",
    about = "Coordinate llama.cpp multi-machine inference over a trusted LAN via SwarmNL"
)]
pub struct Cli {
    #[command(subcommand)]
    pub role: Role,
}

#[derive(Subcommand, Debug)]
pub enum Role {
    /// Check llama.cpp binaries, optional model, and ports.
    Preflight {
        #[arg(long)]
        llama_bin_dir: Option<PathBuf>,
        /// Path or catalog id (`tiny`).
        #[arg(long)]
        model: Option<PathBuf>,
        /// Extra ports that must be free on localhost.
        #[arg(long = "port")]
        ports: Vec<u16>,
    },
    /// Catalog download / listing (`models.lock`).
    Models {
        #[command(subcommand)]
        cmd: ModelsCmd,
    },
    /// Fill cache/LAN defaults, then run helper or main.
    Join {
        #[command(subcommand)]
        cmd: JoinCmd,
    },
    /// Announce an rpc-server endpoint and keep the forge-ui mesh view alive.
    Helper {
        #[command(flatten)]
        flags: HelperFlags,
    },
    /// Discover helpers and print (or spawn) llama-cli with `--rpc` filled in.
    Main {
        #[command(flatten)]
        flags: MainFlags,
    },
    /// Household notes index: ingest, search, and sync OCR text to the coordinator.
    Notes {
        #[command(subcommand)]
        cmd: NotesCmd,
    },
}

#[derive(Subcommand, Debug)]
pub enum NotesCmd {
    /// Scan a folder into the local index.
    Ingest {
        /// Folder of `.txt` / `.md` / photos. First-level dirs are device names when `--household`.
        #[arg(long)]
        dir: PathBuf,
        /// Device label stored with each note (`computer-a`, `phone`, …).
        #[arg(long, default_value = "coordinator")]
        device: String,
        /// Index JSON path. Default: `.cache/notes-index.json`.
        #[arg(long)]
        index: Option<PathBuf>,
        /// Treat first-level directories as device names.
        #[arg(long)]
        household: bool,
    },
    /// Print indexed notes.
    List {
        #[arg(long)]
        index: Option<PathBuf>,
    },
    /// Keyword search over the local index.
    Search {
        #[arg(long)]
        query: String,
        #[arg(long)]
        index: Option<PathBuf>,
        #[arg(long, default_value_t = 5)]
        limit: usize,
    },
    /// POST OCR records from a folder (or the local index) to a coordinator UI.
    Sync {
        /// Coordinator base URL, e.g. `http://127.0.0.1:8081`.
        #[arg(long)]
        to: String,
        /// Folder to ingest before sending. Optional if `--index` already has records.
        #[arg(long)]
        dir: Option<PathBuf>,
        #[arg(long, default_value = "laptop-b")]
        device: String,
        #[arg(long)]
        index: Option<PathBuf>,
        /// `X-Notes-Token` / Bearer token when the coordinator requires a password.
        #[arg(long)]
        token: Option<String>,
        #[arg(long)]
        household: bool,
        /// PEM CA / self-signed cert to trust when `--to` is HTTPS.
        #[arg(long)]
        ca_cert: Option<PathBuf>,
        /// Accept a self-signed coordinator certificate. Prefer `--ca-cert`.
        #[arg(long)]
        tls_insecure: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum ModelsCmd {
    /// Print catalog ids, sizes, and whether the file is present.
    List,
    /// Download a catalog model and verify SHA-256.
    Fetch {
        /// Catalog id, e.g. `tiny`.
        id: String,
    },
}

#[derive(Subcommand, Debug)]
#[allow(clippy::large_enum_variant)]
pub enum JoinCmd {
    /// Helper with cache bin dir, spawn RPC, detect LAN announce address.
    Helper {
        #[command(flatten)]
        flags: HelperFlags,
    },
    /// Main with cache bin dir; `--model` may be a catalog id.
    Main {
        #[command(flatten)]
        flags: MainFlags,
    },
}

#[derive(Parser, Debug, Clone)]
pub struct HelperFlags {
    /// Address announced to the mesh (what coordinators dial for RPC).
    #[arg(long, default_value = "127.0.0.1")]
    pub rpc_host: String,

    /// Address `ggml-rpc-server` binds to. Default localhost (safer).
    #[arg(long, default_value = "127.0.0.1")]
    pub rpc_bind: String,

    #[arg(long, default_value_t = DEFAULT_RPC_PORT)]
    pub rpc_port: u16,

    #[arg(long, default_value_t = HELPER_TCP)]
    pub tcp_port: u16,

    #[arg(long, default_value_t = HELPER_TCP + 1)]
    pub udp_port: u16,

    #[arg(long, default_value_t = HELPER_UI)]
    pub ui_port: u16,

    #[arg(long)]
    pub free_ram_mb: Option<u64>,

    #[arg(long)]
    pub free_vram_mb: Option<u64>,

    #[arg(long, default_value_t = 3)]
    pub announce_every_secs: u64,

    #[arg(long)]
    pub boot_peer_id: Option<String>,

    #[arg(long)]
    pub boot_addr: Option<String>,

    /// Spawn `rpc-server` from --llama-bin-dir (killed on exit).
    #[arg(long)]
    pub spawn_rpc_server: bool,

    #[arg(long)]
    pub llama_bin_dir: Option<PathBuf>,
}

#[derive(Parser, Debug, Clone)]
pub struct MainFlags {
    /// Path to a GGUF, or a catalog id such as `tiny`. Optional with `--notes-demo`.
    #[arg(long)]
    pub model: Option<PathBuf>,

    #[arg(long, default_value = "Say hello in one short sentence.")]
    pub prompt: String,

    #[arg(long, default_value_t = 32)]
    pub n_predict: i32,

    /// Context window. Interactive mode wants room for pasted text: try 4096.
    #[arg(long, default_value_t = 512)]
    pub ctx_size: u32,

    #[arg(long, default_value_t = MAIN_TCP)]
    pub tcp_port: u16,

    #[arg(long, default_value_t = MAIN_TCP + 1)]
    pub udp_port: u16,

    #[arg(long, default_value_t = MAIN_UI)]
    pub ui_port: u16,

    /// How many distinct helper announces to wait for.
    #[arg(long, default_value_t = 1)]
    pub wait_for_helpers: usize,

    #[arg(long, default_value_t = 45)]
    pub discovery_timeout_secs: u64,

    #[arg(long)]
    pub spawn: bool,

    #[arg(long)]
    pub llama_bin_dir: Option<PathBuf>,

    #[arg(long)]
    pub boot_peer_id: Option<String>,

    #[arg(long)]
    pub boot_addr: Option<String>,

    #[arg(long)]
    pub dial_peer_id: Option<String>,

    #[arg(long)]
    pub dial_addr: Option<String>,

    #[arg(long)]
    pub interactive: bool,

    #[arg(long)]
    pub engine_port: Option<u16>,

    /// Layer-split policy: auto (fit check), always, or never (local-only).
    #[arg(long, default_value = "auto")]
    pub split: SplitMode,

    /// llama.cpp `-ngl` (layers offloaded). Default 99 when splitting.
    #[arg(long, default_value_t = 99)]
    pub ngl: u32,

    /// If set, only these helper PeerIds may enter the pool (repeatable).
    #[arg(long = "allow-peer")]
    pub allow_peer: Vec<String>,

    /// Folder of household notes to retrieve into prompts.
    #[arg(long)]
    pub notes_dir: Option<PathBuf>,

    /// Device label for `--notes-dir` ingest (ignored when the dir is a household tree).
    #[arg(long, default_value = "coordinator")]
    pub notes_device: String,

    /// Answer from retrieved notes when llama.cpp is unavailable.
    #[arg(long)]
    pub notes_demo: bool,

    /// forge-ui bind address. Default localhost. Use `0.0.0.0` so a phone can open the UI.
    /// Non-loopback binds serve HTTPS and require a password.
    #[arg(long, default_value = "127.0.0.1")]
    pub ui_bind: String,

    /// Password / token required for `/api/inference/*` and `/api/notes/*`.
    /// Required (or auto-generated) when `--ui-bind` is not localhost.
    /// Send it as `X-Notes-Token` or `Authorization: Bearer`, never in the URL.
    #[arg(long)]
    pub ui_password: Option<String>,

    /// PEM certificate for UI HTTPS. Optional on LAN bind (a self-signed cert is generated).
    #[arg(long)]
    pub ui_tls_cert: Option<PathBuf>,

    /// PEM private key for UI HTTPS. Must be set together with `--ui-tls-cert`.
    #[arg(long)]
    pub ui_tls_key: Option<PathBuf>,
}

impl HelperFlags {
    pub fn into_opts(self) -> HelperOpts {
        HelperOpts {
            tcp_port: self.tcp_port,
            udp_port: self.udp_port,
            ui_port: self.ui_port,
            rpc_host: self.rpc_host,
            rpc_bind: self.rpc_bind,
            rpc_port: self.rpc_port,
            free_ram_mb: self.free_ram_mb,
            free_vram_mb: self.free_vram_mb,
            announce_every: Duration::from_secs(self.announce_every_secs),
            boot_peer_id: self.boot_peer_id,
            boot_addr: self.boot_addr,
            spawn_rpc_server: self.spawn_rpc_server,
            llama_bin_dir: self.llama_bin_dir,
        }
    }
}

impl MainFlags {
    pub fn into_opts(self, wait_explicit: bool) -> MainOpts {
        let ui_port = self.ui_port;
        MainOpts {
            tcp_port: self.tcp_port,
            udp_port: self.udp_port,
            ui_port,
            model: self.model.unwrap_or_else(|| PathBuf::from("notes-demo")),
            prompt: self.prompt,
            n_predict: self.n_predict,
            ctx_size: self.ctx_size,
            wait_for_helpers: self.wait_for_helpers,
            wait_for_helpers_explicit: wait_explicit,
            discovery_timeout: Duration::from_secs(self.discovery_timeout_secs),
            spawn: self.spawn,
            llama_bin_dir: self.llama_bin_dir,
            boot_peer_id: self.boot_peer_id,
            boot_addr: self.boot_addr,
            dial_peer_id: self.dial_peer_id,
            dial_addr: self.dial_addr,
            interactive: self.interactive,
            engine_port: self
                .engine_port
                .unwrap_or_else(|| ui_port.saturating_add(1000)),
            split: self.split,
            use_split: matches!(self.split, SplitMode::Always),
            ngl: self.ngl,
            ngl_when_local: false,
            allow_peer: self.allow_peer,
            notes_dir: self.notes_dir,
            notes_device: self.notes_device,
            notes_demo: self.notes_demo,
            ui_bind: self.ui_bind,
            ui_password: self.ui_password,
            ui_tls_cert: self.ui_tls_cert,
            ui_tls_key: self.ui_tls_key,
        }
    }
}

/// True when argv contains `--wait-for-helpers`.
pub fn wait_helpers_explicit(args: &[String]) -> bool {
    args.iter()
        .any(|a| a == "--wait-for-helpers" || a.starts_with("--wait-for-helpers="))
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_parses_split_and_join() {
        Cli::command().debug_assert();
        let cli = Cli::try_parse_from([
            "local-p2p-inference",
            "main",
            "--model",
            "tiny",
            "--split",
            "never",
            "--ngl",
            "40",
        ])
        .expect("parse");
        match cli.role {
            Role::Main { flags } => {
                assert_eq!(flags.split, SplitMode::Never);
                assert_eq!(flags.ngl, 40);
            }
            _ => panic!("expected main"),
        }
        let join = Cli::try_parse_from(["local-p2p-inference", "join", "helper"]).expect("join");
        assert!(matches!(join.role, Role::Join { .. }));
        let helper = Cli::try_parse_from(["local-p2p-inference", "helper"]).expect("helper");
        match helper.role {
            Role::Helper { flags } => {
                assert_eq!(flags.rpc_bind, "127.0.0.1");
                assert_eq!(flags.rpc_host, "127.0.0.1");
            }
            _ => panic!("expected helper"),
        }
        let always = Cli::try_parse_from([
            "local-p2p-inference",
            "main",
            "--model",
            "m.gguf",
            "--split",
            "always",
        ])
        .expect("always");
        match always.role {
            Role::Main { flags } => assert_eq!(flags.split, SplitMode::Always),
            _ => panic!("expected main"),
        }
        let demo = Cli::try_parse_from([
            "local-p2p-inference",
            "main",
            "--notes-demo",
            "--interactive",
            "--ui-bind",
            "0.0.0.0",
            "--ui-password",
            "demo",
        ])
        .expect("notes-demo without --model");
        match demo.role {
            Role::Main { flags } => {
                assert!(flags.notes_demo);
                assert!(flags.model.is_none());
                assert_eq!(flags.ui_bind, "0.0.0.0");
                assert_eq!(flags.ui_password.as_deref(), Some("demo"));
            }
            _ => panic!("expected main"),
        }
        let notes = Cli::try_parse_from([
            "local-p2p-inference",
            "notes",
            "search",
            "--query",
            "tomatoes",
        ])
        .expect("notes search");
        assert!(matches!(notes.role, Role::Notes { .. }));
    }
}
