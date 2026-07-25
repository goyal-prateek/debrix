//! OTLP/HTTP receiver on localhost (default port from `packages/ports.json`).
//!
//! - `POST /v1/traces` — queue-then-ACK span metadata ingest
//! - `POST /v1/payloads` — content-addressed conversation blobs
//! - `POST /mocks/resolve` — Tool Mocker rule resolution for the SDK

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use opentelemetry_proto::tonic::collector::trace::v1::{
    ExportTraceServiceRequest, ExportTraceServiceResponse,
};
use prost::Message;
use tokio::net::TcpListener;

use crate::db::{Db, PayloadUpsert, ReplayConsume};
use crate::health::Health;
use crate::mocks::{
    replay_response_from_output, resolve_response, select_rule, ResolveRequest, ResolveResponse,
};
use crate::payloads::{gunzip, BlobStore, DEFAULT_MAX_PAYLOAD_BYTES};
use crate::ports::{is_addr_in_use, socket_addr, PortsState, ServerHandles};

/// Max OTLP traces body (metadata only) — 16 MiB.
pub const TRACES_BODY_LIMIT: usize = 16 * 1024 * 1024;

/// Max payload upload body (compressed) — slightly above uncompressed cap.
pub const PAYLOADS_BODY_LIMIT: usize = (DEFAULT_MAX_PAYLOAD_BYTES as usize) + 1024 * 1024;

#[derive(Clone)]
pub struct IngestState {
    pub spans_received: Arc<AtomicU64>,
    pub requests_received: Arc<AtomicU64>,
    pub db: Db,
    pub blobs: BlobStore,
    pub health: Health,
    pub data_dir: PathBuf,
    ingest_tx: std::sync::mpsc::SyncSender<Vec<u8>>,
}

impl IngestState {
    pub fn new(db: Db, blobs: BlobStore, health: Health, data_dir: PathBuf) -> Self {
        let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(256);
        let state = Self {
            spans_received: Arc::new(AtomicU64::new(0)),
            requests_received: Arc::new(AtomicU64::new(0)),
            db,
            blobs,
            health,
            data_dir,
            ingest_tx: tx,
        };
        spawn_ingest_worker(state.clone(), rx);
        state
    }

    /// Test helper: construct state and process ingest synchronously via channel drain.
    #[cfg(test)]
    pub fn new_for_tests(db: Db) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "debrix-otlp-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let blobs = BlobStore::open(dir.join("payloads"), DEFAULT_MAX_PAYLOAD_BYTES).unwrap();
        Self::new(db, blobs, Health::new(), dir)
    }

    pub fn span_count(&self) -> u64 {
        self.spans_received.load(Ordering::Relaxed)
    }

    pub fn request_count(&self) -> u64 {
        self.requests_received.load(Ordering::Relaxed)
    }

    pub fn refresh_disk_stats(&self) {
        let payloads = self.blobs.total_bytes_on_disk();
        let db_bytes = std::fs::metadata(self.data_dir.join("debrix.db"))
            .map(|m| m.len())
            .unwrap_or(0);
        self.health.set_disk_stats(payloads, db_bytes);
    }
}

fn spawn_ingest_worker(state: IngestState, rx: std::sync::mpsc::Receiver<Vec<u8>>) {
    std::thread::Builder::new()
        .name("debrix-ingest".into())
        .spawn(move || {
            while let Ok(bytes) = rx.recv() {
                state.health.add_pending_ingest(-1);
                match decode_and_ingest(&state.db, &bytes) {
                    Ok(written) => {
                        state.spans_received.fetch_add(written, Ordering::Relaxed);
                        state.requests_received.fetch_add(1, Ordering::Relaxed);
                        state.health.set_ingest_error(None);
                        println!(
                            "[debrix/otlp] persisted {written} span(s) (session total {})",
                            state.span_count()
                        );
                    }
                    Err(err) => {
                        eprintln!("[debrix/otlp] db ingest error: {err}");
                        state.health.set_ingest_error(Some(err));
                    }
                }
            }
        })
        .expect("spawn debrix ingest worker");
}

fn decode_and_ingest(db: &Db, bytes: &[u8]) -> Result<u64, String> {
    let request = ExportTraceServiceRequest::decode(bytes)
        .map_err(|e| format!("invalid OTLP protobuf in queue: {e}"))?;
    db.ingest_export(&request)
        .map_err(|e| format!("db ingest error: {e}"))
}

fn maybe_gunzip(headers: &HeaderMap, body: Bytes) -> Result<Bytes, String> {
    let encoding = headers
        .get(header::CONTENT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if encoding.eq_ignore_ascii_case("gzip") {
        Ok(Bytes::from(gunzip(&body)?))
    } else {
        Ok(body)
    }
}

fn count_spans(req: &ExportTraceServiceRequest) -> u64 {
    req.resource_spans
        .iter()
        .flat_map(|rs| rs.scope_spans.iter())
        .map(|ss| ss.spans.len() as u64)
        .sum()
}

async fn export_traces(
    State(state): State<IngestState>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let body = match maybe_gunzip(&headers, body) {
        Ok(b) => b,
        Err(err) => {
            return (StatusCode::BAD_REQUEST, format!("gzip error: {err}")).into_response();
        }
    };

    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/x-protobuf");

    // Decode early for 400s; re-encode to protobuf for the queue for a single worker path.
    let request = if content_type.contains("json") {
        match serde_json::from_slice::<ExportTraceServiceRequest>(&body) {
            Ok(req) => req,
            Err(err) => {
                eprintln!("[debrix/otlp] JSON decode error: {err}");
                return (StatusCode::BAD_REQUEST, format!("invalid OTLP JSON: {err}"))
                    .into_response();
            }
        }
    } else {
        match ExportTraceServiceRequest::decode(body.as_ref()) {
            Ok(req) => req,
            Err(err) => {
                eprintln!("[debrix/otlp] protobuf decode error: {err}");
                return (
                    StatusCode::BAD_REQUEST,
                    format!("invalid OTLP protobuf: {err}"),
                )
                    .into_response();
            }
        }
    };

    let n = count_spans(&request);
    let queued = request.encode_to_vec();
    state.health.add_pending_ingest(1);
    if state.ingest_tx.try_send(queued).is_err() {
        state.health.add_pending_ingest(-1);
        state
            .health
            .set_ingest_error(Some("ingest queue full".into()));
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "ingest queue full".to_string(),
        )
            .into_response();
    }
    println!("[debrix/otlp] queued {n} span(s) for ingest");

    let response = ExportTraceServiceResponse::default();
    if content_type.contains("json") {
        match serde_json::to_vec(&response) {
            Ok(bytes) => (
                StatusCode::OK,
                [(header::CONTENT_TYPE, "application/json")],
                bytes,
            )
                .into_response(),
            Err(err) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("encode error: {err}"),
            )
                .into_response(),
        }
    } else {
        (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/x-protobuf")],
            response.encode_to_vec(),
        )
            .into_response()
    }
}

async fn export_payload(
    State(state): State<IngestState>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let claimed = headers
        .get("x-debrix-sha256")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_ascii_lowercase());
    let Some(claimed) = claimed else {
        return (
            StatusCode::BAD_REQUEST,
            "missing X-Debrix-Sha256 header".to_string(),
        )
            .into_response();
    };

    let gzip_encoded = headers
        .get(header::CONTENT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.eq_ignore_ascii_case("gzip"))
        .unwrap_or(false);

    let kind = headers
        .get("x-debrix-kind")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let trace_id = headers
        .get("x-debrix-trace-id")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let service_name = headers
        .get("x-debrix-service-name")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let agent_name = headers
        .get("x-debrix-agent-name")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());

    let store = state.blobs.clone();
    let db = state.db.clone();
    let health = state.health.clone();

    let result = tokio::task::spawn_blocking(move || {
        store
            .put_with_claimed_sha(&body, gzip_encoded, &claimed)
            .and_then(|(sha, bytes)| {
                let path = store.path_for_sha(&sha).to_string_lossy().to_string();
                db.upsert_payload(PayloadUpsert {
                    sha256: &sha,
                    path: &path,
                    bytes: bytes as i64,
                    kind: kind.as_deref(),
                    service_name: service_name.as_deref(),
                    agent_name: agent_name.as_deref(),
                    trace_id: trace_id.as_deref(),
                })
                .map_err(|e| e.to_string())?;
                Ok((sha, bytes))
            })
    })
    .await;

    match result {
        Ok(Ok((sha, bytes))) => {
            health.set_payload_error(None);
            state.refresh_disk_stats();
            (
                StatusCode::OK,
                [(header::CONTENT_TYPE, "application/json")],
                serde_json::json!({ "sha256": sha, "bytes": bytes }).to_string(),
            )
                .into_response()
        }
        Ok(Err(err)) => {
            health.set_payload_error(Some(err.clone()));
            let status = if err.contains("exceeds max") {
                StatusCode::PAYLOAD_TOO_LARGE
            } else if err.contains("mismatch") {
                StatusCode::BAD_REQUEST
            } else {
                StatusCode::INTERNAL_SERVER_ERROR
            };
            (status, err).into_response()
        }
        Err(err) => {
            let msg = format!("payload worker error: {err}");
            health.set_payload_error(Some(msg.clone()));
            (StatusCode::INTERNAL_SERVER_ERROR, msg).into_response()
        }
    }
}

async fn resolve_mock(
    State(state): State<IngestState>,
    Json(req): Json<ResolveRequest>,
) -> impl IntoResponse {
    let kind = req.kind.trim();
    let name = req.name.trim();
    if kind.is_empty() || name.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(ResolveResponse::Passthrough));
    }
    let server = req
        .server
        .as_ref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let trace_id = req
        .trace_id
        .as_ref()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty());

    // Deterministic Replay takes priority when a session is armed/running.
    // Disabled LLM slots return Passthrough and skip mock rules (live provider).
    match state
        .db
        .try_consume_replay_with_trace(kind, name, server.as_deref(), trace_id)
    {
        Ok(ReplayConsume::Replay(output_json)) => {
            return (
                StatusCode::OK,
                Json(replay_response_from_output(&output_json)),
            );
        }
        Ok(ReplayConsume::Passthrough) => {
            return (StatusCode::OK, Json(ResolveResponse::Passthrough));
        }
        Ok(ReplayConsume::Miss) => {}
        Err(err) => {
            eprintln!("[debrix/replay] resolve failed: {err}");
        }
    }

    let settings = crate::settings::load_settings(&state.data_dir);
    if !settings.mocks_enabled {
        return (StatusCode::OK, Json(ResolveResponse::Passthrough));
    }
    match state
        .db
        .list_enabled_mock_rules(kind, name, server.as_deref())
    {
        Ok(rules) => {
            let selected = select_rule(&rules, req.arguments.as_ref());
            (StatusCode::OK, Json(resolve_response(selected)))
        }
        Err(err) => {
            eprintln!("[debrix/mocks] resolve failed: {err}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ResolveResponse::Passthrough),
            )
        }
    }
}

/// Build the OTLP/HTTP router.
pub fn router(state: IngestState) -> Router {
    Router::new()
        .route(
            "/v1/traces",
            post(export_traces).layer(DefaultBodyLimit::max(TRACES_BODY_LIMIT)),
        )
        .route(
            "/v1/payloads",
            post(export_payload).layer(DefaultBodyLimit::max(PAYLOADS_BODY_LIMIT)),
        )
        .route("/mocks/resolve", post(resolve_mock))
        .with_state(state)
}

/// Bind and serve OTLP/HTTP until the future is dropped / process exits.
pub async fn serve(addr: SocketAddr, state: IngestState) -> Result<(), std::io::Error> {
    let listener = TcpListener::bind(addr).await?;
    println!("[debrix/otlp] listening on http://{addr}/v1/traces, /v1/payloads, /mocks/resolve");
    axum::serve(listener, router(state)).await
}

/// Spawn (or re-spawn) the OTLP receiver on the given port.
pub fn spawn_receiver(
    state: IngestState,
    ports: PortsState,
    handles: Arc<ServerHandles>,
    port: u16,
) {
    let addr = socket_addr(port);
    let gen = ports.begin_otlp();
    ports.set_otlp(gen, port, false, false, None);

    let join = tauri::async_runtime::spawn(async move {
        // Let a superseded listener finish closing before rebinding.
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
        if gen != ports.otlp_gen() {
            return;
        }
        match TcpListener::bind(addr).await {
            Ok(listener) => {
                ports.set_otlp(gen, port, true, false, None);
                println!(
                    "[debrix/otlp] listening on http://{addr}/v1/traces, /v1/payloads, /mocks/resolve"
                );
                if let Err(err) = axum::serve(listener, router(state)).await {
                    // Aborted tasks often surface as errors — ignore if superseded.
                    if gen == ports.otlp_gen() {
                        eprintln!("[debrix/otlp] server error: {err}");
                        ports.set_otlp(gen, port, false, false, Some(err.to_string()));
                    }
                }
            }
            Err(err) => {
                let busy = is_addr_in_use(&err);
                let msg = if busy {
                    format!("Port {port} is already in use")
                } else {
                    format!("Failed to bind OTLP on {addr}: {err}")
                };
                eprintln!("[debrix/otlp] {msg}");
                ports.set_otlp(gen, port, false, busy, Some(msg));
            }
        }
    });
    handles.replace_otlp(join);
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use opentelemetry_proto::tonic::trace::v1::{ResourceSpans, ScopeSpans, Span};
    use tower::ServiceExt;

    fn sample_request(span_count: usize) -> ExportTraceServiceRequest {
        let spans = (0..span_count)
            .map(|i| {
                let mut tid = vec![0u8; 16];
                tid[15] = (i + 1) as u8;
                let mut sid = vec![0u8; 8];
                sid[7] = (i + 1) as u8;
                Span {
                    trace_id: tid,
                    span_id: sid,
                    name: format!("span-{i}"),
                    ..Default::default()
                }
            })
            .collect();
        ExportTraceServiceRequest {
            resource_spans: vec![ResourceSpans {
                scope_spans: vec![ScopeSpans {
                    spans,
                    ..Default::default()
                }],
                ..Default::default()
            }],
        }
    }

    async fn wait_spans(state: &IngestState, n: u64) {
        for _ in 0..100 {
            if state.span_count() >= n && state.db.span_count().unwrap() >= n as i64 {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        panic!(
            "timed out waiting for {n} spans (got session={}, db={})",
            state.span_count(),
            state.db.span_count().unwrap()
        );
    }

    #[tokio::test]
    async fn accepts_protobuf_and_persists() {
        let db = Db::open_in_memory().unwrap();
        let state = IngestState::new_for_tests(db.clone());
        let app = router(state.clone());
        let req_body = sample_request(2).encode_to_vec();

        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/traces")
                    .header(header::CONTENT_TYPE, "application/x-protobuf")
                    .body(Body::from(req_body))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        wait_spans(&state, 2).await;
        assert_eq!(state.request_count(), 1);
    }

    #[tokio::test]
    async fn accepts_json_traces() {
        let db = Db::open_in_memory().unwrap();
        let state = IngestState::new_for_tests(db);
        let app = router(state.clone());
        let req_body = serde_json::to_vec(&sample_request(1)).unwrap();

        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/traces")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(req_body))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        wait_spans(&state, 1).await;
    }

    #[tokio::test]
    async fn accepts_payload_upload() {
        use crate::payloads::sha256_hex;
        let db = Db::open_in_memory().unwrap();
        let state = IngestState::new_for_tests(db.clone());
        let app = router(state.clone());
        let body = br#"[{"role":"user","content":"hello"}]"#;
        let sha = sha256_hex(body);

        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/payloads")
                    .header("x-debrix-sha256", &sha)
                    .header("x-debrix-kind", "messages")
                    .header("x-debrix-service-name", "basic-agent")
                    .header("x-debrix-agent-name", "research_agent")
                    .header("x-debrix-trace-id", "abc")
                    .body(Body::from(body.as_slice()))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let meta = db.get_payload_meta(&sha).unwrap().unwrap();
        assert_eq!(meta.bytes, body.len() as i64);
        assert_eq!(meta.kind.as_deref(), Some("messages"));
        assert_eq!(meta.agent_name.as_deref(), Some("research_agent"));
        assert_eq!(meta.service_name.as_deref(), Some("basic-agent"));
    }

    #[test]
    fn count_spans_sums_nested() {
        let req = sample_request(3);
        assert_eq!(count_spans(&req), 3);
    }
}
