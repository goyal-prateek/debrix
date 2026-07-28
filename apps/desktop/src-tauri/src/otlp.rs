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
use axum::extract::rejection::JsonRejection;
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

use crate::branches::{
    AbandonControlClaimInput, AcknowledgeDecisionInput, BoundaryRole, BranchAttemptId,
    BranchAttemptStatus, ControlClaimId, DecisionKind, MatchBranchBoundaryInput, OperationKind,
    Provenance, RegisterOccurrenceInput, ReserveControlClaimInput, SubmitDecisionInput,
    TransitionBranchAttemptInput,
};
use crate::control::{ControlRequest, ControlResponse, ManagedControlRequest};
use crate::db::{Db, PayloadUpsert, ReplayConsume};
use crate::failures::{ActorKind, FailureErrorCode, FailureServiceError, MutationActor};
use crate::health::Health;
use crate::mocks::{
    replay_response_from_output, resolve_response, select_rule, ResolveRequest, ResolveResponse,
};
use crate::payloads::{gunzip, BlobStore, DEFAULT_MAX_PAYLOAD_BYTES};
use crate::ports::{is_addr_in_use, socket_addr, PortsState, ServerHandles};
use crate::verification::{VerificationBindRequest, VerificationCheckRequest};

/// Max OTLP traces body (metadata only) — 16 MiB.
pub const TRACES_BODY_LIMIT: usize = 16 * 1024 * 1024;

/// Max payload upload body (compressed) — slightly above uncompressed cap.
pub const PAYLOADS_BODY_LIMIT: usize = (DEFAULT_MAX_PAYLOAD_BYTES as usize) + 1024 * 1024;
pub const VERIFICATION_BODY_LIMIT: usize = 64 * 1024;
const CONTROL_STALE_AFTER_SECONDS: i64 = 30;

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
        let now = chrono::Utc::now();
        if let Err(error) = crate::services::verification::recover(
            &state.db,
            MutationActor {
                kind: ActorKind::System,
                label: "Verification recovery".into(),
            },
        ) {
            eprintln!("[debrix/verification] startup recovery failed: {error}");
        }
        if let Err(error) = crate::services::branches::recover(
            &state.db,
            crate::branches::RecoverBranchControlInput {
                now: now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
                stale_before: (now - chrono::Duration::seconds(CONTROL_STALE_AFTER_SECONDS))
                    .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            },
            MutationActor {
                kind: ActorKind::System,
                label: "Branch control recovery".into(),
            },
        ) {
            eprintln!("[debrix/branches] startup control recovery failed: {error}");
        }
        if let Err(error) =
            crate::services::branches::finalize_ready_attempts(&state.db, &state.blobs)
        {
            eprintln!("[debrix/branches] startup result reconciliation failed: {error}");
        }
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
                        if let Err(error) = crate::services::branches::finalize_ready_attempts(
                            &state.db,
                            &state.blobs,
                        ) {
                            eprintln!("[debrix/branches] result reconciliation failed: {error}");
                        }
                        if let Err(error) = crate::services::verification::finalize_ready_attempts(
                            &state.db,
                            &state.blobs,
                            MutationActor {
                                kind: ActorKind::System,
                                label: "Verification evidence ingester".into(),
                            },
                        ) {
                            eprintln!(
                                "[debrix/verification] evidence reconciliation failed: {error}"
                            );
                        }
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
            if let Err(error) = crate::services::verification::finalize_ready_attempts(
                &state.db,
                &state.blobs,
                MutationActor {
                    kind: ActorKind::System,
                    label: "Verification payload ingester".into(),
                },
            ) {
                eprintln!("[debrix/verification] payload reconciliation failed: {error}");
            }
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

    // Once the selected decision has been delivered, this exact trace is the
    // live suffix of a controlled branch. Ordinary replay and Tool Mocker
    // rules must not silently intercept it.
    if let Some(trace_id) = trace_id {
        match crate::services::branches::is_running_live_trace(&state.db, trace_id) {
            Ok(true) => {
                return (StatusCode::OK, Json(ResolveResponse::Passthrough));
            }
            Ok(false) => {}
            Err(error) => {
                eprintln!("[debrix/branches] live suffix lookup failed: {error}");
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(ResolveResponse::Passthrough),
                );
            }
        }
    }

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

fn invalid_control_request(message: impl Into<String>) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(ControlResponse::error("invalid_request", message, false)),
    )
        .into_response()
}

fn control_actor() -> MutationActor {
    MutationActor {
        kind: ActorKind::System,
        label: "Local control channel".into(),
    }
}

fn verification_actor() -> MutationActor {
    MutationActor {
        kind: ActorKind::System,
        label: "Verification SDK".into(),
    }
}

fn verification_service_error(error: FailureServiceError) -> Response {
    let status = match error.code {
        FailureErrorCode::ValidationError => StatusCode::BAD_REQUEST,
        FailureErrorCode::SdkIncompatible => StatusCode::UPGRADE_REQUIRED,
        FailureErrorCode::InternalError => StatusCode::INTERNAL_SERVER_ERROR,
        FailureErrorCode::VerificationControlLost => StatusCode::SERVICE_UNAVAILABLE,
        _ => StatusCode::CONFLICT,
    };
    (status, Json(error)).into_response()
}

async fn bind_verification(
    State(state): State<IngestState>,
    payload: Result<Json<VerificationBindRequest>, JsonRejection>,
) -> Response {
    let request = match payload {
        Ok(Json(request)) => request,
        Err(error) => {
            return verification_service_error(FailureServiceError::validation(
                "body",
                &error.body_text(),
            ));
        }
    };
    match crate::services::verification::bind(&state.db, request, verification_actor()) {
        Ok(receipt) => (StatusCode::OK, Json(receipt)).into_response(),
        Err(error) => verification_service_error(error),
    }
}

async fn check_verification(
    State(state): State<IngestState>,
    payload: Result<Json<VerificationCheckRequest>, JsonRejection>,
) -> Response {
    let request = match payload {
        Ok(Json(request)) => request,
        Err(error) => {
            return verification_service_error(FailureServiceError::validation(
                "body",
                &error.body_text(),
            ));
        }
    };
    match crate::services::verification::check(&state.db, request) {
        Ok(receipt) => (StatusCode::OK, Json(receipt)).into_response(),
        Err(error) => verification_service_error(error),
    }
}

fn operation_kind(value: &str) -> Option<OperationKind> {
    match value {
        "tool" => Some(OperationKind::Tool),
        "mcp" => Some(OperationKind::Mcp),
        "llm" => Some(OperationKind::Llm),
        _ => None,
    }
}

fn match_input(request: &ControlRequest) -> MatchBranchBoundaryInput {
    MatchBranchBoundaryInput {
        trace_id: request.trace_id.clone(),
        sequence_index: request.sequence_index as i64,
        operation_kind: operation_kind(&request.operation.kind)
            .expect("validated control operation kind"),
        operation_name: request.operation.name.clone(),
        operation_server: request.operation.server.clone(),
        agent_scope: request.operation.agent_scope.clone(),
    }
}

fn canonical_probe_request(request: &ControlRequest) -> Result<serde_json::Value, String> {
    let mut request = request.clone();
    request.attempt_id = None;
    serde_json::to_value(request).map_err(|error| error.to_string())
}

fn failure_code(code: FailureErrorCode) -> String {
    serde_json::to_value(code)
        .ok()
        .and_then(|value| value.as_str().map(str::to_ascii_lowercase))
        .unwrap_or_else(|| "internal_error".into())
}

fn control_service_error(error: FailureServiceError) -> Response {
    let status = match error.code {
        FailureErrorCode::ValidationError | FailureErrorCode::InvalidEdit => {
            StatusCode::BAD_REQUEST
        }
        FailureErrorCode::ControlConflict
        | FailureErrorCode::ExecutionMismatch
        | FailureErrorCode::SdkIncompatible
        | FailureErrorCode::ControlLost
        | FailureErrorCode::InvalidTransition => StatusCode::CONFLICT,
        FailureErrorCode::BranchNotFound
        | FailureErrorCode::FailureNotFound
        | FailureErrorCode::ParentNotComplete
        | FailureErrorCode::InvalidParent => StatusCode::NOT_FOUND,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    };
    (
        status,
        Json(ControlResponse::error(
            failure_code(error.code),
            error.message,
            false,
        )),
    )
        .into_response()
}

async fn probe_control(
    State(state): State<IngestState>,
    payload: Result<Json<ControlRequest>, JsonRejection>,
) -> Response {
    let request = match payload {
        Ok(Json(request)) => request,
        Err(error) => return invalid_control_request(error.body_text()),
    };
    if let Err(error) = request.validate_probe() {
        return invalid_control_request(error);
    }
    let matched = match crate::services::branches::match_boundary(
        &state.db,
        match_input(&request),
        control_actor(),
    ) {
        Ok(Some(matched)) => matched,
        Ok(None) => {
            return (StatusCode::OK, Json(ControlResponse::unmanaged())).into_response();
        }
        Err(error) => return control_service_error(error),
    };
    let required_capability = matched.rule.boundary_kind.as_str();
    if !request
        .capabilities
        .iter()
        .any(|capability| capability == required_capability)
    {
        if matched.attempt.status == BranchAttemptStatus::RunningLive {
            return (StatusCode::OK, Json(ControlResponse::unmanaged())).into_response();
        }
        let _ = crate::services::branches::transition_attempt(
            &state.db,
            TransitionBranchAttemptInput {
                attempt_id: matched.attempt.id.clone(),
                expected_version: matched.attempt.version,
                next_status: BranchAttemptStatus::Failed,
                bound_trace_id: None,
                failure_code: Some("sdk_incompatible".into()),
                failure_message: Some(format!(
                    "SDK does not advertise {required_capability} control"
                )),
            },
            control_actor(),
        );
        return (
            StatusCode::CONFLICT,
            Json(ControlResponse::error(
                "sdk_incompatible",
                format!("SDK does not advertise {required_capability} control"),
                false,
            )),
        )
            .into_response();
    }
    if let Err(error) = crate::services::branches::validate_runtime_input_contract(
        &matched.rule,
        &request.input,
        request.input_descriptor.as_ref(),
    ) {
        let _ = crate::services::branches::transition_attempt(
            &state.db,
            TransitionBranchAttemptInput {
                attempt_id: matched.attempt.id.clone(),
                expected_version: matched.attempt.version,
                next_status: BranchAttemptStatus::Failed,
                bound_trace_id: None,
                failure_code: Some("sdk_incompatible".into()),
                failure_message: Some(error.message.clone()),
            },
            control_actor(),
        );
        return control_service_error(error);
    }
    let canonical = match canonical_probe_request(&request) {
        Ok(value) => value,
        Err(error) => return invalid_control_request(error),
    };
    let expires_at = (chrono::Utc::now() + chrono::Duration::seconds(10))
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let claim = match crate::services::branches::reserve_claim(
        &state.db,
        ReserveControlClaimInput {
            attempt_id: matched.attempt.id,
            request_id: request.request_id,
            canonical_request: canonical,
            expires_at,
        },
        control_actor(),
    ) {
        Ok(claim) => claim,
        Err(error) if error.code == FailureErrorCode::ControlConflict => {
            return (StatusCode::OK, Json(ControlResponse::unmanaged())).into_response();
        }
        Err(error) => return control_service_error(error),
    };
    (
        StatusCode::OK,
        Json(ControlResponse::claim(
            claim.id.as_str(),
            claim.claim_token,
            claim.attempt_id.as_str(),
            claim.expires_at,
        )),
    )
        .into_response()
}

fn decision_response(
    state: &IngestState,
    occurrence: crate::branches::BreakpointOccurrence,
) -> Response {
    let attempt = match crate::services::branches::get_attempt(&state.db, &occurrence.attempt_id) {
        Ok(Some(attempt)) => attempt,
        Ok(None) => {
            return (
                StatusCode::CONFLICT,
                Json(ControlResponse::error(
                    "control_lost",
                    "controlled attempt no longer exists",
                    false,
                )),
            )
                .into_response();
        }
        Err(error) => return control_service_error(error),
    };
    let decision = match crate::services::branches::get_decision(&state.db, &occurrence.id) {
        Ok(Some(decision)) => decision,
        Ok(None) => {
            return (
                StatusCode::OK,
                Json(ControlResponse::waiting(
                    attempt.id.as_str(),
                    attempt.branch_id.as_str(),
                    occurrence.id.as_str(),
                    250,
                )),
            )
                .into_response();
        }
        Err(error) => return control_service_error(error),
    };
    let boundary_role =
        match crate::services::branches::get_boundary_rule(&state.db, &occurrence.boundary_rule_id)
        {
            Ok(Some(rule)) => rule.role,
            Ok(None) => {
                return invalid_control_request("controlled boundary rule no longer exists");
            }
            Err(error) => return control_service_error(error),
        };
    if let Err(error) = crate::services::branches::acknowledge_delivery(
        &state.db,
        AcknowledgeDecisionInput {
            occurrence_id: occurrence.id.clone(),
            decision_id: decision.id.clone(),
        },
        control_actor(),
    ) {
        return control_service_error(error);
    }
    match decision.kind {
        DecisionKind::Cancel => {
            let reason = decision
                .payload
                .get("reason")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("cancelled_by_controller");
            (
                StatusCode::OK,
                Json(ControlResponse::cancel(
                    attempt.id.as_str(),
                    attempt.branch_id.as_str(),
                    occurrence.id.as_str(),
                    reason,
                )),
            )
                .into_response()
        }
        DecisionKind::Return => {
            let mut output = decision.payload;
            let Some(object) = output.as_object_mut() else {
                return invalid_control_request("stored return decision is not an envelope");
            };
            object.insert(
                "provenance".into(),
                serde_json::Value::String(
                    decision
                        .provenance
                        .map(Provenance::as_str)
                        .unwrap_or("recorded")
                        .into(),
                ),
            );
            (
                StatusCode::OK,
                Json(ControlResponse::returning(
                    attempt.id.as_str(),
                    attempt.branch_id.as_str(),
                    occurrence.id.as_str(),
                    decision.id.as_str(),
                    boundary_role == BoundaryRole::Selected,
                    output,
                )),
            )
                .into_response()
        }
        DecisionKind::Invoke => (
            StatusCode::OK,
            Json(ControlResponse::invoking(
                attempt.id.as_str(),
                attempt.branch_id.as_str(),
                occurrence.id.as_str(),
                decision.id.as_str(),
                serde_json::json!({
                    "provenance": decision
                        .provenance
                        .map(Provenance::as_str)
                        .unwrap_or("recorded"),
                    "value": decision.payload,
                }),
            )),
        )
            .into_response(),
    }
}

async fn resolve_control(
    State(state): State<IngestState>,
    payload: Result<Json<ManagedControlRequest>, JsonRejection>,
) -> Response {
    let request = match payload {
        Ok(Json(request)) => request,
        Err(error) => return invalid_control_request(error.body_text()),
    };
    if let Err(error) = request.validate() {
        return invalid_control_request(error);
    }
    let attempt_id =
        match BranchAttemptId::parse(request.request.attempt_id.clone().unwrap_or_default()) {
            Ok(attempt_id) => attempt_id,
            Err(error) => return control_service_error(error),
        };
    let claim_id = match ControlClaimId::parse(request.claim_id.clone()) {
        Ok(claim_id) => claim_id,
        Err(error) => return control_service_error(error),
    };
    let canonical = match canonical_probe_request(&request.request) {
        Ok(value) => value,
        Err(error) => return invalid_control_request(error),
    };
    let occurrence = match crate::services::branches::get_occurrence_for_request(
        &state.db,
        &attempt_id,
        &request.request.request_id,
    ) {
        Ok(Some(occurrence)) => occurrence,
        Ok(None) => {
            let matched = match crate::services::branches::match_boundary(
                &state.db,
                match_input(&request.request),
                control_actor(),
            ) {
                Ok(Some(matched)) if matched.attempt.id == attempt_id => matched,
                Ok(Some(_)) | Ok(None) => {
                    return (
                        StatusCode::CONFLICT,
                        Json(ControlResponse::error(
                            "no_claim",
                            "claim no longer matches the active controlled boundary",
                            false,
                        )),
                    )
                        .into_response();
                }
                Err(error) => return control_service_error(error),
            };
            match crate::services::branches::register_occurrence(
                &state.db,
                RegisterOccurrenceInput {
                    claim_id,
                    claim_token: request.claim_token,
                    attempt_id: attempt_id.clone(),
                    boundary_rule_id: matched.rule.id,
                    request_id: request.request.request_id.clone(),
                    canonical_request: canonical,
                    trace_id: request.request.trace_id,
                    runtime_span_id: request.request.runtime_span_id,
                    parent_runtime_span_id: request.request.parent_runtime_span_id,
                    sequence_index: request.request.sequence_index as i64,
                    current_value: request.request.input,
                },
                control_actor(),
            ) {
                Ok(occurrence) => occurrence,
                Err(error) => return control_service_error(error),
            }
        }
        Err(error) => return control_service_error(error),
    };
    let rule =
        match crate::services::branches::get_boundary_rule(&state.db, &occurrence.boundary_rule_id)
        {
            Ok(Some(rule)) => rule,
            Ok(None) => {
                return invalid_control_request("controlled boundary rule no longer exists");
            }
            Err(error) => return control_service_error(error),
        };
    let running_live = crate::services::branches::get_attempt(&state.db, &occurrence.attempt_id)
        .ok()
        .flatten()
        .is_some_and(|attempt| attempt.status == BranchAttemptStatus::RunningLive);
    if rule.role == BoundaryRole::Frozen && !running_live {
        match crate::services::branches::get_decision(&state.db, &occurrence.id) {
            Ok(None) => {
                if let Err(error) = crate::services::branches::submit_decision(
                    &state.db,
                    SubmitDecisionInput {
                        occurrence_id: occurrence.id.clone(),
                        kind: DecisionKind::Return,
                        provenance: Some(Provenance::Recorded),
                        payload: occurrence.recorded_value.clone(),
                    },
                    control_actor(),
                ) {
                    return control_service_error(error);
                }
            }
            Ok(Some(_)) => {}
            Err(error) => return control_service_error(error),
        }
    }
    decision_response(&state, occurrence)
}

async fn abandon_control(
    State(state): State<IngestState>,
    payload: Result<Json<ManagedControlRequest>, JsonRejection>,
) -> Response {
    let request = match payload {
        Ok(Json(request)) => request,
        Err(error) => return invalid_control_request(error.body_text()),
    };
    if let Err(error) = request.validate() {
        return invalid_control_request(error);
    }
    let attempt_id = match BranchAttemptId::parse(
        request
            .request
            .attempt_id
            .clone()
            .expect("managed request validation requires attempt_id"),
    ) {
        Ok(value) => value,
        Err(error) => return invalid_control_request(error.to_string()),
    };
    let claim_id = match ControlClaimId::parse(request.claim_id) {
        Ok(value) => value,
        Err(error) => return invalid_control_request(error.to_string()),
    };
    let reason = request.reason.unwrap_or_else(|| "control_lost".into());
    match crate::services::branches::abandon_claim(
        &state.db,
        AbandonControlClaimInput {
            claim_id,
            claim_token: request.claim_token,
            attempt_id: attempt_id.clone(),
            request_id: request.request.request_id,
            reason: reason.clone(),
        },
        control_actor(),
    ) {
        Ok(_) => (
            StatusCode::OK,
            Json(ControlResponse::abandoned(attempt_id.as_str(), reason)),
        )
            .into_response(),
        Err(error) => control_service_error(error),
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
        .route("/v1/control/probe", post(probe_control))
        .route("/v1/control/resolve", post(resolve_control))
        .route("/v1/control/abandon", post(abandon_control))
        .route(
            "/v1/verification/bind",
            post(bind_verification).layer(DefaultBodyLimit::max(VERIFICATION_BODY_LIMIT)),
        )
        .route(
            "/v1/verification/check",
            post(check_verification).layer(DefaultBodyLimit::max(VERIFICATION_BODY_LIMIT)),
        )
        .with_state(state)
}

/// Bind and serve OTLP/HTTP until the future is dropped / process exits.
pub async fn serve(addr: SocketAddr, state: IngestState) -> Result<(), std::io::Error> {
    let listener = TcpListener::bind(addr).await?;
    println!(
        "[debrix/otlp] listening on http://{addr}/v1/traces, /v1/payloads, \
         /mocks/resolve, /v1/control/*, /v1/verification/*"
    );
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
                    "[debrix/otlp] listening on http://{addr}/v1/traces, \
                     /v1/payloads, /mocks/resolve, /v1/control/*"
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
    use http_body_util::BodyExt;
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

    fn sample_control_request() -> serde_json::Value {
        serde_json::json!({
            "protocol_version": 1,
            "request_id": "control_request_123",
            "attempt_id": null,
            "trace_id": "0123456789abcdef0123456789abcdef",
            "runtime_span_id": "0123456789abcdef",
            "parent_runtime_span_id": null,
            "sequence_index": 0,
            "operation": {
                "kind": "tool",
                "name": "lookup",
                "server": null,
                "agent_scope": "planner"
            },
            "input": {"query": "current"},
            "input_descriptor": {
                "schemaVersion": 1,
                "operationKind": "tool",
                "jsonKind": "object",
                "parameters": [{
                    "name":"query",
                    "kind":"positional_or_keyword",
                    "required":true,
                    "hasDefault":false,
                    "editable":true,
                    "jsonKind":"string",
                    "pythonType":"builtins.str"
                }]
            },
            "capabilities": ["input", "result", "error"],
            "sdk": {
                "name": "debrix-python",
                "version": "0.1.0a4",
                "execution_model": "sync"
            }
        })
    }

    fn sample_llm_control_request() -> serde_json::Value {
        serde_json::json!({
            "protocol_version": 1,
            "request_id": "control_request_llm_123",
            "attempt_id": null,
            "trace_id": "0123456789abcdef0123456789abcdef",
            "runtime_span_id": "0123456789abcdee",
            "parent_runtime_span_id": null,
            "sequence_index": 0,
            "operation": {
                "kind": "llm",
                "name": "complete",
                "server": null,
                "agent_scope": "planner"
            },
            "input": {
                "messages": [
                    {"role":"developer","content":"Use tools","metadata":{"priority":2}},
                    {
                        "role":"assistant",
                        "content":"",
                        "tool_calls":[{"id":"call_1","arguments":{"limit":2}}]
                    }
                ]
            },
            "input_descriptor": {
                "schemaVersion": 1,
                "operationKind": "llm",
                "jsonKind": "object",
                "parameters": [{
                    "name":"messages",
                    "kind":"sequence",
                    "jsonKind":"array",
                    "pythonType":"builtins.list"
                }]
            },
            "capabilities": ["messages", "model_output"],
            "sdk": {
                "name": "debrix-python",
                "version": "0.1.0a4",
                "execution_model": "sync"
            }
        })
    }

    fn seed_control_branch(
        db: &Db,
        rules: Vec<crate::branches::CreateBoundaryRuleInput>,
    ) -> crate::branches::BranchAttempt {
        let failure_id = db.seed_branch_failure_for_control_test();
        let branch = db
            .create_branch_record(
                crate::branches::CreateBranchInput {
                    failure_id,
                    parent_branch_id: None,
                    title: "Control branch".into(),
                    hypothesis: "A controlled result changes the suffix".into(),
                    change_summary: None,
                    constants: serde_json::json!({}),
                    boundary_rules: rules,
                },
                control_actor(),
            )
            .unwrap();
        db.arm_branch_record(
            crate::branches::ArmBranchInput {
                branch_id: branch.id,
            },
            control_actor(),
        )
        .unwrap()
    }

    fn result_rule(
        role: BoundaryRole,
        name: &str,
        sequence_index: i64,
    ) -> crate::branches::CreateBoundaryRuleInput {
        crate::branches::CreateBoundaryRuleInput {
            role,
            boundary_kind: crate::branches::BoundaryKind::Result,
            operation_kind: OperationKind::Tool,
            operation_name: name.into(),
            operation_server: None,
            agent_scope: Some("planner".into()),
            sequence_index,
            baseline_span_id: format!("{:016x}", sequence_index + 1),
            baseline_event_id: None,
            recorded_value: serde_json::json!({
                "kind":"result",
                "value":{"sequence":sequence_index}
            }),
            descriptor: serde_json::json!({
                "schemaVersion":1,
                "envelopeKind":"result",
                "jsonKind":"object",
                "allowKindChange":false
            }),
        }
    }

    fn input_rule(name: &str, sequence_index: i64) -> crate::branches::CreateBoundaryRuleInput {
        crate::branches::CreateBoundaryRuleInput {
            role: BoundaryRole::Selected,
            boundary_kind: crate::branches::BoundaryKind::Input,
            operation_kind: OperationKind::Tool,
            operation_name: name.into(),
            operation_server: None,
            agent_scope: Some("planner".into()),
            sequence_index,
            baseline_span_id: format!("{:016x}", sequence_index + 1),
            baseline_event_id: None,
            recorded_value: serde_json::json!({"query":"current"}),
            descriptor: serde_json::json!({
                "schemaVersion":1,
                "operationKind":"tool",
                "jsonKind":"object",
                "parameters":[{
                    "name":"query",
                    "kind":"positional_or_keyword",
                    "required":true,
                    "hasDefault":false,
                    "editable":true,
                    "jsonKind":"string",
                    "pythonType":"builtins.str"
                }]
            }),
        }
    }

    fn llm_rule(
        boundary_kind: crate::branches::BoundaryKind,
    ) -> crate::branches::CreateBoundaryRuleInput {
        let recorded_value = match boundary_kind {
            crate::branches::BoundaryKind::Messages => serde_json::json!({
                "messages": [
                    {"role":"developer","content":"Use tools","metadata":{"priority":2}},
                    {
                        "role":"assistant",
                        "content":"",
                        "tool_calls":[{"id":"call_1","arguments":{"limit":2}}]
                    }
                ]
            }),
            crate::branches::BoundaryKind::ModelOutput => serde_json::json!({
                "kind":"result",
                "value":{
                    "content":"recorded",
                    "model":"provider",
                    "usage":{"input_tokens":2,"output_tokens":3}
                }
            }),
            _ => unreachable!("LLM test rules only cover messages and model output"),
        };
        let descriptor = match boundary_kind {
            crate::branches::BoundaryKind::Messages => serde_json::json!({
                "schemaVersion":1,
                "operationKind":"llm",
                "jsonKind":"object",
                "parameters":[{
                    "name":"messages",
                    "kind":"sequence",
                    "jsonKind":"array",
                    "pythonType":"builtins.list"
                }]
            }),
            crate::branches::BoundaryKind::ModelOutput => serde_json::json!({
                "schemaVersion":1,
                "envelopeKind":"result",
                "jsonKind":"object",
                "shapePolicy":"recorded_recursive"
            }),
            _ => unreachable!("LLM test rules only cover messages and model output"),
        };
        crate::branches::CreateBoundaryRuleInput {
            role: BoundaryRole::Selected,
            boundary_kind,
            operation_kind: OperationKind::Llm,
            operation_name: "complete".into(),
            operation_server: None,
            agent_scope: Some("planner".into()),
            sequence_index: 0,
            baseline_span_id: "0000000000000001".into(),
            baseline_event_id: None,
            recorded_value,
            descriptor,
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

    #[tokio::test]
    async fn control_probe_is_versioned_and_dormant() {
        let state = IngestState::new_for_tests(Db::open_in_memory().unwrap());
        let response = router(state)
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/control/probe")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::to_vec(&sample_control_request()).unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            body,
            serde_json::json!({
                "protocol_version": 1,
                "action": "unmanaged"
            })
        );
    }

    #[tokio::test]
    async fn control_routes_reject_invalid_or_unclaimed_requests_structurally() {
        let state = IngestState::new_for_tests(Db::open_in_memory().unwrap());
        let invalid = router(state.clone())
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/control/probe")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(br#"{"protocol_version":2}"#.as_slice()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
        let invalid_bytes = invalid.into_body().collect().await.unwrap().to_bytes();
        let invalid_body: serde_json::Value = serde_json::from_slice(&invalid_bytes).unwrap();
        assert_eq!(invalid_body["protocol_version"], 1);
        assert_eq!(invalid_body["action"], "error");
        assert_eq!(invalid_body["error"]["code"], "invalid_request");

        let mut managed = sample_control_request();
        managed["attempt_id"] =
            serde_json::Value::String("branch_attempt_00000000000000000000000000".into());
        managed["claim_id"] = serde_json::Value::String("claim_00000000000000000000000000".into());
        managed["claim_token"] = serde_json::Value::String("opaque-token".into());
        let unclaimed = router(state)
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/control/resolve")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&managed).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(unclaimed.status(), StatusCode::CONFLICT);
        let unclaimed_bytes = unclaimed.into_body().collect().await.unwrap().to_bytes();
        let unclaimed_body: serde_json::Value = serde_json::from_slice(&unclaimed_bytes).unwrap();
        assert_eq!(unclaimed_body["action"], "error");
        assert_eq!(unclaimed_body["error"]["code"], "no_claim");
        assert_eq!(unclaimed_body["error"]["retryable"], false);
    }

    #[tokio::test]
    async fn control_http_claim_wait_decide_and_retry_is_durable() {
        let db = Db::open_in_memory().unwrap();
        seed_control_branch(&db, vec![result_rule(BoundaryRole::Selected, "lookup", 0)]);
        let state = IngestState::new_for_tests(db.clone());
        let app = router(state.clone());
        let probe_body = sample_control_request();
        let probe = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/control/probe")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&probe_body).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(probe.status(), StatusCode::OK);
        let claim: serde_json::Value =
            serde_json::from_slice(&probe.into_body().collect().await.unwrap().to_bytes()).unwrap();
        assert_eq!(claim["action"], "claim");

        let mut managed = probe_body;
        managed["attempt_id"] = claim["attempt_id"].clone();
        managed["claim_id"] = claim["claim_id"].clone();
        managed["claim_token"] = claim["claim_token"].clone();
        let wait = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/control/resolve")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&managed).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(wait.status(), StatusCode::OK);
        let waiting: serde_json::Value =
            serde_json::from_slice(&wait.into_body().collect().await.unwrap().to_bytes()).unwrap();
        assert_eq!(waiting["action"], "waiting");
        let occurrence_id =
            crate::branches::OccurrenceId::parse(waiting["occurrence_id"].as_str().unwrap())
                .unwrap();
        db.submit_branch_decision(
            SubmitDecisionInput {
                occurrence_id,
                kind: DecisionKind::Return,
                provenance: Some(Provenance::Edited),
                payload: serde_json::json!({
                    "kind":"result",
                    "value":{"sequence":42}
                }),
            },
            crate::failures::MutationActor {
                kind: ActorKind::DesktopUser,
                label: "Desktop user".into(),
            },
        )
        .unwrap();

        let returned = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/control/resolve")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&managed).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(returned.status(), StatusCode::OK);
        let returned: serde_json::Value =
            serde_json::from_slice(&returned.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(returned["action"], "return");
        assert_eq!(returned["live_suffix"], true);
        assert_eq!(returned["output"]["provenance"], "edited");
        assert_eq!(returned["output"]["value"]["sequence"], 42);
        let attempt_id = BranchAttemptId::parse(claim["attempt_id"].as_str().unwrap()).unwrap();
        let attempt = db.read_branch_attempt(&attempt_id).unwrap().unwrap();
        assert_eq!(attempt.status, BranchAttemptStatus::RunningLive);
        assert_eq!(attempt.prefix_cursor, 1);

        db.upsert_mock_rule(crate::db::MockRuleUpsert {
            id: None,
            kind: "tool".into(),
            name: "lookup".into(),
            server: None,
            enabled: Some(true),
            match_args_json: None,
            mode: "fixed".into(),
            delay_ms: None,
            result_json: Some(r#""must-not-run""#.into()),
            error_kind: None,
            error_message: None,
        })
        .unwrap();
        let downstream = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mocks/resolve")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::to_vec(&serde_json::json!({
                            "kind":"tool",
                            "name":"lookup",
                            "arguments":{},
                            "trace_id":"0123456789abcdef0123456789abcdef"
                        }))
                        .unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        let downstream: serde_json::Value =
            serde_json::from_slice(&downstream.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(downstream["action"], "passthrough");

        let result_trace = ExportTraceServiceRequest {
            resource_spans: vec![ResourceSpans {
                scope_spans: vec![ScopeSpans {
                    spans: vec![Span {
                        trace_id: hex::decode("0123456789abcdef0123456789abcdef").unwrap(),
                        span_id: hex::decode("1111111111111111").unwrap(),
                        name: "planner".into(),
                        start_time_unix_nano: 10,
                        end_time_unix_nano: 20,
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }],
        };
        let ingested = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/traces")
                    .header(header::CONTENT_TYPE, "application/x-protobuf")
                    .body(Body::from(result_trace.encode_to_vec()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ingested.status(), StatusCode::OK);
        wait_spans(&state, 1).await;
        for _ in 0..100 {
            if db
                .read_branch_attempt(&attempt_id)
                .unwrap()
                .is_some_and(|attempt| attempt.status == BranchAttemptStatus::Completed)
            {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        let completed = db.read_branch_attempt(&attempt_id).unwrap().unwrap();
        assert_eq!(completed.status, BranchAttemptStatus::Completed);
        let snapshot_id = completed.result_snapshot_id.unwrap();
        assert!(db
            .read_branch_execution_snapshot(&snapshot_id)
            .unwrap()
            .is_some());
    }

    #[tokio::test]
    async fn input_decision_is_delivered_as_invoke_and_runs_live() {
        let db = Db::open_in_memory().unwrap();
        seed_control_branch(&db, vec![input_rule("lookup", 0)]);
        let state = IngestState::new_for_tests(db.clone());
        let app = router(state);
        let probe_body = sample_control_request();
        let probe = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/control/probe")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&probe_body).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let claim: serde_json::Value =
            serde_json::from_slice(&probe.into_body().collect().await.unwrap().to_bytes()).unwrap();
        assert_eq!(claim["action"], "claim");

        let mut managed = probe_body;
        managed["attempt_id"] = claim["attempt_id"].clone();
        managed["claim_id"] = claim["claim_id"].clone();
        managed["claim_token"] = claim["claim_token"].clone();
        let wait = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/control/resolve")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&managed).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let waiting: serde_json::Value =
            serde_json::from_slice(&wait.into_body().collect().await.unwrap().to_bytes()).unwrap();
        let occurrence_id =
            crate::branches::OccurrenceId::parse(waiting["occurrence_id"].as_str().unwrap())
                .unwrap();
        db.submit_branch_decision(
            SubmitDecisionInput {
                occurrence_id,
                kind: DecisionKind::Invoke,
                provenance: Some(Provenance::Edited),
                payload: serde_json::json!({"query":"edited"}),
            },
            control_actor(),
        )
        .unwrap();

        let invoked = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/control/resolve")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&managed).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(invoked.status(), StatusCode::OK);
        let invoked: serde_json::Value =
            serde_json::from_slice(&invoked.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(invoked["action"], "invoke");
        assert_eq!(invoked["input"]["provenance"], "edited");
        assert_eq!(
            invoked["input"]["value"],
            serde_json::json!({"query":"edited"})
        );
        assert_eq!(invoked["capture_live_result"], true);
        let attempt_id = BranchAttemptId::parse(claim["attempt_id"].as_str().unwrap()).unwrap();
        assert_eq!(
            db.read_branch_attempt(&attempt_id).unwrap().unwrap().status,
            BranchAttemptStatus::RunningLive
        );
    }

    #[tokio::test]
    async fn llm_message_decision_is_delivered_as_invoke_with_complete_shape() {
        let db = Db::open_in_memory().unwrap();
        seed_control_branch(&db, vec![llm_rule(crate::branches::BoundaryKind::Messages)]);
        let app = router(IngestState::new_for_tests(db.clone()));
        let probe_body = sample_llm_control_request();
        let probe = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/control/probe")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&probe_body).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(probe.status(), StatusCode::OK);
        let claim: serde_json::Value =
            serde_json::from_slice(&probe.into_body().collect().await.unwrap().to_bytes()).unwrap();
        assert_eq!(claim["action"], "claim");

        let mut managed = probe_body;
        managed["attempt_id"] = claim["attempt_id"].clone();
        managed["claim_id"] = claim["claim_id"].clone();
        managed["claim_token"] = claim["claim_token"].clone();
        let wait = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/control/resolve")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&managed).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let waiting: serde_json::Value =
            serde_json::from_slice(&wait.into_body().collect().await.unwrap().to_bytes()).unwrap();
        let occurrence_id =
            crate::branches::OccurrenceId::parse(waiting["occurrence_id"].as_str().unwrap())
                .unwrap();
        db.submit_branch_decision(
            SubmitDecisionInput {
                occurrence_id,
                kind: DecisionKind::Invoke,
                provenance: Some(Provenance::Edited),
                payload: serde_json::json!({
                    "messages": [
                        {
                            "role":"developer",
                            "content":"Use approved tools",
                            "metadata":{"priority":3}
                        },
                        {
                            "role":"assistant",
                            "content":"Calling lookup",
                            "tool_calls":[{"id":"call_2","arguments":{"limit":3}}]
                        }
                    ]
                }),
            },
            control_actor(),
        )
        .unwrap();

        let invoked = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/control/resolve")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&managed).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(invoked.status(), StatusCode::OK);
        let invoked: serde_json::Value =
            serde_json::from_slice(&invoked.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(invoked["action"], "invoke");
        assert_eq!(invoked["input"]["provenance"], "edited");
        assert_eq!(
            invoked["input"]["value"]["messages"][0]["metadata"]["priority"],
            3
        );
        assert_eq!(
            invoked["input"]["value"]["messages"][1]["tool_calls"][0]["arguments"]["limit"],
            3
        );
        assert_eq!(invoked["capture_live_result"], true);
    }

    #[tokio::test]
    async fn llm_model_output_decision_returns_complete_response_without_provider_work() {
        let db = Db::open_in_memory().unwrap();
        let attempt = seed_control_branch(
            &db,
            vec![llm_rule(crate::branches::BoundaryKind::ModelOutput)],
        );
        let app = router(IngestState::new_for_tests(db.clone()));
        let probe_body = sample_llm_control_request();
        let probe = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/control/probe")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&probe_body).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(probe.status(), StatusCode::OK);
        let claim: serde_json::Value =
            serde_json::from_slice(&probe.into_body().collect().await.unwrap().to_bytes()).unwrap();
        assert_eq!(claim["action"], "claim");

        let mut managed = probe_body;
        managed["attempt_id"] = claim["attempt_id"].clone();
        managed["claim_id"] = claim["claim_id"].clone();
        managed["claim_token"] = claim["claim_token"].clone();
        let wait = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/control/resolve")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&managed).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let waiting: serde_json::Value =
            serde_json::from_slice(&wait.into_body().collect().await.unwrap().to_bytes()).unwrap();
        let occurrence_id =
            crate::branches::OccurrenceId::parse(waiting["occurrence_id"].as_str().unwrap())
                .unwrap();
        let occurrence = db
            .read_latest_control_occurrence(&attempt.id)
            .unwrap()
            .unwrap();
        assert_eq!(occurrence.current_value["kind"], "result");
        assert_eq!(occurrence.current_value["value"]["content"], "recorded");
        db.submit_branch_decision(
            SubmitDecisionInput {
                occurrence_id,
                kind: DecisionKind::Return,
                provenance: Some(Provenance::Edited),
                payload: serde_json::json!({
                    "kind":"result",
                    "value":{
                        "content":"edited answer",
                        "model":"provider",
                        "usage":{"input_tokens":2,"output_tokens":4}
                    }
                }),
            },
            control_actor(),
        )
        .unwrap();

        let returned = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/control/resolve")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&managed).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(returned.status(), StatusCode::OK);
        let returned: serde_json::Value =
            serde_json::from_slice(&returned.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(returned["action"], "return");
        assert_eq!(returned["output"]["provenance"], "edited");
        assert_eq!(returned["output"]["value"]["content"], "edited answer");
        assert_eq!(returned["output"]["value"]["usage"]["output_tokens"], 4);
        assert_eq!(returned["live_suffix"], true);
    }

    #[tokio::test]
    async fn input_descriptor_mismatch_fails_before_claiming_the_runtime() {
        let db = Db::open_in_memory().unwrap();
        let attempt = seed_control_branch(&db, vec![input_rule("lookup", 0)]);
        let state = IngestState::new_for_tests(db.clone());
        let mut request = sample_control_request();
        request["input_descriptor"]["parameters"] = serde_json::json!([
            {
                "name":"different",
                "kind":"positional_or_keyword",
                "required":true,
                "hasDefault":false,
                "editable":true,
                "jsonKind":"string",
                "pythonType":"builtins.str"
            }
        ]);
        let response = router(state)
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/control/probe")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&request).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);
        let body: serde_json::Value =
            serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(body["action"], "error");
        assert_eq!(body["error"]["code"], "sdk_incompatible");
        assert_eq!(
            db.read_branch_attempt(&attempt.id).unwrap().unwrap().status,
            BranchAttemptStatus::Failed
        );
    }

    #[tokio::test]
    async fn control_abandon_authenticates_claim_and_fails_attempt_closed() {
        let db = Db::open_in_memory().unwrap();
        seed_control_branch(&db, vec![result_rule(BoundaryRole::Selected, "lookup", 0)]);
        let app = router(IngestState::new_for_tests(db.clone()));
        let probe_body = sample_control_request();
        let probe = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/control/probe")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&probe_body).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let claim: serde_json::Value =
            serde_json::from_slice(&probe.into_body().collect().await.unwrap().to_bytes()).unwrap();
        let mut managed = probe_body;
        managed["attempt_id"] = claim["attempt_id"].clone();
        managed["claim_id"] = claim["claim_id"].clone();
        managed["claim_token"] = claim["claim_token"].clone();
        managed["reason"] = serde_json::Value::String("terminal_expiry".into());

        let abandoned = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/control/abandon")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&managed).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(abandoned.status(), StatusCode::OK);
        let abandoned: serde_json::Value =
            serde_json::from_slice(&abandoned.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(abandoned["action"], "abandoned");
        assert_eq!(abandoned["reason"], "terminal_expiry");

        let attempt_id = BranchAttemptId::parse(claim["attempt_id"].as_str().unwrap()).unwrap();
        let attempt = db.read_branch_attempt(&attempt_id).unwrap().unwrap();
        assert_eq!(attempt.status, BranchAttemptStatus::Failed);
        assert_eq!(attempt.failure_code.as_deref(), Some("control_lost"));

        let retry = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/control/abandon")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&managed).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(retry.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn frozen_prefix_is_auto_recorded_before_selected_wait() {
        let db = Db::open_in_memory().unwrap();
        seed_control_branch(
            &db,
            vec![
                result_rule(BoundaryRole::Frozen, "lookup", 0),
                result_rule(BoundaryRole::Selected, "finish", 1),
            ],
        );
        let state = IngestState::new_for_tests(db.clone());
        let app = router(state);
        let probe_body = sample_control_request();
        let probe = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/control/probe")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&probe_body).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let claim: serde_json::Value =
            serde_json::from_slice(&probe.into_body().collect().await.unwrap().to_bytes()).unwrap();
        let mut managed = probe_body;
        managed["attempt_id"] = claim["attempt_id"].clone();
        managed["claim_id"] = claim["claim_id"].clone();
        managed["claim_token"] = claim["claim_token"].clone();
        let replayed = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/control/resolve")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&managed).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let replayed: serde_json::Value =
            serde_json::from_slice(&replayed.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(replayed["action"], "return");
        assert_eq!(replayed["live_suffix"], false);
        assert_eq!(replayed["output"]["provenance"], "recorded");
        assert_eq!(replayed["output"]["value"]["sequence"], 0);
        let attempt_id = BranchAttemptId::parse(claim["attempt_id"].as_str().unwrap()).unwrap();
        let attempt = db.read_branch_attempt(&attempt_id).unwrap().unwrap();
        assert_eq!(attempt.status, BranchAttemptStatus::Replaying);
        assert_eq!(attempt.prefix_cursor, 1);
    }

    #[tokio::test]
    async fn verification_http_binds_and_checks_closed_wire_contract() {
        let db = Db::open_in_memory().unwrap();
        let launch = db.seed_verification_http_test();
        let app = router(IngestState::new_for_tests(db.clone()));
        let bind_body = serde_json::json!({
            "protocol_version": 1,
            "request_id": "verification_bind_request_0123456789abcdef",
            "attempt_id": launch.attempt.id.as_str(),
            "run_token": launch.run_token,
            "trace_id": "11111111111111111111111111111111",
            "runtime_span_id": "1111111111111111",
            "sdk": {
                "name": "debrix-python",
                "version": "0.1.0a4",
                "execution_model": "sync"
            }
        });
        let bound = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/verification/bind")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&bind_body).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bound.status(), StatusCode::OK);
        let receipt: serde_json::Value =
            serde_json::from_slice(&bound.into_body().collect().await.unwrap().to_bytes()).unwrap();
        assert_eq!(receipt["mode"], "managed");
        assert_eq!(receipt["purpose"], "fix_verification");
        assert_eq!(receipt["trace_id"], bind_body["trace_id"]);
        assert_eq!(receipt["root_span_id"], bind_body["runtime_span_id"]);

        let checked = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/verification/check")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::to_vec(&serde_json::json!({
                            "protocol_version": 1,
                            "attempt_id": launch.attempt.id.as_str(),
                            "trace_id": bind_body["trace_id"],
                            "runtime_span_id": "2222222222222222",
                            "execution_model": "sync"
                        }))
                        .unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(checked.status(), StatusCode::OK);
        let checked: serde_json::Value =
            serde_json::from_slice(&checked.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(checked["status"], "bound");

        let mut invalid = bind_body;
        invalid["unexpected"] = serde_json::Value::Bool(true);
        let rejected = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/verification/bind")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&invalid).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(rejected.status(), StatusCode::BAD_REQUEST);
        let error: serde_json::Value =
            serde_json::from_slice(&rejected.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(error["code"], "VALIDATION_ERROR");
    }

    #[tokio::test]
    async fn verification_http_rejects_incompatibility_and_token_replay_without_state_drift() {
        let db = Db::open_in_memory().unwrap();
        let launch = db.seed_verification_http_test();
        let app = router(IngestState::new_for_tests(db.clone()));
        let bind_body = serde_json::json!({
            "protocol_version": 1,
            "request_id": "verification_bind_request_fw38000000000001",
            "attempt_id": launch.attempt.id.as_str(),
            "run_token": launch.run_token,
            "trace_id": "11111111111111111111111111111111",
            "runtime_span_id": "1111111111111111",
            "sdk": {
                "name": "debrix-python",
                "version": "0.1.0a4",
                "execution_model": "sync"
            }
        });
        let armed = db
            .get_verification_attempt_record(&launch.attempt.id)
            .unwrap()
            .unwrap();

        let mut incompatible_protocol = bind_body.clone();
        incompatible_protocol["protocol_version"] = serde_json::json!(2);
        let rejected = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/verification/bind")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::to_vec(&incompatible_protocol).unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(rejected.status(), StatusCode::UPGRADE_REQUIRED);
        let error: serde_json::Value =
            serde_json::from_slice(&rejected.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(error["code"], "SDK_INCOMPATIBLE");
        assert_eq!(
            db.get_verification_attempt_record(&launch.attempt.id)
                .unwrap()
                .unwrap(),
            armed
        );

        let mut incompatible_sdk = bind_body.clone();
        incompatible_sdk["sdk"]["name"] = serde_json::json!("another-sdk");
        let rejected = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/verification/bind")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&incompatible_sdk).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(rejected.status(), StatusCode::UPGRADE_REQUIRED);
        let error: serde_json::Value =
            serde_json::from_slice(&rejected.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(error["code"], "SDK_INCOMPATIBLE");
        assert_eq!(
            db.get_verification_attempt_record(&launch.attempt.id)
                .unwrap()
                .unwrap(),
            armed
        );

        let mut wrong_token = bind_body.clone();
        wrong_token["run_token"] = serde_json::Value::String("a".repeat(43));
        let rejected = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/verification/bind")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&wrong_token).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(rejected.status(), StatusCode::CONFLICT);
        let error: serde_json::Value =
            serde_json::from_slice(&rejected.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(error["code"], "VERIFICATION_CONFLICT");
        assert_eq!(error["details"]["reason"], "run_token_invalid");
        assert_eq!(
            db.get_verification_attempt_record(&launch.attempt.id)
                .unwrap()
                .unwrap(),
            armed
        );

        let bound = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/verification/bind")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&bind_body).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bound.status(), StatusCode::OK);
        let after_bind = db
            .get_verification_attempt_record(&launch.attempt.id)
            .unwrap()
            .unwrap();
        assert_eq!(
            after_bind.status,
            crate::verification::VerificationAttemptStatus::Bound
        );
        let public_read = serde_json::to_string(&after_bind).unwrap();
        assert!(!public_read.contains(&launch.run_token));
        assert!(!public_read.contains("runToken"));

        let mut replay = bind_body;
        replay["request_id"] = serde_json::json!("verification_bind_request_fw38000000000002");
        replay["trace_id"] = serde_json::json!("22222222222222222222222222222222");
        replay["runtime_span_id"] = serde_json::json!("2222222222222222");
        let rejected = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/verification/bind")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&replay).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(rejected.status(), StatusCode::CONFLICT);
        let error: serde_json::Value =
            serde_json::from_slice(&rejected.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(error["code"], "VERIFICATION_CONFLICT");
        assert_eq!(error["details"]["reason"], "attempt_already_bound");
        assert_eq!(
            db.get_verification_attempt_record(&launch.attempt.id)
                .unwrap()
                .unwrap(),
            after_bind
        );
    }

    #[test]
    fn count_spans_sums_nested() {
        let req = sample_request(3);
        assert_eq!(count_spans(&req), 3);
    }
}
