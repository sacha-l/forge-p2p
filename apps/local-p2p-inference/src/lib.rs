//! Local P2P inference coordination library (SwarmNL gossip + llama.cpp RPC).

pub mod allowlist;
pub mod api;
pub mod cli;
pub mod command;
pub mod engine;
pub mod fit;
pub mod helper;
pub mod join;
pub mod main_role;
pub mod models;
pub mod node;
pub mod notes;
pub mod paths;
pub mod preflight;
pub mod protocol;
pub mod session;
pub mod split;
pub mod tunnel;
pub mod ui_tls;

pub use command::{rpc_server_binary, rpc_server_command, InferenceCommand, LlamaBinary};
pub use protocol::{CoordinatorBeat, HelperAnnounce, TOPIC};
