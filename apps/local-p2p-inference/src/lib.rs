//! Local P2P inference coordination library (SwarmNL gossip + llama.cpp RPC).

pub mod api;
pub mod command;
pub mod engine;
pub mod helper;
pub mod main_role;
pub mod node;
pub mod protocol;
pub mod session;

pub use command::{rpc_server_binary, rpc_server_command, InferenceCommand, LlamaBinary};
pub use protocol::{HelperAnnounce, TOPIC};
