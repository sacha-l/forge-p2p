//! Build the llama.cpp CLI invocation from discovered RPC endpoints.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::protocol::HelperAnnounce;

/// Which llama.cpp frontend binary to invoke on the main node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LlamaBinary {
    /// `llama-cli` — one-shot prompt/completion.
    Cli,
    /// `llama-server` — HTTP server (still accepts `--rpc`).
    Server,
}

impl LlamaBinary {
    fn as_str(self) -> &'static str {
        match self {
            LlamaBinary::Cli => "llama-cli",
            LlamaBinary::Server => "llama-server",
        }
    }
}

/// Parameters for the main-node inference command.
#[derive(Debug, Clone)]
pub struct InferenceCommand {
    /// Path to the llama.cpp binary directory (or empty to rely on `PATH`).
    pub bin_dir: Option<PathBuf>,
    pub binary: LlamaBinary,
    pub model: PathBuf,
    pub rpc_endpoints: Vec<String>,
    pub prompt: String,
    pub n_predict: i32,
    pub ctx_size: u32,
}

impl InferenceCommand {
    /// Collect `--rpc` endpoints from helper announces (dedupe preserving order).
    pub fn endpoints_from(announces: &[HelperAnnounce]) -> Vec<String> {
        let mut out = Vec::new();
        for a in announces {
            let ep = a.rpc_endpoint();
            if !out.contains(&ep) {
                out.push(ep);
            }
        }
        out
    }

    /// Absolute or relative path to the binary.
    pub fn binary_path(&self) -> PathBuf {
        match &self.bin_dir {
            Some(dir) => dir.join(self.binary.as_str()),
            None => PathBuf::from(self.binary.as_str()),
        }
    }

    /// Shell-friendly argv string for printing.
    pub fn display(&self) -> String {
        let mut parts = vec![
            format!("{:?}", self.binary_path().display().to_string()),
            "-m".into(),
            format!("{:?}", self.model.display().to_string()),
        ];
        if !self.rpc_endpoints.is_empty() {
            parts.push("--rpc".into());
            parts.push(format!("{:?}", self.rpc_endpoints.join(",")));
            parts.push("-ngl".into());
            parts.push("99".into());
        }
        parts.push("-p".into());
        parts.push(format!("{:?}", self.prompt));
        parts.push("-n".into());
        parts.push(self.n_predict.to_string());
        parts.push("-c".into());
        parts.push(self.ctx_size.to_string());
        parts.push("--no-display-prompt".into());
        parts.push("--single-turn".into());
        parts.join(" ")
    }

    /// Build a [`Command`] ready to spawn (does not start it).
    ///
    /// Newer llama.cpp `llama-cli` is conversational by default; `--single-turn`
    /// makes `-p` run once and exit (needed for `demo.sh` / `--spawn`).
    /// When helpers are present, `-ngl 99` asks llama.cpp to place layers on
    /// RPC devices instead of keeping everything on the local CPU.
    pub fn to_command(&self) -> Command {
        let mut cmd = Command::new(self.binary_path());
        cmd.arg("-m").arg(&self.model);
        if !self.rpc_endpoints.is_empty() {
            cmd.arg("--rpc")
                .arg(self.rpc_endpoints.join(","))
                .arg("-ngl")
                .arg("99");
        }
        cmd.arg("-p")
            .arg(&self.prompt)
            .arg("-n")
            .arg(self.n_predict.to_string())
            .arg("-c")
            .arg(self.ctx_size.to_string())
            .arg("--no-display-prompt")
            .arg("--single-turn");
        cmd
    }
}

impl InferenceCommand {
    /// Build a long-running `llama-server` [`Command`] bound to localhost.
    ///
    /// Unlike [`InferenceCommand::to_command`] this carries no prompt: the model
    /// is loaded (and its layers spread over `--rpc` devices) once, then prompts
    /// arrive over llama-server's HTTP API. `-ngl 99` asks llama.cpp to place
    /// every layer on a backend device (local GPU and/or RPC helpers) instead of
    /// keeping them all on the local CPU.
    pub fn to_server_command(&self, port: u16) -> Command {
        let mut cmd = Command::new(self.server_binary_path());
        cmd.arg("-m").arg(&self.model);
        if !self.rpc_endpoints.is_empty() {
            cmd.arg("--rpc").arg(self.rpc_endpoints.join(","));
        }
        // `-lv 4` makes llama.cpp print the device list and the per-device
        // `model buffer size` lines the UI uses to show the layer split.
        cmd.arg("-ngl")
            .arg("99")
            .arg("-lv")
            .arg("4")
            .arg("-c")
            .arg(self.ctx_size.to_string())
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--port")
            .arg(port.to_string());
        cmd
    }

    /// Path to `llama-server`, regardless of `self.binary`.
    pub fn server_binary_path(&self) -> PathBuf {
        let name = LlamaBinary::Server.as_str();
        match &self.bin_dir {
            Some(dir) => dir.join(name),
            None => PathBuf::from(name),
        }
    }
}

/// Preferred on-disk names for the llama.cpp RPC worker binary.
///
/// Upstream renamed `rpc-server` → `ggml-rpc-server`; accept either.
pub fn rpc_server_binary(bin_dir: Option<&Path>) -> PathBuf {
    const NAMES: &[&str] = &["ggml-rpc-server", "rpc-server"];
    if let Some(dir) = bin_dir {
        for name in NAMES {
            let p = dir.join(name);
            if p.exists() {
                return p;
            }
        }
        return dir.join(NAMES[0]);
    }
    PathBuf::from(NAMES[0])
}

/// Build the helper-side `ggml-rpc-server` / `rpc-server` command.
pub fn rpc_server_command(bin_dir: Option<&Path>, host: &str, port: u16) -> Command {
    let mut cmd = Command::new(rpc_server_binary(bin_dir));
    cmd.arg("-H").arg(host).arg("-p").arg(port.to_string());
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::HelperAnnounce;

    #[test]
    fn builds_rpc_list_from_announces() {
        let announces = vec![
            HelperAnnounce {
                peer_id: "a".into(),
                rpc_host: "10.0.0.2".into(),
                rpc_port: 50052,
                free_ram_mb: None,
                free_vram_mb: None,
            },
            HelperAnnounce {
                peer_id: "b".into(),
                rpc_host: "10.0.0.3".into(),
                rpc_port: 50052,
                free_ram_mb: None,
                free_vram_mb: None,
            },
        ];
        let endpoints = InferenceCommand::endpoints_from(&announces);
        assert_eq!(endpoints, vec!["10.0.0.2:50052", "10.0.0.3:50052"]);

        let cmd = InferenceCommand {
            bin_dir: Some(PathBuf::from("/opt/llama/bin")),
            binary: LlamaBinary::Cli,
            model: PathBuf::from("model.gguf"),
            rpc_endpoints: endpoints,
            prompt: "hi".into(),
            n_predict: 16,
            ctx_size: 512,
        };
        let display = cmd.display();
        assert!(display.contains("--rpc"));
        assert!(display.contains("10.0.0.2:50052,10.0.0.3:50052"));
        assert!(display.contains("llama-cli"));
        assert!(display.contains("--single-turn"));
        assert!(display.contains("-ngl"));

        let spawned = cmd.to_command();
        let args: Vec<String> = spawned
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(
            args.iter().any(|a| a == "--single-turn"),
            "one-shot must exit after the prompt"
        );
        assert!(
            args.windows(2).any(|w| w[0] == "-ngl" && w[1] == "99"),
            "RPC one-shot should offload layers"
        );
    }

    #[test]
    fn server_command_has_rpc_and_localhost_bind() {
        let cmd = InferenceCommand {
            bin_dir: Some(PathBuf::from("/opt/llama/bin")),
            binary: LlamaBinary::Server,
            model: PathBuf::from("model.gguf"),
            rpc_endpoints: vec!["10.0.0.2:50152".into(), "10.0.0.3:50152".into()],
            prompt: String::new(),
            n_predict: 0,
            ctx_size: 2048,
        };
        let c = cmd.to_server_command(9081);
        assert_eq!(c.get_program(), "/opt/llama/bin/llama-server");
        let args: Vec<String> = c
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let joined = args.join(" ");
        assert!(joined.contains("--rpc 10.0.0.2:50152,10.0.0.3:50152"));
        assert!(joined.contains("--host 127.0.0.1"));
        assert!(joined.contains("--port 9081"));
        assert!(joined.contains("-c 2048"));
        assert!(
            !args.iter().any(|a| a == "-p"),
            "server takes prompts over HTTP"
        );
    }
}
