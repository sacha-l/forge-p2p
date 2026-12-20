//! App-specific HTTP routes merged into forge-ui via `ForgeUI::with_routes`.
//!
//! - `GET  /api/inference/status`   — role-specific snapshot for the app panel
//! - `POST /api/inference/generate` — stream a completion from the pool (SSE)
//! - `POST /api/inference/restart`  — reload llama-server with the live helpers

use std::convert::Infallible;
use std::sync::Arc;
use std::time::Instant;

use axum::{
    extract::State,
    http::StatusCode,
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
    routing::{get, post},
    Json, Router,
};
use forge_ui::{MeshEvent, UiHandle};
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::{mpsc, OnceCell};
use tokio_stream::wrappers::ReceiverStream;

use crate::engine::EngineCmd;
use crate::session::{EngineStatus, Shared};

/// Longest prompt accepted from the panel (characters).
const MAX_PROMPT_CHARS: usize = 32_000;

/// State behind the app routes.
pub struct ApiState {
    pub session: Shared,
    /// `None` on helpers and on one-shot main.
    pub engine_tx: Option<mpsc::Sender<EngineCmd>>,
    /// Port llama-server listens on (main only).
    pub engine_port: u16,
    /// Set once forge-ui has started, so handlers can log to the event feed.
    pub ui: OnceCell<UiHandle>,
    pub http: reqwest::Client,
}

impl ApiState {
    pub fn new(
        session: Shared,
        engine_tx: Option<mpsc::Sender<EngineCmd>>,
        engine_port: u16,
    ) -> Arc<Self> {
        Arc::new(Self {
            session,
            engine_tx,
            engine_port,
            ui: OnceCell::new(),
            http: reqwest::Client::new(),
        })
    }

    async fn push(&self, label: &str, detail: String) {
        if let Some(ui) = self.ui.get() {
            ui.push(MeshEvent::Custom {
                label: label.to_string(),
                detail,
            })
            .await;
        }
    }
}

/// Build the router to pass to `ForgeUI::with_routes`.
pub fn router(state: Arc<ApiState>) -> Router {
    Router::new()
        .route("/api/inference/status", get(status_handler))
        .route("/api/inference/generate", post(generate_handler))
        .route("/api/inference/restart", post(restart_handler))
        .with_state(state)
}

async fn status_handler(State(state): State<Arc<ApiState>>) -> Json<Value> {
    Json(state.session.read().await.snapshot())
}

async fn restart_handler(State(state): State<Arc<ApiState>>) -> Response {
    let Some(tx) = state.engine_tx.as_ref() else {
        return (
            StatusCode::CONFLICT,
            "this process does not manage llama-server (start main with --interactive)",
        )
            .into_response();
    };
    if matches!(state.session.read().await.engine, EngineStatus::Loading) {
        return (StatusCode::CONFLICT, "model is already loading").into_response();
    }
    match tx.send(EngineCmd::Start).await {
        Ok(()) => StatusCode::ACCEPTED.into_response(),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "engine supervisor stopped").into_response(),
    }
}

#[derive(Debug, Deserialize)]
struct GenerateReq {
    prompt: String,
    #[serde(default)]
    system: Option<String>,
    #[serde(default)]
    max_tokens: Option<u32>,
    #[serde(default)]
    temperature: Option<f32>,
}

async fn generate_handler(
    State(state): State<Arc<ApiState>>,
    Json(req): Json<GenerateReq>,
) -> Response {
    let prompt = req.prompt.trim().to_string();
    if prompt.is_empty() {
        return (StatusCode::BAD_REQUEST, "prompt is empty").into_response();
    }
    if prompt.chars().count() > MAX_PROMPT_CHARS {
        return (StatusCode::PAYLOAD_TOO_LARGE, "prompt is too long").into_response();
    }
    let (rpc, model) = {
        let s = state.session.read().await;
        if s.engine != EngineStatus::Ready {
            return (StatusCode::CONFLICT, "the model is not loaded yet").into_response();
        }
        let model = s
            .model
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned());
        (s.active_rpc.clone(), model)
    };

    let mut messages = Vec::new();
    if let Some(system) = req
        .system
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        messages.push(json!({ "role": "system", "content": system }));
    }
    messages.push(json!({ "role": "user", "content": prompt }));
    let body = json!({
        "messages": messages,
        "stream": true,
        "max_tokens": req.max_tokens.unwrap_or(256).clamp(1, 4096),
        "temperature": req.temperature.unwrap_or(0.7).clamp(0.0, 2.0),
    });

    let url = format!("http://127.0.0.1:{}/v1/chat/completions", state.engine_port);
    let upstream = match state.http.post(&url).json(&body).send().await {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            let code = r.status();
            let text = r.text().await.unwrap_or_default();
            return (
                StatusCode::BAD_GATEWAY,
                format!("llama-server {code}: {text}"),
            )
                .into_response();
        }
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                format!("llama-server unreachable: {e}"),
            )
                .into_response();
        }
    };

    state.session.write().await.runs += 1;
    let machines = rpc.len() + 1;
    state
        .push(
            "INFER",
            format!("prompt sent to pool of {machines} machine(s)"),
        )
        .await;

    let (tx, rx) = mpsc::channel::<Event>(64);
    let api = state.clone();
    tokio::spawn(async move {
        let started = Instant::now();
        let mut tokens: u64 = 0;
        let mut timings: Option<Value> = None;
        let mut buf = String::new();
        let mut stream = upstream.bytes_stream();
        let mut failed: Option<String> = None;

        'outer: while let Some(chunk) = stream.next().await {
            let bytes = match chunk {
                Ok(b) => b,
                Err(e) => {
                    failed = Some(format!("stream interrupted: {e}"));
                    break;
                }
            };
            buf.push_str(&String::from_utf8_lossy(&bytes));
            while let Some(nl) = buf.find('\n') {
                let line: String = buf.drain(..=nl).collect();
                let Some(data) = line.trim().strip_prefix("data:").map(str::trim) else {
                    continue;
                };
                if data == "[DONE]" {
                    break 'outer;
                }
                let Ok(v) = serde_json::from_str::<Value>(data) else {
                    continue;
                };
                if let Some(t) = v.get("timings") {
                    timings = Some(t.clone());
                }
                let piece = v["choices"][0]["delta"]["content"].as_str().unwrap_or("");
                if !piece.is_empty() {
                    tokens += 1;
                    let ev = Event::default()
                        .event("token")
                        .data(json!({ "t": piece }).to_string());
                    if tx.send(ev).await.is_err() {
                        // Browser pressed Stop / closed the tab: dropping the
                        // upstream stream tells llama-server to stop too.
                        api.push("INFER", "stopped by user".into()).await;
                        return;
                    }
                }
            }
        }

        if let Some(message) = failed {
            let _ = tx
                .send(
                    Event::default()
                        .event("error")
                        .data(json!({ "message": message }).to_string()),
                )
                .await;
            api.push("INFER", message).await;
            return;
        }

        let elapsed_ms = started.elapsed().as_millis() as u64;
        let t = timings.unwrap_or(Value::Null);
        let predicted = t["predicted_n"].as_u64().unwrap_or(tokens);
        let tps = t["predicted_per_second"]
            .as_f64()
            .unwrap_or_else(|| predicted as f64 / (elapsed_ms.max(1) as f64 / 1000.0));
        let done = json!({
            "tokens": predicted,
            "prompt_tokens": t["prompt_n"].as_u64(),
            "elapsed_ms": elapsed_ms,
            "tokens_per_sec": tps,
            "rpc": rpc,
            "machines": machines,
            "model": model,
        });
        let _ = tx
            .send(Event::default().event("done").data(done.to_string()))
            .await;
        api.push(
            "INFER",
            format!(
                "{predicted} tokens in {:.1}s on {machines} machine(s)",
                elapsed_ms as f64 / 1000.0
            ),
        )
        .await;
    });

    Sse::new(ReceiverStream::new(rx).map(Ok::<_, Infallible>))
        .keep_alive(KeepAlive::default())
        .into_response()
}
