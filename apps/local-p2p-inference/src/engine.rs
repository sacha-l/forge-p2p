//! Supervises the main node's long-running `llama-server`.
//!
//! The model is loaded once per session with `--rpc` set to the live helpers,
//! so its layers are copied to the helper machines a single time. Prompts then
//! go to llama-server's HTTP API (see `api.rs`). Changing the pool means a
//! restart, because llama.cpp fixes its RPC devices at load time.

use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use forge_ui::{MeshEvent, UiHandle};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, ChildStderr};
use tokio::sync::mpsc;

use crate::command::{InferenceCommand, LlamaBinary};
use crate::session::{EngineStatus, Shared};

/// How long a model load (including copying layers to helpers) may take.
const LOAD_TIMEOUT: Duration = Duration::from_secs(600);

/// Commands accepted by the supervisor task.
#[derive(Debug, Clone, Copy)]
pub enum EngineCmd {
    /// (Re)start llama-server with the currently live helpers.
    Start,
}

/// Static settings for llama-server.
#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub bin_dir: Option<PathBuf>,
    pub model: PathBuf,
    pub ctx_size: u32,
    pub port: u16,
    pub ngl: u32,
}

/// Run the supervisor until `rx` closes. Kills llama-server on exit.
///
/// Also reaps a crashed `llama-server` (e.g. after a helper RPC abort) so it
/// does not linger as a zombie while the UI already shows `engine: error`.
pub async fn supervise(
    cfg: EngineConfig,
    state: Shared,
    ui: UiHandle,
    mut rx: mpsc::Receiver<EngineCmd>,
) {
    let http = reqwest::Client::new();
    let mut child: Option<Child> = None;
    let mut reap = tokio::time::interval(Duration::from_millis(500));
    reap.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            cmd = rx.recv() => {
                let Some(cmd) = cmd else { break };
                match cmd {
                    EngineCmd::Start => {
                        if let Some(mut old) = child.take() {
                            let _ = old.kill().await;
                            let _ = old.wait().await;
                        }
                        match start(&cfg, &state, &ui, &http).await {
                            Ok(c) => child = Some(c),
                            Err(e) => {
                                let message = format!("{e:#}");
                                tracing::warn!(%message, "llama-server failed to start");
                                state.write().await.engine = EngineStatus::Error {
                                    message: message.clone(),
                                };
                                ui.push(MeshEvent::Custom {
                                    label: "ENGINE".into(),
                                    detail: format!("error: {message}"),
                                })
                                .await;
                            }
                        }
                    }
                }
            }
            _ = reap.tick(), if child.is_some() => {
                if let Some(c) = child.as_mut() {
                    match c.try_wait() {
                        Ok(Some(status)) => {
                            child = None;
                            let mut s = state.write().await;
                            if !matches!(s.engine, EngineStatus::Error { .. }) {
                                s.engine = EngineStatus::Error {
                                    message: format!("llama-server exited ({status})"),
                                };
                                drop(s);
                                ui.push(MeshEvent::Custom {
                                    label: "ENGINE".into(),
                                    detail: format!("llama-server exited ({status})"),
                                })
                                .await;
                            }
                        }
                        Ok(None) => {}
                        Err(e) => {
                            tracing::warn!(error = %e, "failed to poll llama-server");
                            child = None;
                        }
                    }
                }
            }
        }
    }
    if let Some(mut c) = child {
        let _ = c.kill().await;
        let _ = c.wait().await;
    }
}

async fn start(
    cfg: &EngineConfig,
    state: &Shared,
    ui: &UiHandle,
    http: &reqwest::Client,
) -> Result<Child> {
    let (rpc, gen) = {
        let mut s = state.write().await;
        let rpc = s.rpc_endpoints_for_engine();
        s.engine_gen += 1;
        s.engine = EngineStatus::Loading;
        s.active_rpc = rpc.clone();
        s.split.clear();
        s.engine_tail.clear();
        (rpc, s.engine_gen)
    };

    let inf = InferenceCommand {
        bin_dir: cfg.bin_dir.clone(),
        binary: LlamaBinary::Server,
        model: cfg.model.clone(),
        rpc_endpoints: rpc.clone(),
        prompt: String::new(),
        n_predict: 0,
        ctx_size: cfg.ctx_size,
        ngl: cfg.ngl,
    };
    let detail = if rpc.is_empty() {
        // Surface loudly: llama.cpp would otherwise look identical to a pooled
        // run, and the UI must never claim helpers are in use when they are not.
        "LOCAL ONLY — loading model on this machine (no live helpers in --rpc)".to_string()
    } else {
        format!(
            "loading model across {} machines (--rpc {})",
            rpc.len() + 1,
            rpc.join(",")
        )
    };
    println!("Engine: {detail}");
    ui.push(MeshEvent::Custom {
        label: "ENGINE".into(),
        detail: detail.clone(),
    })
    .await;

    let mut cmd = tokio::process::Command::from(inf.to_server_command(cfg.port));
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = cmd.spawn().with_context(|| {
        format!(
            "failed to spawn {}; set --llama-bin-dir",
            inf.server_binary_path().display()
        )
    })?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| anyhow!("llama-server stderr was not captured"))?;
    tokio::spawn(read_stderr(stderr, state.clone(), ui.clone(), gen));

    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait().context("poll llama-server")? {
            return Err(anyhow!("llama-server exited during load ({status})"));
        }
        if let EngineStatus::Error { message } = &state.read().await.engine {
            let _ = child.kill().await;
            return Err(anyhow!("{message}"));
        }
        let health = format!("http://127.0.0.1:{}/health", cfg.port);
        if let Ok(resp) = http.get(&health).send().await {
            if resp.status().is_success() {
                break;
            }
        }
        if started.elapsed() > LOAD_TIMEOUT {
            let _ = child.kill().await;
            return Err(anyhow!("llama-server not healthy after {LOAD_TIMEOUT:?}"));
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    state.write().await.engine = EngineStatus::Ready;
    let secs = started.elapsed().as_secs_f32();
    println!("Engine: ready in {secs:.1}s");
    ui.push(MeshEvent::Custom {
        label: "ENGINE".into(),
        detail: format!("ready in {secs:.1}s"),
    })
    .await;
    Ok(child)
}

/// Follow llama-server stderr: record the layer split, catch RPC failures,
/// and flag an unexpected exit.
async fn read_stderr(stderr: ChildStderr, state: Shared, ui: UiHandle, gen: u64) {
    let mut lines = BufReader::new(stderr).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        tracing::debug!(target: "llama_server", "{line}");
        let mut s = state.write().await;
        if s.engine_gen != gen {
            return;
        }
        if let Some((device, mib)) = parse_split_line(&line) {
            *s.split.entry(device).or_insert(0.0) += mib;
        }
        // llama.cpp silently falls back to local CPU when RPC is unreachable;
        // treat that as an error so the UI never claims a pooled run.
        if line.contains("Failed to connect") {
            s.engine = EngineStatus::Error {
                message: format!("could not reach a helper's RPC worker: {}", line.trim()),
            };
        }
        s.push_engine_line(line);
    }
    let mut s = state.write().await;
    if s.engine_gen == gen && !matches!(s.engine, EngineStatus::Error { .. }) {
        s.engine = EngineStatus::Error {
            message: "llama-server exited".into(),
        };
        drop(s);
        ui.push(MeshEvent::Custom {
            label: "ENGINE".into(),
            detail: "llama-server exited".into(),
        })
        .await;
    }
}

/// Parse a llama.cpp `… <DEVICE> model buffer size = <N> MiB` line.
///
/// Returns `("rpc:<host:port>", MiB)` for RPC devices and `("local", MiB)`
/// for anything else (CPU, CPU_Mapped, Metal, CUDA0, …).
pub fn parse_split_line(line: &str) -> Option<(String, f64)> {
    let (before, after) = line.split_once(" model buffer size")?;
    let device = before.split_whitespace().last()?;
    let value = after
        .trim_start()
        .strip_prefix('=')?
        .split_whitespace()
        .next()?
        .parse::<f64>()
        .ok()?;
    let key = match (device.find('['), device.rfind(']')) {
        (Some(open), Some(close)) if device.starts_with("RPC") && close > open => {
            format!("rpc:{}", &device[open + 1..close])
        }
        _ => "local".to_string(),
    };
    Some((key, value))
}

#[cfg(test)]
mod tests {
    use super::parse_split_line;

    #[test]
    fn parses_rpc_and_local_buffers() {
        assert_eq!(
            parse_split_line("load_tensors: RPC[127.0.0.1:50152] model buffer size =   312.50 MiB"),
            Some(("rpc:127.0.0.1:50152".into(), 312.5))
        );
        assert_eq!(
            parse_split_line("load_tensors:   CPU_Mapped model buffer size =    35.16 MiB"),
            Some(("local".into(), 35.16))
        );
        assert_eq!(
            parse_split_line("load_tensors:        Metal model buffer size = 290.00 MiB"),
            Some(("local".into(), 290.0))
        );
        assert_eq!(
            parse_split_line("llama_kv_cache: CPU KV buffer size = 11.00 MiB"),
            None
        );
        assert_eq!(parse_split_line("main: server is listening"), None);
    }
}
