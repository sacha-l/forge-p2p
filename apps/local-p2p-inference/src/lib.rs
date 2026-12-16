//! Local P2P inference coordination library (SwarmNL gossip + llama.cpp RPC).

pub mod command;
pub mod failover;
pub mod helper;
pub mod lossy_proxy;
pub mod main_role;
pub mod node;
pub mod protocol;

pub use command::{rpc_server_binary, rpc_server_command, InferenceCommand, LlamaBinary};
pub use failover::{retry_until_answered, ForwardPass, RetryReport};
pub use lossy_proxy::{start_lossy_proxy, LossyConfig, LossySnapshot, LossyStats, ProxyHandle};
pub use protocol::{HelperAnnounce, TOPIC};
