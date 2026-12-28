//! App-specific HTTP routes merged into forge-ui via `ForgeUI::with_routes`.
//!
//! - `GET  /api/inference/status`   — role-specific snapshot for the app panel
//! - `POST /api/inference/generate` — stream a completion from the pool (SSE)
//! - `POST /api/inference/restart`  — reload llama-server with the live helpers
//! - `GET  /api/notes`              — indexed household notes
//! - `POST /api/notes/search`       — keyword search
//! - `POST /api/notes/ingest`       — re-scan `--notes-dir`
//! - `POST /api/notes/sync`         — accept OCR records from another device

use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use axum::{
    extract::{Request, State},
    http::{header, StatusCode},
    middleware::{self, Next},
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
use tokio::sync::{mpsc, OnceCell, RwLock};
use tokio_stream::wrappers::ReceiverStream;

use crate::engine::EngineCmd;
use crate::notes::{
    augment_prompt, extractive_answer, retrieve_block, token_ok, NoteHit, NoteRecord, NotesIndex,
};
use crate::session::{EngineStatus, Shared};

/// Longest prompt accepted from the panel (characters).
const MAX_PROMPT_CHARS: usize = 32_000;

/// State behind the app routes.
#[derive(Clone)]
pub struct ApiState {
    pub session: Shared,
    /// `None` on helpers and on one-shot main.
    pub engine_tx: Option<mpsc::Sender<EngineCmd>>,
    /// Port llama-server listens on (main only).
    pub engine_port: u16,
    /// Set once forge-ui has started, so handlers can log to the event feed.
    pub ui: OnceCell<UiHandle>,
    pub http: reqwest::Client,
    /// Household notes index (`None` on helpers).
    pub notes: Option<Arc<RwLock<NotesIndex>>>,
    pub notes_dir: Option<PathBuf>,
    pub notes_device: String,
    pub notes_index_path: Option<PathBuf>,
    pub notes_demo: bool,
    /// When set, `/api/inference/*` and `/api/notes/*` require this token.
    pub ui_password: Option<String>,
    pub last_hits: Arc<RwLock<Vec<NoteHit>>>,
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
            notes: None,
            notes_dir: None,
            notes_device: "coordinator".into(),
            notes_index_path: None,
            notes_demo: false,
            ui_password: None,
            last_hits: Arc::new(RwLock::new(Vec::new())),
        })
    }

    pub fn with_notes(
        mut self: Arc<Self>,
        index: NotesIndex,
        notes_dir: Option<PathBuf>,
        device: String,
        index_path: PathBuf,
        notes_demo: bool,
        ui_password: Option<String>,
    ) -> Arc<Self> {
        let state = Arc::make_mut(&mut self);
        state.notes = Some(Arc::new(RwLock::new(index)));
        state.notes_dir = notes_dir;
        state.notes_device = device;
        state.notes_index_path = Some(index_path);
        state.notes_demo = notes_demo;
        state.ui_password = ui_password;
        self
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
        .route("/api/notes", get(notes_list_handler))
        .route("/api/notes/search", post(notes_search_handler))
        .route("/api/notes/ingest", post(notes_ingest_handler))
        .route("/api/notes/sync", post(notes_sync_handler))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            require_ui_token,
        ))
        .with_state(state)
}

async fn require_ui_token(
    State(state): State<Arc<ApiState>>,
    req: Request,
    next: Next,
) -> Response {
    let Some(expected) = state.ui_password.as_deref() else {
        return next.run(req).await;
    };
    let auth = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok());
    let tok = req
        .headers()
        .get("x-notes-token")
        .and_then(|v| v.to_str().ok());
    // Headers only. A `?token=` query would land in history, Referer, and logs.
    if token_ok(expected, auth, tok) {
        next.run(req).await
    } else {
        (StatusCode::UNAUTHORIZED, "notes token required").into_response()
    }
}

async fn status_handler(State(state): State<Arc<ApiState>>) -> Json<Value> {
    let mut snap = state.session.read().await.snapshot();
    if let Some(obj) = snap.as_object_mut() {
        let count = match &state.notes {
            Some(idx) => idx.read().await.notes.len(),
            None => 0,
        };
        obj.insert("notes_count".into(), json!(count));
        obj.insert("notes_demo".into(), json!(state.notes_demo));
        obj.insert("notes_auth".into(), json!(state.ui_password.is_some()));
        let hits = state.last_hits.read().await.clone();
        obj.insert("notes_hits".into(), json!(hits));
        if state.notes_demo {
            obj.insert("interactive".into(), json!(true));
            // Extractive-only demo has no llama-server; treat the panel as ready.
            if state.engine_tx.is_none() {
                obj.insert("engine".into(), json!({ "state": "ready" }));
                obj.insert("model".into(), json!("notes-demo"));
            }
        }
        let engine_ready = obj
            .get("engine")
            .and_then(|e| e.get("state"))
            .and_then(|s| s.as_str())
            == Some("ready");
        let notes_extractive =
            state.notes_demo && (state.engine_tx.is_none() || !engine_ready);
        obj.insert("notes_extractive".into(), json!(notes_extractive));
    }
    Json(snap)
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

    let (block, hits) = if let Some(idx) = &state.notes {
        retrieve_block(&*idx.read().await, &prompt, 1600)
    } else {
        (String::new(), Vec::new())
    };
    *state.last_hits.write().await = hits.clone();
    let augmented = augment_prompt(&prompt, &block);

    let engine_ready = state.session.read().await.engine == EngineStatus::Ready;
    // Extractive path when llama-server is not managed or not loaded yet.
    if state.notes_demo && (state.engine_tx.is_none() || !engine_ready) {
        return notes_demo_sse(&state, &hits).await;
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
    messages.push(json!({ "role": "user", "content": augmented }));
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
        let hits = api.last_hits.read().await.clone();
        let done = json!({
            "tokens": predicted,
            "prompt_tokens": t["prompt_n"].as_u64(),
            "elapsed_ms": elapsed_ms,
            "tokens_per_sec": tps,
            "rpc": rpc,
            "machines": machines,
            "model": model,
            "notes": hits.iter().map(|h| json!({
                "device": h.record.device,
                "title": h.record.title,
                "score": h.score,
            })).collect::<Vec<_>>(),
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

async fn notes_demo_sse(state: &Arc<ApiState>, hits: &[NoteHit]) -> Response {
    let answer = extractive_answer(hits);
    let (tx, rx) = mpsc::channel::<Event>(8);
    let cited: Vec<Value> = hits
        .iter()
        .map(|h| {
            json!({
                "device": h.record.device,
                "title": h.record.title,
                "score": h.score,
            })
        })
        .collect();
    tokio::spawn(async move {
        let _ = tx
            .send(
                Event::default()
                    .event("token")
                    .data(json!({ "t": answer }).to_string()),
            )
            .await;
        let done = json!({
            "tokens": 1,
            "elapsed_ms": 0,
            "tokens_per_sec": 0.0,
            "rpc": [],
            "machines": 1,
            "model": "notes-demo",
            "notes": cited,
            "extractive": true,
        });
        let _ = tx
            .send(Event::default().event("done").data(done.to_string()))
            .await;
    });
    state.session.write().await.runs += 1;
    Sse::new(ReceiverStream::new(rx).map(Ok::<_, Infallible>))
        .keep_alive(KeepAlive::default())
        .into_response()
}

async fn notes_list_handler(State(state): State<Arc<ApiState>>) -> Response {
    let Some(idx) = &state.notes else {
        return Json(json!({ "notes": [] })).into_response();
    };
    Json(json!({ "notes": idx.read().await.list() })).into_response()
}

#[derive(Debug, Deserialize)]
struct SearchReq {
    query: String,
}

async fn notes_search_handler(
    State(state): State<Arc<ApiState>>,
    Json(req): Json<SearchReq>,
) -> Response {
    let Some(idx) = &state.notes else {
        return Json(json!({ "hits": [] })).into_response();
    };
    let hits = idx.read().await.search(&req.query, 8);
    Json(json!({ "hits": hits })).into_response()
}

async fn notes_ingest_handler(State(state): State<Arc<ApiState>>) -> Response {
    match persist_ingest(&state).await {
        Ok(n) => Json(json!({ "ingested": n })).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, format!("{e:#}")).into_response(),
    }
}

#[derive(Debug, Deserialize)]
struct SyncReq {
    device: String,
    records: Vec<NoteRecord>,
}

async fn notes_sync_handler(
    State(state): State<Arc<ApiState>>,
    Json(req): Json<SyncReq>,
) -> Response {
    let Some(idx) = &state.notes else {
        return (StatusCode::CONFLICT, "notes pool is not enabled").into_response();
    };
    let mut guard = idx.write().await;
    let mut n = 0;
    for mut rec in req.records {
        if rec.device.is_empty() {
            rec.device = req.device.clone();
        }
        if rec.id.is_empty() {
            rec.id = format!("{}:{}", rec.device, rec.source);
        }
        guard.upsert(rec);
        n += 1;
    }
    if let Some(path) = &state.notes_index_path {
        if let Err(e) = guard.save(path) {
            return (StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")).into_response();
        }
    }
    Json(json!({ "synced": n, "device": req.device })).into_response()
}

/// Re-scan `--notes-dir` into the live index and persist.
pub async fn persist_ingest(state: &ApiState) -> anyhow::Result<usize> {
    let Some(idx) = &state.notes else {
        return Ok(0);
    };
    let Some(dir) = &state.notes_dir else {
        return Ok(0);
    };
    let mut guard = idx.write().await;
    let n = crate::notes::ingest_household(&mut guard, dir, &state.notes_device)?;
    if let Some(path) = &state.notes_index_path {
        guard.save(path)?;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notes::{ingest_household, fixture_notes_dir, NotesIndex};
    use crate::session::SessionState;
    use crate::split::SplitMode;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    fn demo_state(password: Option<String>) -> Arc<ApiState> {
        let session = SessionState::new_main(
            PathBuf::from("notes-demo"),
            0,
            true,
            SplitMode::Never,
            false,
        );
        let mut index = NotesIndex::default();
        let fixtures = fixture_notes_dir();
        if fixtures.is_dir() {
            ingest_household(&mut index, &fixtures, "coordinator").unwrap();
        }
        ApiState::new(session, None, 0).with_notes(
            index,
            Some(fixtures),
            "coordinator".into(),
            std::env::temp_dir().join(format!("notes-api-{}.json", std::process::id())),
            true,
            password,
        )
    }

    #[tokio::test]
    async fn generate_without_password_is_rejected_when_auth_on() {
        let app = router(demo_state(Some("secret".into())));
        let res = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/inference/generate")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"prompt":"tomatoes"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn generate_with_token_answers_from_laptop_b() {
        let app = router(demo_state(Some("secret".into())));
        let res = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/inference/generate")
                    .header("content-type", "application/json")
                    .header("x-notes-token", "secret")
                    .body(Body::from(
                        r#"{"prompt":"When were the tomatoes planted?"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(res.into_body(), 64 * 1024)
            .await
            .unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(
            text.contains("12 April") && text.contains("laptop-b"),
            "extractive answer should cite the laptop-b garden note: {text}"
        );
        assert!(
            text.contains("no language model"),
            "extractive SSE must say no model was loaded: {text}"
        );
    }

    #[tokio::test]
    async fn query_string_token_is_rejected() {
        let app = router(demo_state(Some("secret".into())));
        let res = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/inference/generate?token=secret")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"prompt":"tomatoes"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn sync_from_device_b_becomes_searchable() {
        let state = demo_state(None);
        let app = router(state.clone());
        let body = serde_json::json!({
            "device": "laptop-b",
            "records": [{
                "id": "laptop-b:extra.txt",
                "device": "laptop-b",
                "title": "extra",
                "source": "extra.txt",
                "text": "The shed code is 4419.",
                "ingested_unix": 3
            }]
        });
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/notes/sync")
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let search = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/notes/search")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"query":"shed code"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        let bytes = axum::body::to_bytes(search.into_body(), 64 * 1024)
            .await
            .unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("4419"), "{text}");
    }
}
