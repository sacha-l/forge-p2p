//! CLI entrypoint for local P2P llama.cpp RPC coordination.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::Result;
use clap::{Parser, Subcommand};

use local_p2p_inference::helper::{self, HelperOpts};
use local_p2p_inference::main_role::{self, MainOpts};

/// App index 3 → base port 53000 (see CLAUDE.md port allocation).
const HELPER_TCP: u16 = 53000;
const MAIN_TCP: u16 = 53100;
const HELPER_UI: u16 = 8080;
const MAIN_UI: u16 = 8081;
/// Default llama.cpp RPC port. Avoid 50052 in some cloud VMs where that port
/// is already claimed by the environment; 50152 is free for local demos.
const DEFAULT_RPC_PORT: u16 = 50152;

#[derive(Parser, Debug)]
#[command(
    name = "local-p2p-inference",
    about = "Coordinate llama.cpp multi-machine inference over a trusted LAN via SwarmNL"
)]
struct Cli {
    #[command(subcommand)]
    role: Role,
}

#[derive(Subcommand, Debug)]
enum Role {
    /// Announce an rpc-server endpoint and keep the forge-ui mesh view alive.
    Helper {
        /// Host other machines should dial for llama.cpp RPC (use LAN IP on real Wi-Fi).
        #[arg(long, default_value = "127.0.0.1")]
        rpc_host: String,

        /// Port for llama.cpp `rpc-server`.
        #[arg(long, default_value_t = DEFAULT_RPC_PORT)]
        rpc_port: u16,

        #[arg(long, default_value_t = HELPER_TCP)]
        tcp_port: u16,

        #[arg(long, default_value_t = HELPER_TCP + 1)]
        udp_port: u16,

        #[arg(long, default_value_t = HELPER_UI)]
        ui_port: u16,

        #[arg(long)]
        free_ram_mb: Option<u64>,

        #[arg(long)]
        free_vram_mb: Option<u64>,

        /// How often to re-announce over gossip (seconds).
        #[arg(long, default_value_t = 3)]
        announce_every_secs: u64,

        #[arg(long)]
        boot_peer_id: Option<String>,

        #[arg(long)]
        boot_addr: Option<String>,

        /// Spawn `rpc-server` from --llama-bin-dir (killed on exit).
        #[arg(long)]
        spawn_rpc_server: bool,

        /// Directory containing `rpc-server` / `llama-cli` binaries.
        #[arg(long)]
        llama_bin_dir: Option<PathBuf>,
    },

    /// Discover helpers and print (or spawn) llama-cli with `--rpc` filled in.
    Main {
        /// Path to a GGUF model (only needed on the main laptop).
        #[arg(long)]
        model: PathBuf,

        /// Prompt to complete when --spawn is set.
        #[arg(long, default_value = "Say hello in one short sentence.")]
        prompt: String,

        #[arg(long, default_value_t = 32)]
        n_predict: i32,

        /// Context window. Interactive mode wants room for pasted text: try 4096.
        #[arg(long, default_value_t = 512)]
        ctx_size: u32,

        #[arg(long, default_value_t = MAIN_TCP)]
        tcp_port: u16,

        #[arg(long, default_value_t = MAIN_TCP + 1)]
        udp_port: u16,

        #[arg(long, default_value_t = MAIN_UI)]
        ui_port: u16,

        /// How many distinct helper announces to wait for.
        #[arg(long, default_value_t = 1)]
        wait_for_helpers: usize,

        #[arg(long, default_value_t = 45)]
        discovery_timeout_secs: u64,

        /// Actually run llama-cli (otherwise print the command only).
        #[arg(long)]
        spawn: bool,

        #[arg(long)]
        llama_bin_dir: Option<PathBuf>,

        #[arg(long)]
        boot_peer_id: Option<String>,

        #[arg(long)]
        boot_addr: Option<String>,

        /// Explicit dial target (useful for headless demos / CI).
        #[arg(long)]
        dial_peer_id: Option<String>,

        #[arg(long)]
        dial_addr: Option<String>,

        /// Stay running: load the model once across the pool (llama-server)
        /// and take prompts from the web UI instead of a single --prompt run.
        #[arg(long)]
        interactive: bool,

        /// Localhost port for the managed llama-server (default: ui-port + 1000).
        #[arg(long)]
        engine_port: Option<u16>,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "local_p2p_inference=info,forge_ui=info".into()),
        )
        .init();

    match Cli::parse().role {
        Role::Helper {
            rpc_host,
            rpc_port,
            tcp_port,
            udp_port,
            ui_port,
            free_ram_mb,
            free_vram_mb,
            announce_every_secs,
            boot_peer_id,
            boot_addr,
            spawn_rpc_server,
            llama_bin_dir,
        } => {
            helper::run(HelperOpts {
                tcp_port,
                udp_port,
                ui_port,
                rpc_host,
                rpc_port,
                free_ram_mb,
                free_vram_mb,
                announce_every: Duration::from_secs(announce_every_secs),
                boot_peer_id,
                boot_addr,
                spawn_rpc_server,
                llama_bin_dir,
            })
            .await
        }
        Role::Main {
            model,
            prompt,
            n_predict,
            ctx_size,
            tcp_port,
            udp_port,
            ui_port,
            wait_for_helpers,
            discovery_timeout_secs,
            spawn,
            llama_bin_dir,
            boot_peer_id,
            boot_addr,
            dial_peer_id,
            dial_addr,
            interactive,
            engine_port,
        } => {
            main_role::run(MainOpts {
                tcp_port,
                udp_port,
                ui_port,
                model,
                prompt,
                n_predict,
                ctx_size,
                wait_for_helpers,
                discovery_timeout: Duration::from_secs(discovery_timeout_secs),
                spawn,
                llama_bin_dir,
                boot_peer_id,
                boot_addr,
                dial_peer_id,
                dial_addr,
                interactive,
                engine_port: engine_port.unwrap_or_else(|| ui_port.saturating_add(1000)),
            })
            .await
        }
    }
}
