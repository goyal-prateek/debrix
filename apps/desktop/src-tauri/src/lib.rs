pub mod app_icon;
pub mod audit;
pub mod auth;
pub mod branches;
pub mod control;
pub mod control_plane;
pub mod crash_reporting;
pub mod data_root;
pub mod db;
mod failure_commands;
pub mod failures;
pub mod health;
pub mod mcp;
pub mod mocks;
pub mod otlp;
pub mod payloads;
pub mod ports;
pub mod recovery;
mod semconv;
pub mod services;
pub mod settings;
pub mod telemetry;
pub mod telemetry_identity;
pub mod updates;
pub mod verification;

use app_icon::AppIconPreference;
use audit::{AuditExportReceipt, FailureAuditExport, FailureAuditReport};
use auth::{
    DesktopAuthError, DesktopAuthSnapshot, DesktopAuthState, DesktopAuthStatus, RequestCodeResponse,
};
use branches::{
    ArmBranchInput, ArmExperimentSessionInput, Branch, BranchAssessment, BranchAttempt,
    BranchBoundaryPreview, BranchComparison, BranchControlView, BranchControllerResult,
    BranchFinding, BranchWorkspaceNode, CancelBranchAttemptInput, CancelExperimentSessionInput,
    CreateBranchFindingInput, CreateControlledBranchInput, CreateExperimentSessionInput,
    DeleteBranchFindingInput, DiscardExperimentSessionInput, ExperimentControlView,
    ExperimentSession, ExperimentSessionList, GetBranchComparisonInput,
    GetBranchWorkspaceNodeInput, GetExperimentControlInput, GetExperimentSessionInput,
    PreviewBranchBoundariesInput, PromoteExperimentSessionInput, PromoteExperimentSessionResult,
    RecordBranchAssessmentInput, ResolveBranchBreakpointInput, UpdateBranchFindingInput,
};
use control_plane::{
    ControlPlaneError, DesktopGateSnapshot, DesktopGateState, GateFetchStatus, UpdatePolicy,
};
use crash_reporting::{
    CaptureCrashEventInput, CrashCaptureDisposition, CrashReporterState, TestCrashDisposition,
};
use db::{
    Db, DiscoveredTool, MemoryConversation, MemorySummary, MockRule, MockRuleUpsert, PayloadMeta,
    ReplaySession, ReplayTapeEntry, SpanDetail, SpanRow, TimelineBucket, TraceListFilter, TraceRow,
};
use failure_commands::{desktop_failure_actor, ListFailuresCommandInput};
use failures::{
    CancelFailureReproductionInput, CreateExperimentPlanInput, CreateHypothesisInput,
    CreateNoteInput, DeleteArtifactInput, DeleteResult, Failure, FailureDetail,
    FailureExperimentPlan, FailureHypothesis, FailureId, FailureMutationResult, FailureNote,
    FailurePayloadChunk, FailurePayloadChunkInput, FailureReproductionAttempt,
    FailureReproductionPreview, FailureServiceError, ListFailuresPage,
    PreviewFailureReproductionInput, PromoteTraceInput, PromoteTraceResult,
    StartFailureReproductionInput, UpdateExperimentPlanInput, UpdateFailureInput,
    UpdateHypothesisInput, UpdateNoteInput,
};
use health::{Health, HealthSnapshot};
use mcp::{McpState, McpStatus};
use otlp::IngestState;
use payloads::{
    truncate_messages_json, truncate_response_json, BlobStore, DEFAULT_MAX_PAYLOAD_BYTES,
};
use ports::{pick_free_ports, validate_ports, PortsState, PortsStatus, ServerHandles};
use recovery::{
    backup_path_for, RecoveryBackupInspection, StartupRecoverySnapshot, StartupRecoveryState,
    StartupRecoveryStatus,
};
use serde::Serialize;
use services::status::AppStatus;
use settings::{load_settings, save_settings, AppSettings, OnboardingStep};
use sha2::{Digest, Sha256};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_opener::OpenerExt;
use telemetry::{
    AnalyticsOutcome, AnalyticsRoute, CaptureDisposition, CaptureProductEventInput,
    ProductAnalyticsEventName, ProductAnalyticsState,
};
use telemetry_identity::TelemetryIdentityState;
use verification::{
    ActualChange, ArchiveRegressionInput, ArmFixVerificationInput, CancelVerificationAttemptInput,
    EvaluateTracePredicateInput, FailureRegressionDetail, FixedProof, GenerateRegressionInput,
    OutcomeContract, OutcomeResult, PutActualChangeInput, PutOutcomeContractInput, RegressionId,
    RegressionLaunch, ReviseRegressionRecipeInput, StartRegressionRerunInput,
    SubmitExternalValidatorResultInput, SubmitHumanVerdictInput, VerificationAttempt,
    VerificationAttemptId, VerificationCompletion, VerificationLaunch, VerificationMutationResult,
    VerificationSetup, VerificationSnapshot,
};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct MemoryOpResult {
    processed: usize,
    changed: usize,
    bytes_before: i64,
    bytes_after: i64,
}

#[derive(Default)]
struct SafeDeepLinkState {
    pending: Mutex<Vec<String>>,
}

impl SafeDeepLinkState {
    fn publish(&self, app: &AppHandle, raw: String) {
        let mut pending = self.pending.lock().expect("safe deep-link state poisoned");
        if pending.last() == Some(&raw) {
            return;
        }
        if pending.len() >= 32 {
            pending.remove(0);
        }
        pending.push(raw.clone());
        drop(pending);
        let _ = app.emit("safe-deep-link", raw);
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.pending.lock().expect("safe deep-link state poisoned"))
    }
}

#[tauri::command]
fn take_safe_deep_links(state: tauri::State<'_, SafeDeepLinkState>) -> Vec<String> {
    state.take()
}

fn is_safe_product_deep_link(url: &reqwest::Url) -> bool {
    if url.scheme() != "debrix" {
        return false;
    }
    if matches!(url.host_str(), Some("trace") | Some("failure")) {
        return true;
    }
    url.host_str().is_none()
        && matches!(
            url.path().split('/').find(|part| !part.is_empty()),
            Some("trace") | Some("failure")
        )
}

#[cfg(test)]
mod deep_link_boundary_tests {
    use super::is_safe_product_deep_link;
    use reqwest::Url;

    #[test]
    fn preserves_product_routes_without_forwarding_private_auth_routes() {
        for raw in [
            "debrix://trace/77a2460fdd6f9c2bd15a61cd0f9be2ad",
            "debrix:///trace/77a2460fdd6f9c2bd15a61cd0f9be2ad",
            "debrix://failure/failure_01arz3ndektsv4rrffq69g5fav",
            "debrix:///failure/failure_01arz3ndektsv4rrffq69g5fav",
        ] {
            assert!(is_safe_product_deep_link(&Url::parse(raw).unwrap()));
        }
        for raw in [
            "debrix://auth/handoff#secret",
            "debrix:///auth/handoff#secret",
            "debrix://invite/probe#secret",
            "https://debrix.io/invite#secret",
        ] {
            assert!(!is_safe_product_deep_link(&Url::parse(raw).unwrap()));
        }
    }
}

fn dispatch_deep_link(app: &AppHandle, url: reqwest::Url) {
    if auth::is_private_invitation_url(&url) {
        let auth_state = app.state::<DesktopAuthState>().inner().clone();
        let app_handle = app.clone();
        tauri::async_runtime::spawn(async move {
            let result = auth_state.handle_private_invitation_url(&url).await;
            let snapshot = match result {
                Ok(snapshot) => snapshot,
                Err(error) => {
                    eprintln!(
                        "[debrix/invitation] private link failed code={}",
                        error.code
                    );
                    auth_state.snapshot().await
                }
            };
            let _ = app_handle.emit("desktop-auth-changed", snapshot);
        });
        return;
    }
    if is_safe_product_deep_link(&url) {
        app.state::<SafeDeepLinkState>()
            .publish(app, url.to_string());
    }
}

fn parse_blob_ref(blob_ref: &str) -> Result<String, String> {
    let s = blob_ref.trim();
    let hex = s.strip_prefix("sha256:").unwrap_or(s);
    if hex.len() != 64 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("invalid blob_ref: {blob_ref}"));
    }
    Ok(hex.to_ascii_lowercase())
}

/// Return how many spans the in-process OTLP receiver has accepted this session.
#[tauri::command]
fn otlp_stats(state: tauri::State<'_, IngestState>) -> (u64, u64) {
    (state.request_count(), state.span_count())
}

#[tauri::command]
fn ingest_health(state: tauri::State<'_, IngestState>) -> HealthSnapshot {
    state.refresh_disk_stats();
    let mut snapshot = state.health.snapshot();
    if let Ok(outbox) = state.db.analytics_outbox_health() {
        snapshot.analytics_outbox_pending = outbox.pending;
        snapshot.analytics_outbox_retrying = outbox.retrying;
        snapshot.analytics_outbox_full = outbox.full;
    }
    snapshot
}

#[tauri::command]
fn get_startup_recovery_snapshot(
    state: tauri::State<'_, StartupRecoveryState>,
) -> StartupRecoverySnapshot {
    state.snapshot()
}

#[tauri::command]
fn inspect_latest_recovery_backup(
    state: tauri::State<'_, StartupRecoveryState>,
) -> Result<RecoveryBackupInspection, String> {
    state.inspect_latest_backup()
}

#[tauri::command]
fn restore_latest_recovery_backup(
    state: tauri::State<'_, StartupRecoveryState>,
) -> Result<StartupRecoverySnapshot, String> {
    state.restore_latest_backup()
}

#[tauri::command]
fn reveal_desktop_data_folder(
    app: AppHandle,
    state: tauri::State<'_, StartupRecoveryState>,
) -> Result<(), String> {
    app.opener()
        .open_path(
            state.data_dir().to_string_lossy().into_owned(),
            None::<String>,
        )
        .map_err(|_| "RECOVERY_DATA_FOLDER_OPEN_FAILED".to_string())
}

#[tauri::command]
fn restart_desktop_after_recovery(
    app: AppHandle,
    state: tauri::State<'_, StartupRecoveryState>,
) -> Result<(), String> {
    if !matches!(
        state.snapshot().status,
        StartupRecoveryStatus::RecoveryRequired | StartupRecoveryStatus::RestartRequired
    ) {
        return Err("RECOVERY_RESTART_NOT_READY".to_string());
    }
    app.restart()
}

#[tauri::command]
async fn get_desktop_gate_snapshot(
    state: tauri::State<'_, DesktopGateState>,
) -> Result<DesktopGateSnapshot, String> {
    Ok(state.snapshot().await)
}

#[tauri::command]
async fn refresh_desktop_gate_policy(
    state: tauri::State<'_, DesktopGateState>,
) -> Result<DesktopGateSnapshot, ControlPlaneError> {
    state.refresh_production().await
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DesktopRecoveryDiagnostics {
    app_version: String,
    os_version: String,
    signing_mode: String,
    updater_key_fingerprint: String,
    support_code: String,
    storage_status: StartupRecoveryStatus,
    storage_code: Option<String>,
    backup_available: bool,
    backup_age_seconds: Option<u64>,
    backup_bytes: Option<u64>,
    gate_status: GateFetchStatus,
    auth_status: DesktopAuthStatus,
    update_policy: Option<UpdatePolicy>,
    policy_age_seconds: Option<i64>,
    session_expires_at: Option<String>,
    gate_request_id: Option<uuid::Uuid>,
    gate_error_request_id: Option<uuid::Uuid>,
    auth_error_request_id: Option<uuid::Uuid>,
}

fn desktop_signing_mode() -> &'static str {
    match option_env!("DEBRIX_SIGNING_MODE") {
        Some("DEVELOPER_ID") => "DEVELOPER_ID",
        _ => "ADHOC",
    }
}

fn updater_key_fingerprint() -> String {
    let public_key = serde_json::from_str::<serde_json::Value>(include_str!("../tauri.conf.json"))
        .ok()
        .and_then(|config| {
            config
                .pointer("/plugins/updater/pubkey")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "UNAVAILABLE".to_string());
    hex::encode(Sha256::digest(public_key.as_bytes()))
}

fn desktop_recovery_diagnostics(
    gate: DesktopGateSnapshot,
    auth: DesktopAuthSnapshot,
    storage: StartupRecoverySnapshot,
) -> DesktopRecoveryDiagnostics {
    let support_code = storage
        .code
        .clone()
        .or_else(|| gate.last_error.as_ref().map(|error| error.code.clone()))
        .or_else(|| auth.last_error.as_ref().map(|error| error.code.clone()))
        .unwrap_or_else(|| "DESKTOP_HEALTHY".to_string());
    let cache = gate.last_valid_policy.as_ref();
    let policy_age_seconds = cache.and_then(|cached| {
        chrono::DateTime::parse_from_rfc3339(&cached.received_at)
            .ok()
            .map(|received_at| {
                chrono::Utc::now()
                    .signed_duration_since(received_at)
                    .num_seconds()
                    .max(0)
            })
    });
    DesktopRecoveryDiagnostics {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        os_version: control_plane::macos_version(),
        signing_mode: desktop_signing_mode().to_string(),
        updater_key_fingerprint: updater_key_fingerprint(),
        support_code,
        storage_status: storage.status,
        storage_code: storage.code,
        backup_available: storage.backup_available,
        backup_age_seconds: storage.backup_age_seconds,
        backup_bytes: storage.backup_bytes,
        gate_status: gate.status,
        auth_status: auth.status,
        update_policy: cache.map(|cached| cached.policy.update_policy),
        policy_age_seconds,
        session_expires_at: auth.session_expires_at,
        gate_request_id: cache.and_then(|cached| cached.request_id),
        gate_error_request_id: gate.last_error.and_then(|error| error.request_id),
        auth_error_request_id: auth.last_error.and_then(|error| error.request_id),
    }
}

#[tauri::command]
async fn get_desktop_recovery_diagnostics(
    gate_state: tauri::State<'_, DesktopGateState>,
    auth_state: tauri::State<'_, DesktopAuthState>,
    recovery_state: tauri::State<'_, StartupRecoveryState>,
) -> Result<DesktopRecoveryDiagnostics, String> {
    let gate = gate_state.snapshot().await;
    let auth = auth_state.snapshot().await;
    Ok(desktop_recovery_diagnostics(
        gate,
        auth,
        recovery_state.snapshot(),
    ))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DesktopRecoveryExport {
    report: DesktopRecoveryDiagnostics,
    receipt: AuditExportReceipt,
}

#[tauri::command]
async fn export_desktop_recovery_diagnostics(
    ingest: tauri::State<'_, IngestState>,
    gate_state: tauri::State<'_, DesktopGateState>,
    auth_state: tauri::State<'_, DesktopAuthState>,
    recovery_state: tauri::State<'_, StartupRecoveryState>,
) -> Result<DesktopRecoveryExport, FailureServiceError> {
    let report = desktop_recovery_diagnostics(
        gate_state.snapshot().await,
        auth_state.snapshot().await,
        recovery_state.snapshot(),
    );
    let bytes = serde_json::to_vec(&report)
        .map_err(|_| FailureServiceError::internal("serialize_recovery_export", false))?;
    let report_digest = hex::encode(Sha256::digest(bytes));
    let receipt = ingest
        .db
        .append_recovery_export_receipt(&report_digest, desktop_failure_actor())?;
    Ok(DesktopRecoveryExport { report, receipt })
}

#[tauri::command]
fn get_failure_audit_report(
    state: tauri::State<'_, IngestState>,
    failure_id: FailureId,
) -> Result<FailureAuditReport, FailureServiceError> {
    services::audit::get_failure_audit_report(&state.db, &failure_id)
}

#[tauri::command]
fn export_failure_audit_report(
    state: tauri::State<'_, IngestState>,
    failure_id: FailureId,
) -> Result<FailureAuditExport, FailureServiceError> {
    services::audit::export_failure_audit_report(&state.db, &failure_id, desktop_failure_actor())
}

#[tauri::command]
async fn get_desktop_auth_snapshot(
    state: tauri::State<'_, DesktopAuthState>,
) -> Result<DesktopAuthSnapshot, DesktopAuthError> {
    Ok(state.snapshot().await)
}

#[tauri::command]
async fn request_desktop_login_code(
    state: tauri::State<'_, DesktopAuthState>,
    email: String,
) -> Result<RequestCodeResponse, DesktopAuthError> {
    state.request_code(email).await
}

#[tauri::command]
async fn verify_desktop_login_code(
    auth: tauri::State<'_, DesktopAuthState>,
    analytics: tauri::State<'_, ProductAnalyticsState>,
    email: String,
    code: String,
) -> Result<DesktopAuthSnapshot, DesktopAuthError> {
    let snapshot = auth.verify_code(email, code).await?;
    let _ = analytics.capture(CaptureProductEventInput {
        event: ProductAnalyticsEventName::AuthCompleted,
        route: Some(AnalyticsRoute::Auth),
        outcome: Some(AnalyticsOutcome::Succeeded),
        duration_bucket: None,
        count_bucket: None,
    });
    Ok(snapshot)
}

#[tauri::command]
async fn refresh_desktop_session(
    state: tauri::State<'_, DesktopAuthState>,
) -> Result<DesktopAuthSnapshot, DesktopAuthError> {
    state.refresh().await
}

#[tauri::command]
async fn logout_desktop_session(
    state: tauri::State<'_, DesktopAuthState>,
) -> Result<DesktopAuthSnapshot, DesktopAuthError> {
    state.logout().await
}

#[tauri::command]
async fn redeem_desktop_handoff_code(
    auth: tauri::State<'_, DesktopAuthState>,
    analytics: tauri::State<'_, ProductAnalyticsState>,
    code: String,
) -> Result<DesktopAuthSnapshot, DesktopAuthError> {
    let snapshot = auth.redeem_private_handoff_code(code.trim()).await?;
    let _ = analytics.capture(CaptureProductEventInput {
        event: ProductAnalyticsEventName::AuthCompleted,
        route: Some(AnalyticsRoute::Auth),
        outcome: Some(AnalyticsOutcome::Succeeded),
        duration_bucket: None,
        count_bucket: None,
    });
    Ok(snapshot)
}

#[tauri::command]
async fn install_desktop_update(
    app: AppHandle,
    auth_state: tauri::State<'_, DesktopAuthState>,
    gate_state: tauri::State<'_, DesktopGateState>,
) -> Result<(), updates::DesktopUpdateError> {
    updates::install(&app, &auth_state, &gate_state).await
}

/// Recent spans from SQLite (kept for smoke / debugging).
#[tauri::command]
fn list_recent_spans(
    state: tauri::State<'_, IngestState>,
    limit: Option<i64>,
) -> Result<Vec<SpanRow>, String> {
    state
        .db
        .list_recent_spans(limit.unwrap_or(50))
        .map_err(|e| e.to_string())
}

/// Recent traces with optional filters for the Observe UI.
#[tauri::command]
fn list_traces(
    state: tauri::State<'_, IngestState>,
    limit: Option<i64>,
    failed_only: Option<bool>,
    agent_name: Option<String>,
    from_ns: Option<i64>,
    to_ns: Option<i64>,
) -> Result<Vec<TraceRow>, String> {
    let filter = TraceListFilter {
        failed_only: failed_only.unwrap_or(false),
        agent_name,
        from_ns,
        to_ns,
    };
    state
        .db
        .list_traces(limit.unwrap_or(50), filter)
        .map_err(|e| e.to_string())
}

/// All spans in a trace (flat; UI builds the waterfall tree).
#[tauri::command]
fn list_spans_for_trace(
    state: tauri::State<'_, IngestState>,
    trace_id: String,
) -> Result<Vec<SpanRow>, String> {
    state
        .db
        .list_spans_for_trace(&trace_id)
        .map_err(|e| e.to_string())
}

/// Span detail: attributes + events for the inspector panel.
#[tauri::command]
fn get_span_detail(
    state: tauri::State<'_, IngestState>,
    span_id: String,
) -> Result<Option<SpanDetail>, String> {
    state
        .db
        .get_span_detail(&span_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_mock_rules(state: tauri::State<'_, IngestState>) -> Result<Vec<MockRule>, String> {
    Ok(services::mocks::list(&state.db, &state.data_dir)?.rules)
}

#[tauri::command]
fn upsert_mock_rule(
    state: tauri::State<'_, IngestState>,
    rule: MockRuleUpsert,
) -> Result<MockRule, String> {
    services::mocks::upsert(&state.db, rule)
}

#[tauri::command]
fn delete_mock_rule(state: tauri::State<'_, IngestState>, id: String) -> Result<bool, String> {
    services::mocks::delete(&state.db, &id)
}

#[tauri::command]
fn set_mock_rule_enabled(
    state: tauri::State<'_, IngestState>,
    id: String,
    enabled: bool,
) -> Result<bool, String> {
    services::mocks::set_enabled(&state.db, &id, enabled)
}

#[tauri::command]
fn discover_tools_from_spans(
    state: tauri::State<'_, IngestState>,
    limit: Option<i64>,
) -> Result<Vec<DiscoveredTool>, String> {
    services::mocks::discover(&state.db, limit.unwrap_or(50))
}

#[tauri::command]
fn preview_replay_tape(
    state: tauri::State<'_, IngestState>,
    source_trace_id: String,
    mode: Option<String>,
) -> Result<Vec<ReplayTapeEntry>, String> {
    services::replay::preview(
        &state.db,
        &state.blobs,
        &state.data_dir,
        &source_trace_id,
        mode.as_deref(),
    )
}

#[tauri::command]
fn start_replay_session(
    state: tauri::State<'_, IngestState>,
    source_trace_id: String,
    mode: Option<String>,
    llm_enabled_span_ids: Option<Vec<String>>,
) -> Result<ReplaySession, String> {
    services::replay::start(
        &state.db,
        &state.blobs,
        &state.data_dir,
        &source_trace_id,
        mode.as_deref(),
        llm_enabled_span_ids,
    )
}

#[tauri::command]
fn get_active_replay_session(
    state: tauri::State<'_, IngestState>,
) -> Result<Option<ReplaySession>, String> {
    services::replay::get_active(&state.db)
}

#[tauri::command]
fn cancel_replay_session(
    state: tauri::State<'_, IngestState>,
    id: String,
) -> Result<Option<ReplaySession>, String> {
    services::replay::cancel(&state.db, &id)
}

#[tauri::command]
fn list_replay_sessions(
    state: tauri::State<'_, IngestState>,
    limit: Option<i64>,
) -> Result<Vec<ReplaySession>, String> {
    services::replay::list(&state.db, limit.unwrap_or(20))
}

#[tauri::command]
fn trace_has_replay_tape(
    state: tauri::State<'_, IngestState>,
    trace_id: String,
) -> Result<bool, String> {
    services::replay::trace_has_tape(&state.db, &trace_id)
}

#[tauri::command]
fn trace_has_llm_replay_tape(
    state: tauri::State<'_, IngestState>,
    trace_id: String,
) -> Result<bool, String> {
    services::replay::trace_has_llm_tape(&state.db, &state.blobs, &trace_id)
}

#[tauri::command]
fn refresh_replay_session_result(
    state: tauri::State<'_, IngestState>,
    id: String,
) -> Result<Option<ReplaySession>, String> {
    services::replay::refresh_result(&state.db, &id)
}

#[tauri::command]
fn get_replay_session(
    state: tauri::State<'_, IngestState>,
    id: String,
) -> Result<Option<ReplaySession>, String> {
    services::replay::get(&state.db, &id)
}

/// Total spans persisted in SQLite.
#[tauri::command]
fn db_span_count(state: tauri::State<'_, IngestState>) -> Result<i64, String> {
    state.db.span_count().map_err(|e| e.to_string())
}

/// Filter traces with a SQL WHERE clause against the `records` view.
#[tauri::command]
fn query_records_where(
    state: tauri::State<'_, IngestState>,
    where_clause: String,
    limit: Option<i64>,
    from_ns: Option<i64>,
    to_ns: Option<i64>,
) -> Result<Vec<TraceRow>, String> {
    state
        .db
        .query_records_where(&where_clause, limit.unwrap_or(100), from_ns, to_ns)
}

/// Activity histogram buckets for the Live timeline.
#[tauri::command]
fn timeline_buckets(
    state: tauri::State<'_, IngestState>,
    from_ns: Option<i64>,
    to_ns: Option<i64>,
    bucket_count: Option<i64>,
) -> Result<Vec<TimelineBucket>, String> {
    state
        .db
        .timeline_buckets(from_ns, to_ns, bucket_count.unwrap_or(48))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_payload_meta(
    state: tauri::State<'_, IngestState>,
    blob_ref: String,
) -> Result<Option<PayloadMeta>, String> {
    let sha = parse_blob_ref(&blob_ref)?;
    state.db.get_payload_meta(&sha).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_payload_chunk(
    state: tauri::State<'_, IngestState>,
    blob_ref: String,
    offset: Option<u64>,
    len: Option<u64>,
) -> Result<String, String> {
    let sha = parse_blob_ref(&blob_ref)?;
    let chunk = state
        .blobs
        .read_chunk(&sha, offset.unwrap_or(0), len.unwrap_or(256 * 1024))?;
    String::from_utf8(chunk).map_err(|e| format!("payload is not valid UTF-8: {e}"))
}

#[tauri::command]
fn get_payload_text(
    state: tauri::State<'_, IngestState>,
    blob_ref: String,
) -> Result<String, String> {
    let sha = parse_blob_ref(&blob_ref)?;
    let data = state.blobs.read_uncompressed(&sha)?;
    String::from_utf8(data).map_err(|e| format!("payload is not valid UTF-8: {e}"))
}

#[tauri::command]
fn memory_summary(state: tauri::State<'_, IngestState>) -> Result<MemorySummary, String> {
    services::memory::summary(&state.db, &state.blobs, &state.data_dir, &state.health)
}

#[tauri::command]
fn memory_conversations(
    state: tauri::State<'_, IngestState>,
    agent_name: String,
) -> Result<Vec<MemoryConversation>, String> {
    state
        .db
        .memory_conversations_for_agent(&agent_name)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_conversation_payloads(
    state: tauri::State<'_, IngestState>,
    trace_id: String,
    delete_trace: Option<bool>,
) -> Result<MemoryOpResult, String> {
    let shas = state
        .db
        .list_payload_shas_for_trace(&trace_id)
        .map_err(|e| e.to_string())?;
    let mut bytes_before = 0i64;
    for sha in &shas {
        if let Ok(Some(meta)) = state.db.get_payload_meta(sha) {
            bytes_before += meta.bytes;
        }
    }
    let n = shas.len();
    let orphans = if delete_trace.unwrap_or(false) {
        state
            .db
            .delete_trace(&trace_id)
            .map_err(|e| e.to_string())?
    } else {
        state
            .db
            .unlink_payloads_for_trace(&trace_id)
            .map_err(|e| e.to_string())?
    };
    for sha in &orphans {
        state.blobs.delete_file(sha)?;
    }
    state.refresh_disk_stats();
    println!(
        "[debrix/memory] delete conversation {trace_id} payloads={n} orphans={}",
        orphans.len()
    );
    Ok(MemoryOpResult {
        processed: n,
        changed: n,
        bytes_before,
        bytes_after: 0,
    })
}

#[tauri::command]
fn delete_agent_data(
    state: tauri::State<'_, IngestState>,
    agent_name: String,
) -> Result<MemoryOpResult, String> {
    let shas = state
        .db
        .list_payload_shas_for_agent(&agent_name)
        .map_err(|e| e.to_string())?;
    let mut bytes_before = 0i64;
    for sha in &shas {
        if let Ok(Some(meta)) = state.db.get_payload_meta(sha) {
            bytes_before += meta.bytes;
        }
    }
    let n = shas.len();
    let orphans = state
        .db
        .delete_agent(&agent_name)
        .map_err(|e| e.to_string())?;
    for sha in &orphans {
        state.blobs.delete_file(sha)?;
    }
    state.refresh_disk_stats();
    println!(
        "[debrix/memory] delete agent {agent_name} payloads={n} orphans={}",
        orphans.len()
    );
    Ok(MemoryOpResult {
        processed: n,
        changed: n,
        bytes_before,
        bytes_after: 0,
    })
}

#[tauri::command]
fn delete_all_data(state: tauri::State<'_, IngestState>) -> Result<MemoryOpResult, String> {
    let shas = state
        .db
        .list_all_payload_shas()
        .map_err(|e| e.to_string())?;
    let mut bytes_before = 0i64;
    for sha in &shas {
        if let Ok(Some(meta)) = state.db.get_payload_meta(sha) {
            bytes_before += meta.bytes;
        }
    }
    let n = shas.len();
    let deleted_shas = state.db.delete_everything().map_err(|e| e.to_string())?;
    for sha in deleted_shas {
        if let Err(error) = state.blobs.delete_file(&sha) {
            eprintln!("[debrix/memory] deferred orphan cleanup: {error}");
        }
    }
    state.refresh_disk_stats();
    println!("[debrix/memory] delete everything payloads={n}");
    Ok(MemoryOpResult {
        processed: n,
        changed: n,
        bytes_before,
        bytes_after: 0,
    })
}

/// Returns true when content was shortened (hash/bytes changed).
fn truncate_one_blob(state: &IngestState, sha: &str, max_chars: usize) -> Result<bool, String> {
    let meta = state
        .db
        .get_payload_meta(sha)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("payload not found: {sha}"))?;
    let data = state.blobs.read_uncompressed(sha)?;
    let original_bytes = data.len() as i64;
    let kind = meta.kind.as_deref().unwrap_or("messages");
    let truncated = if kind == "response" {
        truncate_response_json(&data, max_chars)?
    } else {
        truncate_messages_json(&data, max_chars)?
    };
    if truncated == data {
        // Already within limit — leave blob untouched.
        return Ok(false);
    }
    let (new_sha, new_bytes) = state.blobs.put_uncompressed(&truncated)?;
    let path = state
        .blobs
        .path_for_sha(&new_sha)
        .to_string_lossy()
        .to_string();
    if new_sha != sha {
        let reclaim_old = state
            .db
            .replace_payload_sha(sha, &new_sha, &path, new_bytes as i64, original_bytes)
            .map_err(|e| e.to_string())?;
        if reclaim_old {
            state.blobs.delete_file(sha)?;
        }
    } else {
        state
            .db
            .mark_payload_truncated(sha, new_bytes as i64, original_bytes, &path)
            .map_err(|e| e.to_string())?;
    }
    let blob_ref = format!("sha256:{new_sha}");
    state
        .db
        .mark_spans_truncated_for_blob(&blob_ref)
        .map_err(|e| e.to_string())?;
    Ok(true)
}

#[tauri::command]
fn truncate_conversation(
    state: tauri::State<'_, IngestState>,
    trace_id: String,
) -> Result<MemoryOpResult, String> {
    let settings = load_settings(&state.data_dir);
    let max_chars = settings.truncate_chars_per_message;
    let shas = state
        .db
        .list_payload_shas_for_trace(&trace_id)
        .map_err(|e| e.to_string())?;
    let mut bytes_before = 0i64;
    for sha in &shas {
        if let Ok(Some(meta)) = state.db.get_payload_meta(sha) {
            bytes_before += meta.bytes;
        }
    }
    let mut changed = 0usize;
    let processed = shas.len();
    for sha in shas {
        if truncate_one_blob(&state, &sha, max_chars)? {
            changed += 1;
        }
    }
    let bytes_after = state
        .db
        .list_payload_shas_for_trace(&trace_id)
        .unwrap_or_default()
        .iter()
        .filter_map(|sha| state.db.get_payload_meta(sha).ok().flatten())
        .map(|m| m.bytes)
        .sum();
    state.refresh_disk_stats();
    println!(
        "[debrix/memory] truncate conversation {trace_id} changed={changed}/{processed} bytes {bytes_before}->{bytes_after}"
    );
    Ok(MemoryOpResult {
        processed,
        changed,
        bytes_before,
        bytes_after,
    })
}

#[tauri::command]
fn truncate_agent(
    state: tauri::State<'_, IngestState>,
    agent_name: String,
) -> Result<MemoryOpResult, String> {
    let settings = load_settings(&state.data_dir);
    let max_chars = settings.truncate_chars_per_message;
    let shas = state
        .db
        .list_payload_shas_for_agent(&agent_name)
        .map_err(|e| e.to_string())?;
    let mut bytes_before = 0i64;
    for sha in &shas {
        if let Ok(Some(meta)) = state.db.get_payload_meta(sha) {
            bytes_before += meta.bytes;
        }
    }
    let mut changed = 0usize;
    let processed = shas.len();
    for sha in shas {
        if truncate_one_blob(&state, &sha, max_chars)? {
            changed += 1;
        }
    }
    let bytes_after = state
        .db
        .list_payload_shas_for_agent(&agent_name)
        .unwrap_or_default()
        .iter()
        .filter_map(|sha| state.db.get_payload_meta(sha).ok().flatten())
        .map(|m| m.bytes)
        .sum();
    state.refresh_disk_stats();
    println!(
        "[debrix/memory] truncate agent {agent_name} changed={changed}/{processed} bytes {bytes_before}->{bytes_after}"
    );
    Ok(MemoryOpResult {
        processed,
        changed,
        bytes_before,
        bytes_after,
    })
}

#[tauri::command]
fn get_app_settings(state: tauri::State<'_, IngestState>) -> AppSettings {
    services::settings::get(&state.data_dir)
}

#[tauri::command]
fn advance_desktop_onboarding(
    state: tauri::State<'_, IngestState>,
    next_step: OnboardingStep,
) -> Result<AppSettings, String> {
    services::settings::advance_onboarding(&state.data_dir, next_step)
}

#[tauri::command]
fn complete_desktop_onboarding(
    state: tauri::State<'_, IngestState>,
) -> Result<AppSettings, String> {
    services::settings::complete_onboarding(&state.data_dir)
}

#[tauri::command]
fn set_product_analytics_enabled(
    ingest: tauri::State<'_, IngestState>,
    analytics: tauri::State<'_, ProductAnalyticsState>,
    enabled: bool,
) -> Result<AppSettings, String> {
    let settings = services::settings::set_product_analytics_enabled(&ingest.data_dir, enabled)?;
    if !enabled {
        ingest
            .db
            .purge_analytics()
            .map_err(|_| "ANALYTICS_OUTBOX_PURGE_FAILED".to_string())?;
    }
    analytics.wake_worker();
    Ok(settings)
}

#[tauri::command]
fn capture_product_event(
    state: tauri::State<'_, ProductAnalyticsState>,
    input: CaptureProductEventInput,
) -> CaptureDisposition {
    state.capture(input)
}

#[tauri::command]
fn record_failure_opened(
    state: tauri::State<'_, ProductAnalyticsState>,
    failure_id: FailureId,
) -> CaptureDisposition {
    state.failure_opened(failure_id.as_str())
}

#[tauri::command]
fn set_crash_reporting_enabled(
    state: tauri::State<'_, IngestState>,
    enabled: bool,
) -> Result<AppSettings, String> {
    services::settings::set_crash_reporting_enabled(&state.data_dir, enabled)
}

#[tauri::command]
fn capture_crash_event(
    state: tauri::State<'_, CrashReporterState>,
    input: CaptureCrashEventInput,
) -> CrashCaptureDisposition {
    state.capture(input)
}

#[tauri::command]
async fn send_test_crash_report(
    state: tauri::State<'_, CrashReporterState>,
) -> Result<TestCrashDisposition, String> {
    Ok(state.send_test_report().await)
}

#[tauri::command]
fn set_mocks_enabled(
    state: tauri::State<'_, IngestState>,
    enabled: bool,
) -> Result<AppSettings, String> {
    services::mocks::set_master_enabled(&state.data_dir, enabled)
}

#[tauri::command]
fn set_app_icon(
    state: tauri::State<'_, IngestState>,
    app_icon: AppIconPreference,
) -> Result<AppSettings, String> {
    let previous = services::settings::get(&state.data_dir).app_icon;
    app_icon::apply(app_icon)?;
    match services::settings::set_app_icon(&state.data_dir, app_icon) {
        Ok(settings) => {
            println!("[debrix/appearance] app icon set to {app_icon:?}");
            Ok(settings)
        }
        Err(err) => {
            let _ = app_icon::apply(previous);
            Err(err)
        }
    }
}

#[tauri::command]
fn restore_app_icon(state: tauri::State<'_, IngestState>) -> Result<AppSettings, String> {
    let settings = services::settings::get(&state.data_dir);
    app_icon::apply(settings.app_icon)?;
    Ok(settings)
}

#[tauri::command]
fn get_app_status(
    ingest: tauri::State<'_, IngestState>,
    ports: tauri::State<'_, PortsState>,
) -> Result<AppStatus, String> {
    services::status::snapshot(
        &ingest.db,
        &ingest.blobs,
        &ingest.data_dir,
        &ingest.health,
        &ports,
    )
}

#[tauri::command]
fn mcp_status(state: tauri::State<'_, McpState>) -> McpStatus {
    state.snapshot()
}

#[tauri::command]
fn ports_status(state: tauri::State<'_, PortsState>) -> PortsStatus {
    state.snapshot()
}

fn rebind_servers(
    ingest: &IngestState,
    mcp: &McpState,
    ports: &PortsState,
    handles: &Arc<ServerHandles>,
    otlp_port: u16,
    mcp_port: u16,
    needs_client_update: bool,
) {
    ports.set_needs_client_update(needs_client_update);
    otlp::spawn_receiver(ingest.clone(), ports.clone(), handles.clone(), otlp_port);
    mcp::spawn_server(mcp.clone(), ports.clone(), handles.clone(), mcp_port);
}

#[tauri::command]
fn set_ports(
    ingest: tauri::State<'_, IngestState>,
    mcp: tauri::State<'_, McpState>,
    ports: tauri::State<'_, PortsState>,
    handles: tauri::State<'_, Arc<ServerHandles>>,
    otlp_port: u16,
    mcp_port: u16,
) -> Result<PortsStatus, String> {
    validate_ports(otlp_port, mcp_port)?;
    let mut settings = load_settings(&ingest.data_dir);
    let changed = settings.otlp_port != otlp_port || settings.mcp_port != mcp_port;
    settings.otlp_port = otlp_port;
    settings.mcp_port = mcp_port;
    save_settings(&ingest.data_dir, &settings)?;
    rebind_servers(
        &ingest, &mcp, &ports, &handles, otlp_port, mcp_port, changed,
    );
    // Brief yield so bind tasks can update status before we snapshot.
    std::thread::sleep(std::time::Duration::from_millis(50));
    Ok(ports.snapshot())
}

#[tauri::command]
fn find_free_ports(
    ingest: tauri::State<'_, IngestState>,
    mcp: tauri::State<'_, McpState>,
    ports: tauri::State<'_, PortsState>,
    handles: tauri::State<'_, Arc<ServerHandles>>,
) -> Result<PortsStatus, String> {
    // Release our own listeners first — otherwise probing starts above the
    // current bind and each click drifts upward (17418 → 17420 → 17426…).
    // Bump generations so aborted tasks cannot clobber status while we probe.
    let _ = ports.begin_otlp();
    let _ = ports.begin_mcp();
    handles.abort_all();
    std::thread::sleep(std::time::Duration::from_millis(80));

    let (otlp_port, mcp_port) = pick_free_ports()?;
    let mut settings = load_settings(&ingest.data_dir);
    let changed = settings.otlp_port != otlp_port || settings.mcp_port != mcp_port;
    settings.otlp_port = otlp_port;
    settings.mcp_port = mcp_port;
    save_settings(&ingest.data_dir, &settings)?;
    rebind_servers(
        &ingest, &mcp, &ports, &handles, otlp_port, mcp_port, changed,
    );
    std::thread::sleep(std::time::Duration::from_millis(80));
    Ok(ports.snapshot())
}

#[tauri::command]
fn dismiss_ports_client_update(state: tauri::State<'_, PortsState>) -> PortsStatus {
    state.set_needs_client_update(false);
    state.snapshot()
}

#[tauri::command]
fn set_trace_manual_failed(
    state: tauri::State<'_, IngestState>,
    trace_id: String,
    failed: bool,
) -> Result<bool, String> {
    services::traces::set_manual_failed(&state.db, &trace_id, failed)
}

#[tauri::command]
fn promote_trace(
    state: tauri::State<'_, IngestState>,
    trace_id: String,
    mark_failed_if_needed: bool,
) -> Result<PromoteTraceResult, FailureServiceError> {
    services::failures::promote_trace(
        &state.db,
        &state.blobs,
        PromoteTraceInput {
            trace_id,
            mark_failed_if_needed,
        },
        desktop_failure_actor(),
    )
}

#[tauri::command]
fn get_failure_for_trace(
    state: tauri::State<'_, IngestState>,
    trace_id: String,
) -> Result<Option<Failure>, FailureServiceError> {
    services::failures::get_failure_for_trace(&state.db, &trace_id)
}

#[tauri::command]
fn get_failure(
    state: tauri::State<'_, IngestState>,
    failure_id: String,
) -> Result<FailureDetail, FailureServiceError> {
    let failure_id = FailureId::parse(failure_id)?;
    services::failures::get_failure(&state.db, &state.blobs, &failure_id)
}

#[tauri::command]
fn get_failure_payload_chunk(
    state: tauri::State<'_, IngestState>,
    failure_id: String,
    blob_ref: String,
    offset: Option<u64>,
    limit: Option<u64>,
) -> Result<FailurePayloadChunk, FailureServiceError> {
    services::failures::get_failure_payload_chunk(
        &state.db,
        &state.blobs,
        FailurePayloadChunkInput {
            failure_id: FailureId::parse(failure_id)?,
            blob_ref,
            offset,
            limit,
        },
    )
}

#[tauri::command]
fn list_failures(
    state: tauri::State<'_, IngestState>,
    input: ListFailuresCommandInput,
) -> Result<ListFailuresPage, FailureServiceError> {
    services::failures::list_failures(&state.db, input.into_domain()?)
}

#[tauri::command]
fn update_failure(
    state: tauri::State<'_, IngestState>,
    input: UpdateFailureInput,
) -> Result<FailureMutationResult<Failure>, FailureServiceError> {
    services::failures::update_failure(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn get_failure_verification_setup(
    state: tauri::State<'_, IngestState>,
    failure_id: String,
) -> Result<VerificationSetup, FailureServiceError> {
    services::verification::get_setup(&state.db, &FailureId::parse(failure_id)?)
}

#[tauri::command]
fn put_failure_outcome_contract(
    state: tauri::State<'_, IngestState>,
    input: PutOutcomeContractInput,
) -> Result<VerificationMutationResult<OutcomeContract>, FailureServiceError> {
    services::verification::put_outcome_contract(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn put_failure_actual_change(
    state: tauri::State<'_, IngestState>,
    input: PutActualChangeInput,
) -> Result<VerificationMutationResult<ActualChange>, FailureServiceError> {
    services::verification::put_actual_change(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn arm_failure_verification(
    state: tauri::State<'_, IngestState>,
    input: ArmFixVerificationInput,
) -> Result<VerificationLaunch, FailureServiceError> {
    services::verification::arm_fix(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn get_failure_verification_attempt(
    state: tauri::State<'_, IngestState>,
    attempt_id: String,
) -> Result<Option<VerificationAttempt>, FailureServiceError> {
    services::verification::get_attempt(&state.db, &VerificationAttemptId::parse(attempt_id)?)
}

#[tauri::command]
fn list_failure_verification_attempts(
    state: tauri::State<'_, IngestState>,
    failure_id: String,
) -> Result<Vec<VerificationAttempt>, FailureServiceError> {
    services::verification::list_attempts(&state.db, &FailureId::parse(failure_id)?)
}

#[tauri::command]
fn cancel_failure_verification_attempt(
    state: tauri::State<'_, IngestState>,
    input: CancelVerificationAttemptInput,
) -> Result<VerificationAttempt, FailureServiceError> {
    services::verification::cancel_attempt(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn refresh_failure_verification_evidence(
    state: tauri::State<'_, IngestState>,
) -> Result<usize, FailureServiceError> {
    services::verification::finalize_ready_attempts(
        &state.db,
        &state.blobs,
        failures::MutationActor {
            kind: failures::ActorKind::System,
            label: "Desktop verification refresh".into(),
        },
    )
}

#[tauri::command]
fn get_failure_verification_snapshot(
    state: tauri::State<'_, IngestState>,
    attempt_id: String,
) -> Result<Option<VerificationSnapshot>, FailureServiceError> {
    services::verification::get_snapshot(&state.db, &VerificationAttemptId::parse(attempt_id)?)
}

#[tauri::command]
fn get_failure_outcome_result(
    state: tauri::State<'_, IngestState>,
    attempt_id: String,
) -> Result<Option<OutcomeResult>, FailureServiceError> {
    services::verification::get_outcome_result(
        &state.db,
        &VerificationAttemptId::parse(attempt_id)?,
    )
}

#[tauri::command]
fn get_failure_fixed_proof(
    state: tauri::State<'_, IngestState>,
    failure_id: String,
) -> Result<Option<FixedProof>, FailureServiceError> {
    services::verification::get_latest_fixed_proof(&state.db, &FailureId::parse(failure_id)?)
}

#[tauri::command]
fn get_failure_verification_completion(
    state: tauri::State<'_, IngestState>,
    attempt_id: String,
) -> Result<Option<VerificationCompletion>, FailureServiceError> {
    services::verification::get_completion(&state.db, &VerificationAttemptId::parse(attempt_id)?)
}

#[tauri::command]
fn submit_failure_human_verdict(
    state: tauri::State<'_, IngestState>,
    input: SubmitHumanVerdictInput,
) -> Result<VerificationCompletion, FailureServiceError> {
    services::verification::submit_human_verdict(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn submit_failure_external_validator_result(
    state: tauri::State<'_, IngestState>,
    input: SubmitExternalValidatorResultInput,
) -> Result<VerificationCompletion, FailureServiceError> {
    services::verification::submit_external_validator_result(
        &state.db,
        input,
        desktop_failure_actor(),
    )
}

#[tauri::command]
fn evaluate_failure_trace_predicate(
    state: tauri::State<'_, IngestState>,
    input: EvaluateTracePredicateInput,
) -> Result<VerificationCompletion, FailureServiceError> {
    services::verification::evaluate_trace_predicate(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn generate_failure_regression(
    state: tauri::State<'_, IngestState>,
    input: GenerateRegressionInput,
) -> Result<FailureRegressionDetail, FailureServiceError> {
    services::verification::generate_regression(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn revise_failure_regression_recipe(
    state: tauri::State<'_, IngestState>,
    input: ReviseRegressionRecipeInput,
) -> Result<FailureRegressionDetail, FailureServiceError> {
    services::verification::revise_regression_recipe(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn archive_failure_regression(
    state: tauri::State<'_, IngestState>,
    input: ArchiveRegressionInput,
) -> Result<FailureRegressionDetail, FailureServiceError> {
    services::verification::archive_regression(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn start_failure_regression_rerun(
    state: tauri::State<'_, IngestState>,
    input: StartRegressionRerunInput,
) -> Result<RegressionLaunch, FailureServiceError> {
    services::verification::start_regression_rerun(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn get_failure_regression(
    state: tauri::State<'_, IngestState>,
    regression_id: String,
) -> Result<Option<FailureRegressionDetail>, FailureServiceError> {
    services::verification::get_regression(&state.db, &RegressionId::parse(regression_id)?)
}

#[tauri::command]
fn list_failure_regressions(
    state: tauri::State<'_, IngestState>,
    failure_id: String,
) -> Result<Vec<FailureRegressionDetail>, FailureServiceError> {
    services::verification::list_regressions(&state.db, &FailureId::parse(failure_id)?)
}

#[tauri::command]
fn create_failure_note(
    state: tauri::State<'_, IngestState>,
    input: CreateNoteInput,
) -> Result<FailureMutationResult<FailureNote>, FailureServiceError> {
    services::failures::create_note(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn update_failure_note(
    state: tauri::State<'_, IngestState>,
    input: UpdateNoteInput,
) -> Result<FailureMutationResult<FailureNote>, FailureServiceError> {
    services::failures::update_note(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn delete_failure_note(
    state: tauri::State<'_, IngestState>,
    input: DeleteArtifactInput,
) -> Result<FailureMutationResult<DeleteResult>, FailureServiceError> {
    services::failures::delete_note(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn create_failure_hypothesis(
    state: tauri::State<'_, IngestState>,
    input: CreateHypothesisInput,
) -> Result<FailureMutationResult<FailureHypothesis>, FailureServiceError> {
    services::failures::create_hypothesis(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn update_failure_hypothesis(
    state: tauri::State<'_, IngestState>,
    input: UpdateHypothesisInput,
) -> Result<FailureMutationResult<FailureHypothesis>, FailureServiceError> {
    services::failures::update_hypothesis(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn delete_failure_hypothesis(
    state: tauri::State<'_, IngestState>,
    input: DeleteArtifactInput,
) -> Result<FailureMutationResult<DeleteResult>, FailureServiceError> {
    services::failures::delete_hypothesis(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn create_failure_experiment_plan(
    state: tauri::State<'_, IngestState>,
    input: CreateExperimentPlanInput,
) -> Result<FailureMutationResult<FailureExperimentPlan>, FailureServiceError> {
    services::failures::create_experiment_plan(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn update_failure_experiment_plan(
    state: tauri::State<'_, IngestState>,
    input: UpdateExperimentPlanInput,
) -> Result<FailureMutationResult<FailureExperimentPlan>, FailureServiceError> {
    services::failures::update_experiment_plan(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn delete_failure_experiment_plan(
    state: tauri::State<'_, IngestState>,
    input: DeleteArtifactInput,
) -> Result<FailureMutationResult<DeleteResult>, FailureServiceError> {
    services::failures::delete_experiment_plan(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn preview_failure_reproduction(
    state: tauri::State<'_, IngestState>,
    input: PreviewFailureReproductionInput,
) -> Result<FailureReproductionPreview, FailureServiceError> {
    services::failures::preview_failure_reproduction(
        &state.db,
        &state.blobs,
        &state.data_dir,
        input,
    )
}

#[tauri::command]
fn start_failure_reproduction(
    state: tauri::State<'_, IngestState>,
    input: StartFailureReproductionInput,
) -> Result<FailureReproductionAttempt, FailureServiceError> {
    services::failures::start_failure_reproduction(
        &state.db,
        &state.blobs,
        &state.data_dir,
        input,
        desktop_failure_actor(),
    )
}

#[tauri::command]
fn list_failure_reproductions(
    state: tauri::State<'_, IngestState>,
    failure_id: String,
) -> Result<Vec<FailureReproductionAttempt>, FailureServiceError> {
    services::failures::list_failure_reproductions(&state.db, &FailureId::parse(failure_id)?)
}

#[tauri::command]
fn cancel_failure_reproduction(
    state: tauri::State<'_, IngestState>,
    input: CancelFailureReproductionInput,
) -> Result<FailureReproductionAttempt, FailureServiceError> {
    services::failures::cancel_failure_reproduction(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn preview_branch_boundaries(
    state: tauri::State<'_, IngestState>,
    input: PreviewBranchBoundariesInput,
) -> Result<BranchBoundaryPreview, FailureServiceError> {
    services::branches::preview_boundaries(&state.db, &state.blobs, input)
}

#[tauri::command]
fn create_controlled_branch(
    state: tauri::State<'_, IngestState>,
    input: CreateControlledBranchInput,
) -> Result<Branch, FailureServiceError> {
    services::branches::create_controlled_branch(
        &state.db,
        &state.blobs,
        input,
        desktop_failure_actor(),
    )
}

#[tauri::command]
fn create_experiment_session(
    state: tauri::State<'_, IngestState>,
    input: CreateExperimentSessionInput,
) -> Result<ExperimentSession, FailureServiceError> {
    services::branches::create_experiment_session(
        &state.db,
        &state.blobs,
        input,
        desktop_failure_actor(),
    )
}

#[tauri::command]
fn get_experiment_session(
    state: tauri::State<'_, IngestState>,
    input: GetExperimentSessionInput,
) -> Result<ExperimentSession, FailureServiceError> {
    services::branches::get_experiment_session(&state.db, input)
}

#[tauri::command]
fn list_experiment_sessions(
    state: tauri::State<'_, IngestState>,
    failure_id: String,
) -> Result<ExperimentSessionList, FailureServiceError> {
    services::branches::list_experiment_sessions(&state.db, &FailureId::parse(failure_id)?)
}

#[tauri::command]
fn arm_experiment_session(
    state: tauri::State<'_, IngestState>,
    input: ArmExperimentSessionInput,
) -> Result<ExperimentSession, FailureServiceError> {
    services::branches::arm_experiment_session(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn get_experiment_control(
    state: tauri::State<'_, IngestState>,
    input: GetExperimentControlInput,
) -> Result<ExperimentControlView, FailureServiceError> {
    services::branches::get_experiment_control(&state.db, input)
}

#[tauri::command]
fn resolve_experiment_breakpoint(
    state: tauri::State<'_, IngestState>,
    input: ResolveBranchBreakpointInput,
) -> Result<BranchControllerResult, FailureServiceError> {
    services::branches::resolve_breakpoint(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn cancel_experiment_session(
    state: tauri::State<'_, IngestState>,
    input: CancelExperimentSessionInput,
) -> Result<ExperimentSession, FailureServiceError> {
    services::branches::cancel_experiment_session(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn promote_experiment_session(
    state: tauri::State<'_, IngestState>,
    input: PromoteExperimentSessionInput,
) -> Result<PromoteExperimentSessionResult, FailureServiceError> {
    services::branches::promote_experiment_session(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn discard_experiment_session(
    state: tauri::State<'_, IngestState>,
    input: DiscardExperimentSessionInput,
) -> Result<ExperimentSession, FailureServiceError> {
    services::branches::discard_experiment_session(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn get_branch_control_view(
    state: tauri::State<'_, IngestState>,
    failure_id: String,
) -> Result<BranchControlView, FailureServiceError> {
    services::branches::control_view(&state.db, &FailureId::parse(failure_id)?)
}

#[tauri::command]
fn get_branch_workspace_node(
    state: tauri::State<'_, IngestState>,
    input: GetBranchWorkspaceNodeInput,
) -> Result<BranchWorkspaceNode, FailureServiceError> {
    services::branches::workspace_node(&state.db, input)
}

#[tauri::command]
fn get_branch_comparison(
    state: tauri::State<'_, IngestState>,
    input: GetBranchComparisonInput,
) -> Result<BranchComparison, FailureServiceError> {
    services::branch_comparison::compare(&state.db, &state.blobs, input)
}

#[tauri::command]
fn record_branch_assessment(
    state: tauri::State<'_, IngestState>,
    input: RecordBranchAssessmentInput,
) -> Result<BranchAssessment, FailureServiceError> {
    services::branch_comparison::record_assessment(
        &state.db,
        &state.blobs,
        input,
        desktop_failure_actor(),
    )
}

#[tauri::command]
fn create_branch_finding(
    state: tauri::State<'_, IngestState>,
    input: CreateBranchFindingInput,
) -> Result<BranchFinding, FailureServiceError> {
    services::branch_comparison::create_finding(
        &state.db,
        &state.blobs,
        input,
        desktop_failure_actor(),
    )
}

#[tauri::command]
fn update_branch_finding(
    state: tauri::State<'_, IngestState>,
    input: UpdateBranchFindingInput,
) -> Result<BranchFinding, FailureServiceError> {
    services::branch_comparison::update_finding(
        &state.db,
        &state.blobs,
        input,
        desktop_failure_actor(),
    )
}

#[tauri::command]
fn delete_branch_finding(
    state: tauri::State<'_, IngestState>,
    input: DeleteBranchFindingInput,
) -> Result<DeleteResult, FailureServiceError> {
    services::branch_comparison::delete_finding(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn arm_controlled_branch(
    state: tauri::State<'_, IngestState>,
    input: ArmBranchInput,
) -> Result<BranchAttempt, FailureServiceError> {
    services::branches::arm(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn submit_controlled_branch_decision(
    state: tauri::State<'_, IngestState>,
    input: ResolveBranchBreakpointInput,
) -> Result<BranchControllerResult, FailureServiceError> {
    services::branches::resolve_breakpoint(&state.db, input, desktop_failure_actor())
}

#[tauri::command]
fn cancel_controlled_branch_attempt(
    state: tauri::State<'_, IngestState>,
    input: CancelBranchAttemptInput,
) -> Result<BranchControllerResult, FailureServiceError> {
    services::branches::cancel_for_controller(&state.db, input, desktop_failure_actor())
}

struct StorageStartup {
    runtime_data_dir: PathBuf,
    db: Db,
    blobs: BlobStore,
    recovery: StartupRecoveryState,
    recovery_only: bool,
}

fn recovery_only_storage(
    target_data_dir: PathBuf,
    code: &str,
    message: &str,
) -> Result<StorageStartup, String> {
    let runtime_data_dir =
        std::env::temp_dir().join(format!("debrix-recovery-runtime-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&runtime_data_dir)
        .map_err(|_| "RECOVERY_RUNTIME_CREATE_FAILED".to_string())?;
    let db = Db::open_in_memory().map_err(|_| "RECOVERY_RUNTIME_DB_FAILED".to_string())?;
    let blobs = BlobStore::open(runtime_data_dir.join("payloads"), DEFAULT_MAX_PAYLOAD_BYTES)
        .map_err(|_| "RECOVERY_RUNTIME_PAYLOADS_FAILED".to_string())?;
    Ok(StorageStartup {
        runtime_data_dir,
        db,
        blobs,
        recovery: StartupRecoveryState::recovery_required(target_data_dir, code, message),
        recovery_only: true,
    })
}

fn open_storage(target_data_dir: PathBuf) -> Result<StorageStartup, String> {
    if data_root::prepare_data_root(&target_data_dir).is_err() {
        return recovery_only_storage(
            target_data_dir,
            "DATA_ROOT_UNAVAILABLE",
            "Debrix could not prepare its local evidence directory.",
        );
    }

    let db_path = target_data_dir.join("debrix.db");
    let db = match Db::open(&db_path) {
        Ok(db) => db,
        Err(_) => {
            return recovery_only_storage(
                target_data_dir,
                "DATABASE_INTEGRITY_FAILED",
                "Debrix could not open and verify the local evidence database.",
            )
        }
    };
    let blobs = match BlobStore::open(target_data_dir.join("payloads"), DEFAULT_MAX_PAYLOAD_BYTES) {
        Ok(blobs) => blobs,
        Err(_) => {
            return recovery_only_storage(
                target_data_dir,
                "PAYLOAD_ROOT_UNAVAILABLE",
                "Debrix could not open the local payload object directory.",
            )
        }
    };
    let referenced_shas = match db.list_all_payload_shas() {
        Ok(shas) => shas,
        Err(_) => {
            return recovery_only_storage(
                target_data_dir,
                "PAYLOAD_INDEX_UNAVAILABLE",
                "Debrix could not verify the local payload index.",
            )
        }
    };
    for sha in &referenced_shas {
        if let Err(code) = blobs.verify(sha) {
            let message = if code == "PAYLOAD_HASH_MISMATCH" {
                "A referenced local payload failed its content hash check."
            } else {
                "A referenced local payload object is unavailable."
            };
            return recovery_only_storage(target_data_dir, &code, message);
        }
    }

    let recovery = match db.create_verified_backup(&backup_path_for(&target_data_dir)) {
        Ok(()) => StartupRecoveryState::healthy(target_data_dir.clone()),
        Err(_) => StartupRecoveryState::degraded(
            target_data_dir.clone(),
            "RECOVERY_BACKUP_FAILED",
            "Local evidence is available, but a verified recovery backup could not be refreshed.",
        ),
    };

    match blobs.sweep_orphans(&referenced_shas) {
        Ok(removed) if removed > 0 => {
            println!("[debrix/payloads] reclaimed {removed} orphan blob(s)")
        }
        Ok(_) => {}
        Err(_) => eprintln!("[debrix/payloads] orphan sweep deferred"),
    }
    Ok(StorageStartup {
        runtime_data_dir: target_data_dir,
        db,
        blobs,
        recovery,
        recovery_only: false,
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder = tauri::Builder::default();

    // Single-instance must be registered first so Windows/Linux deep links
    // are forwarded to the running process instead of spawning a new one.
    #[cfg(desktop)]
    {
        builder = builder
            .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.unminimize();
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }))
            .plugin(tauri_plugin_updater::Builder::new().build());
    }

    builder
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            // Dev-friendly registration on Windows/Linux (macOS requires a bundled app).
            #[cfg(any(windows, target_os = "linux"))]
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                if let Err(err) = app.deep_link().register_all() {
                    eprintln!("[debrix/deep-link] register_all failed: {err}");
                }
            }

            let target_data_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
            let storage = open_storage(target_data_dir)?;
            let StorageStartup {
                runtime_data_dir: data_dir,
                db,
                blobs,
                recovery,
                recovery_only,
            } = storage;
            app.manage(recovery);
            let health = Health::new();
            let ingest = IngestState::new(db.clone(), blobs.clone(), health, data_dir.clone());
            // Ensure settings file exists with defaults
            if !settings::settings_path(&data_dir).exists() {
                let _ = save_settings(&data_dir, &AppSettings::default());
            }
            let settings = load_settings(&data_dir);
            #[cfg(target_os = "macos")]
            if let Err(err) = app_icon::apply(settings.app_icon) {
                eprintln!("[debrix/appearance] could not restore app icon: {err}");
            }
            let ports = PortsState::new(settings.otlp_port, settings.mcp_port);
            let handles = Arc::new(ServerHandles::new());
            ingest.refresh_disk_stats();
            app.manage(ingest.clone());
            app.manage(ports.clone());
            app.manage(handles.clone());
            let desktop_gate = DesktopGateState::load(data_dir.clone());
            app.manage(desktop_gate.clone());
            if !recovery_only {
                control_plane::spawn_production_refresh(desktop_gate);
            }
            let telemetry_identity = TelemetryIdentityState::new(
                control_plane::load_or_create_installation_id(&data_dir).ok(),
            );
            ingest
                .db
                .configure_telemetry_identity(telemetry_identity.clone());
            app.manage(telemetry_identity.clone());
            let desktop_auth = DesktopAuthState::production(&data_dir, telemetry_identity.clone());
            app.manage(desktop_auth.clone());
            app.manage(SafeDeepLinkState::default());
            if !recovery_only {
                auth::spawn_session_restore(desktop_auth);
            }
            {
                use tauri_plugin_deep_link::DeepLinkExt;

                if let Ok(Some(urls)) = app.deep_link().get_current() {
                    for url in urls {
                        dispatch_deep_link(app.handle(), url);
                    }
                }
                let app_handle = app.handle().clone();
                app.deep_link().on_open_url(move |event| {
                    if let Some(window) = app_handle.get_webview_window("main") {
                        let _ = window.unminimize();
                        let _ = window.show();
                        let _ = window.set_focus();
                    }
                    for url in event.urls() {
                        dispatch_deep_link(&app_handle, url);
                    }
                });
            }
            let product_analytics = ProductAnalyticsState::production(
                data_dir.clone(),
                ingest.db.clone(),
                telemetry_identity.clone(),
            );
            let _ = product_analytics.capture(CaptureProductEventInput {
                event: ProductAnalyticsEventName::AppOpened,
                route: Some(AnalyticsRoute::Failures),
                outcome: None,
                duration_bucket: None,
                count_bucket: None,
            });
            app.manage(product_analytics);
            let crash_reporter =
                CrashReporterState::production(data_dir.clone(), telemetry_identity);
            app.manage(crash_reporter.clone());
            crash_reporting::install_privacy_safe_panic_hook(crash_reporter);

            let mcp = McpState {
                db,
                blobs,
                health: ingest.health.clone(),
                data_dir: data_dir.clone(),
                app: Some(app.handle().clone()),
                ports: ports.clone(),
            };
            app.manage(mcp.clone());
            if !recovery_only {
                otlp::spawn_receiver(ingest, ports.clone(), handles.clone(), settings.otlp_port);
                mcp::spawn_server(mcp, ports, handles, settings.mcp_port);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            otlp_stats,
            ingest_health,
            get_startup_recovery_snapshot,
            inspect_latest_recovery_backup,
            restore_latest_recovery_backup,
            reveal_desktop_data_folder,
            restart_desktop_after_recovery,
            get_desktop_gate_snapshot,
            refresh_desktop_gate_policy,
            get_desktop_recovery_diagnostics,
            export_desktop_recovery_diagnostics,
            get_failure_audit_report,
            export_failure_audit_report,
            get_desktop_auth_snapshot,
            take_safe_deep_links,
            request_desktop_login_code,
            verify_desktop_login_code,
            refresh_desktop_session,
            logout_desktop_session,
            redeem_desktop_handoff_code,
            install_desktop_update,
            list_recent_spans,
            list_traces,
            list_spans_for_trace,
            get_span_detail,
            list_mock_rules,
            upsert_mock_rule,
            delete_mock_rule,
            set_mock_rule_enabled,
            discover_tools_from_spans,
            preview_replay_tape,
            start_replay_session,
            get_active_replay_session,
            cancel_replay_session,
            list_replay_sessions,
            trace_has_replay_tape,
            trace_has_llm_replay_tape,
            refresh_replay_session_result,
            get_replay_session,
            db_span_count,
            query_records_where,
            timeline_buckets,
            get_payload_meta,
            get_payload_chunk,
            get_payload_text,
            memory_summary,
            memory_conversations,
            delete_conversation_payloads,
            delete_agent_data,
            delete_all_data,
            truncate_conversation,
            truncate_agent,
            get_app_settings,
            advance_desktop_onboarding,
            complete_desktop_onboarding,
            set_product_analytics_enabled,
            capture_product_event,
            record_failure_opened,
            set_crash_reporting_enabled,
            capture_crash_event,
            send_test_crash_report,
            set_app_icon,
            restore_app_icon,
            set_mocks_enabled,
            get_app_status,
            mcp_status,
            ports_status,
            set_ports,
            find_free_ports,
            dismiss_ports_client_update,
            set_trace_manual_failed,
            promote_trace,
            get_failure_for_trace,
            get_failure,
            get_failure_payload_chunk,
            list_failures,
            update_failure,
            get_failure_verification_setup,
            put_failure_outcome_contract,
            put_failure_actual_change,
            arm_failure_verification,
            get_failure_verification_attempt,
            list_failure_verification_attempts,
            cancel_failure_verification_attempt,
            refresh_failure_verification_evidence,
            get_failure_verification_snapshot,
            get_failure_outcome_result,
            get_failure_fixed_proof,
            get_failure_verification_completion,
            submit_failure_human_verdict,
            submit_failure_external_validator_result,
            evaluate_failure_trace_predicate,
            generate_failure_regression,
            revise_failure_regression_recipe,
            archive_failure_regression,
            start_failure_regression_rerun,
            get_failure_regression,
            list_failure_regressions,
            create_failure_note,
            update_failure_note,
            delete_failure_note,
            create_failure_hypothesis,
            update_failure_hypothesis,
            delete_failure_hypothesis,
            create_failure_experiment_plan,
            update_failure_experiment_plan,
            delete_failure_experiment_plan,
            preview_failure_reproduction,
            start_failure_reproduction,
            list_failure_reproductions,
            cancel_failure_reproduction,
            preview_branch_boundaries,
            create_controlled_branch,
            create_experiment_session,
            get_experiment_session,
            list_experiment_sessions,
            arm_experiment_session,
            get_experiment_control,
            resolve_experiment_breakpoint,
            cancel_experiment_session,
            promote_experiment_session,
            discard_experiment_session,
            get_branch_control_view,
            get_branch_workspace_node,
            get_branch_comparison,
            record_branch_assessment,
            create_branch_finding,
            update_branch_finding,
            delete_branch_finding,
            arm_controlled_branch,
            submit_controlled_branch_decision,
            cancel_controlled_branch_attempt,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod storage_startup_tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn support_diagnostics_expose_release_proof_without_identity_or_evidence() {
        let diagnostics = desktop_recovery_diagnostics(
            DesktopGateSnapshot {
                status: control_plane::GateFetchStatus::Idle,
                last_valid_policy: None,
                last_error: None,
            },
            DesktopAuthSnapshot {
                status: DesktopAuthStatus::SignedOut,
                account_id: None,
                installation_id: None,
                access_expires_at: None,
                session_expires_at: None,
                last_error: None,
            },
            StartupRecoverySnapshot {
                status: StartupRecoveryStatus::Healthy,
                code: None,
                message: "Local evidence storage passed startup checks.".to_string(),
                backup_available: true,
                backup_age_seconds: Some(30),
                backup_bytes: Some(4096),
                source_preserved: true,
            },
        );
        let fingerprint = diagnostics.updater_key_fingerprint.as_str();
        assert_eq!(fingerprint.len(), 64);
        assert!(fingerprint.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert!(matches!(
            diagnostics.signing_mode.as_str(),
            "ADHOC" | "DEVELOPER_ID"
        ));
        assert_eq!(diagnostics.support_code, "DESKTOP_HEALTHY");

        let encoded = serde_json::to_string(&diagnostics).unwrap();
        for forbidden in [
            "accountId",
            "installationId",
            "email",
            "token",
            "artifactUrl",
            "payload",
            "prompt",
            "evidence",
        ] {
            assert!(!encoded.contains(forbidden));
        }
    }

    #[test]
    fn corrupt_database_enters_recovery_without_touching_source_or_orphan_payloads() {
        let root = tempdir().unwrap();
        let data_dir = root.path().join("io.debrix.app");
        std::fs::create_dir_all(&data_dir).unwrap();
        let source_bytes = b"corrupt source must remain recoverable";
        std::fs::write(data_dir.join("debrix.db"), source_bytes).unwrap();
        let source_blobs =
            BlobStore::open(data_dir.join("payloads"), DEFAULT_MAX_PAYLOAD_BYTES).unwrap();
        let (orphan_sha, _) = source_blobs.put_uncompressed(b"preserve orphan").unwrap();
        let orphan_path = source_blobs.path_for_sha(&orphan_sha);
        drop(source_blobs);

        let startup = open_storage(data_dir.clone()).unwrap();

        assert!(startup.recovery_only);
        assert_ne!(startup.runtime_data_dir, data_dir);
        assert_eq!(
            std::fs::read(data_dir.join("debrix.db")).unwrap(),
            source_bytes
        );
        assert!(orphan_path.is_file());
        assert_eq!(
            startup.recovery.snapshot().status,
            StartupRecoveryStatus::RecoveryRequired
        );
        let runtime = startup.runtime_data_dir.clone();
        drop(startup);
        let _ = std::fs::remove_dir_all(runtime);
    }

    #[test]
    fn interrupted_zero_byte_database_never_becomes_an_empty_workspace() {
        let root = tempdir().unwrap();
        let data_dir = root.path().join("io.debrix.app");
        std::fs::create_dir_all(data_dir.join("payloads")).unwrap();
        let database = data_dir.join("debrix.db");
        std::fs::write(&database, []).unwrap();
        let orphan = data_dir
            .join("payloads")
            .join(format!("{}.json.gz", "d".repeat(64)));
        std::fs::write(&orphan, b"preserve unknown source object").unwrap();

        let startup = open_storage(data_dir).unwrap();

        assert!(startup.recovery_only);
        assert_eq!(
            startup.recovery.snapshot().code.as_deref(),
            Some("DATABASE_INTEGRITY_FAILED")
        );
        assert_eq!(std::fs::metadata(database).unwrap().len(), 0);
        assert!(orphan.is_file());
        let runtime = startup.runtime_data_dir.clone();
        drop(startup);
        let _ = std::fs::remove_dir_all(runtime);
    }

    #[test]
    fn missing_referenced_payload_blocks_startup_before_orphan_sweep() {
        let root = tempdir().unwrap();
        let data_dir = root.path().join("io.debrix.app");
        std::fs::create_dir_all(&data_dir).unwrap();
        let db = Db::open(&data_dir.join("debrix.db")).unwrap();
        let missing_sha = "a".repeat(64);
        db.upsert_payload(db::PayloadUpsert {
            sha256: &missing_sha,
            path: "/bounded/not-exposed",
            bytes: 1,
            kind: Some("messages"),
            service_name: Some("recovery-fixture"),
            agent_name: None,
            trace_id: None,
        })
        .unwrap();
        drop(db);
        let source_blobs =
            BlobStore::open(data_dir.join("payloads"), DEFAULT_MAX_PAYLOAD_BYTES).unwrap();
        let (orphan_sha, _) = source_blobs
            .put_uncompressed(b"preserve until healthy")
            .unwrap();
        let orphan_path = source_blobs.path_for_sha(&orphan_sha);
        drop(source_blobs);

        let startup = open_storage(data_dir.clone()).unwrap();

        assert!(startup.recovery_only);
        assert_eq!(
            startup.recovery.snapshot().code.as_deref(),
            Some("PAYLOAD_OBJECT_UNAVAILABLE")
        );
        assert!(orphan_path.is_file());
        let source = Db::open(&data_dir.join("debrix.db")).unwrap();
        assert_eq!(source.list_all_payload_shas().unwrap(), vec![missing_sha]);
        let runtime = startup.runtime_data_dir.clone();
        drop(startup);
        let _ = std::fs::remove_dir_all(runtime);
    }

    #[test]
    fn backup_destination_failure_degrades_only_after_source_health_is_proven() {
        let root = tempdir().unwrap();
        let data_dir = root.path().join("io.debrix.app");
        std::fs::create_dir_all(&data_dir).unwrap();
        let db = Db::open(&data_dir.join("debrix.db")).unwrap();
        drop(db);
        let source_blobs =
            BlobStore::open(data_dir.join("payloads"), DEFAULT_MAX_PAYLOAD_BYTES).unwrap();
        let (orphan_sha, _) = source_blobs
            .put_uncompressed(b"healthy orphan can be swept")
            .unwrap();
        let orphan_path = source_blobs.path_for_sha(&orphan_sha);
        drop(source_blobs);
        std::fs::write(data_dir.join("recovery"), b"not a directory").unwrap();

        let startup = open_storage(data_dir.clone()).unwrap();

        assert!(!startup.recovery_only);
        assert_eq!(
            startup.recovery.snapshot().status,
            StartupRecoveryStatus::Degraded
        );
        assert_eq!(
            startup.recovery.snapshot().code.as_deref(),
            Some("RECOVERY_BACKUP_FAILED")
        );
        assert!(!orphan_path.exists());
        assert_eq!(startup.runtime_data_dir, data_dir);
    }
}
