//! Local P2P inference coordination library (SwarmNL gossip + llama.cpp RPC).

pub mod command;
pub mod helper;
pub mod main_role;
pub mod node;
pub mod protocol;

pub use command::{rpc_server_binary, rpc_server_command, InferenceCommand, LlamaBinary};
pub use protocol::{HelperAnnounce, TOPIC};
