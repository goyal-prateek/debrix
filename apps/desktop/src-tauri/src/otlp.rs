//! OTLP/HTTP receiver on localhost:4318.
//!
//! Accepts `POST /v1/traces`, decodes protobuf/JSON, persists to SQLite.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::Router;
use opentelemetry_proto::tonic::collector::trace::v1::{
    ExportTraceServiceRequest, ExportTraceServiceResponse,
};
use prost::Message;
use tokio::net::TcpListener;

use crate::db::Db;

/// Default OTLP/HTTP bind address (localhost only).
pub const DEFAULT_ADDR: &str = "127.0.0.1:4318";

#[derive(Clone)]
pub struct IngestState {
    /// Total spans successfully decoded since process start.
    pub spans_received: Arc<AtomicU64>,
    /// Total successful export requests.
    pub requests_received: Arc<AtomicU64>,
    pub db: Db,
}

impl IngestState {
    pub fn new(db: Db) -> Self {
        Self {
            spans_received: Arc::new(AtomicU64::new(0)),
            requests_received: Arc::new(AtomicU64::new(0)),
            db,
        }
    }

    pub fn span_count(&self) -> u64 {
        self.spans_received.load(Ordering::Relaxed)
    }

    pub fn request_count(&self) -> u64 {
        self.requests_received.load(Ordering::Relaxed)
    }
}

fn count_spans(req: &ExportTraceServiceRequest) -> u64 {
    req.resource_spans
        .iter()
        .flat_map(|rs| rs.scope_spans.iter())
        .map(|ss| ss.spans.len() as u64)
        .sum()
}

async fn export_traces(State(state): State<IngestState>, headers: HeaderMap, body: Bytes) -> Response {
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/x-protobuf");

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
    match state.db.ingest_export(&request) {
        Ok(written) => {
            state.spans_received.fetch_add(written, Ordering::Relaxed);
            state.requests_received.fetch_add(1, Ordering::Relaxed);
            println!(
                "[debrix/otlp] persisted {written}/{n} span(s) (session total {})",
                state.span_count()
            );
        }
        Err(err) => {
            eprintln!("[debrix/otlp] db ingest error: {err}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("db ingest error: {err}"),
            )
                .into_response();
        }
    }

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

/// Build the OTLP/HTTP router.
pub fn router(state: IngestState) -> Router {
    Router::new()
        .route("/v1/traces", post(export_traces))
        .with_state(state)
}

/// Bind and serve OTLP/HTTP until the future is dropped / process exits.
pub async fn serve(addr: SocketAddr, state: IngestState) -> Result<(), std::io::Error> {
    let listener = TcpListener::bind(addr).await?;
    println!("[debrix/otlp] listening on http://{addr}/v1/traces");
    axum::serve(listener, router(state)).await
}

/// Spawn the OTLP receiver on the Tauri async runtime.
pub fn spawn_receiver(state: IngestState) {
    let addr: SocketAddr = DEFAULT_ADDR
        .parse()
        .expect("DEFAULT_ADDR must be a valid socket address");
    tauri::async_runtime::spawn(async move {
        if let Err(err) = serve(addr, state).await {
            eprintln!("[debrix/otlp] server error: {err}");
        }
    });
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

    #[tokio::test]
    async fn accepts_protobuf_and_persists() {
        let db = Db::open_in_memory().unwrap();
        let state = IngestState::new(db.clone());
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
        assert_eq!(state.span_count(), 2);
        assert_eq!(state.request_count(), 1);
        assert_eq!(db.span_count().unwrap(), 2);
    }

    #[tokio::test]
    async fn accepts_json_traces() {
        let db = Db::open_in_memory().unwrap();
        let state = IngestState::new(db);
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
        assert_eq!(state.span_count(), 1);
    }

    #[test]
    fn count_spans_sums_nested() {
        let req = sample_request(3);
        assert_eq!(count_spans(&req), 3);
    }
}
