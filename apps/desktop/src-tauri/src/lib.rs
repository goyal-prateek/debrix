pub mod db;
pub mod health;
pub mod mcp;
pub mod mocks;
pub mod otlp;
pub mod payloads;
pub mod ports;
mod semconv;
pub mod settings;

use db::{
    Db, DiscoveredTool, MemoryConversation, MemorySummary, MockRule, MockRuleUpsert, PayloadMeta,
    ReplaySession, ReplayTapeEntry, SpanDetail, SpanRow, TimelineBucket, TraceListFilter, TraceRow,
};
use health::{Health, HealthSnapshot};
use mcp::{McpState, McpStatus};
use otlp::IngestState;
use payloads::{
    truncate_messages_json, truncate_response_json, BlobStore, DEFAULT_MAX_PAYLOAD_BYTES,
};
use ports::{pick_free_ports, validate_ports, PortsState, PortsStatus, ServerHandles};
use serde::Serialize;
use settings::{load_settings, save_settings, AppSettings, CaptureMessages};
use std::sync::Arc;
use tauri::Manager;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct MemoryOpResult {
    processed: usize,
    changed: usize,
    bytes_before: i64,
    bytes_after: i64,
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
    state.health.snapshot()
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
    state.db.list_mock_rules().map_err(|e| e.to_string())
}

#[tauri::command]
fn upsert_mock_rule(
    state: tauri::State<'_, IngestState>,
    rule: MockRuleUpsert,
) -> Result<MockRule, String> {
    state.db.upsert_mock_rule(rule)
}

#[tauri::command]
fn delete_mock_rule(state: tauri::State<'_, IngestState>, id: String) -> Result<bool, String> {
    state.db.delete_mock_rule(&id).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_mock_rule_enabled(
    state: tauri::State<'_, IngestState>,
    id: String,
    enabled: bool,
) -> Result<bool, String> {
    state
        .db
        .set_mock_rule_enabled(&id, enabled)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn discover_tools_from_spans(
    state: tauri::State<'_, IngestState>,
    limit: Option<i64>,
) -> Result<Vec<DiscoveredTool>, String> {
    state
        .db
        .discover_tools_from_spans(limit.unwrap_or(50))
        .map_err(|e| e.to_string())
}

fn blob_reader<'a>(
    state: &'a IngestState,
) -> impl Fn(&str) -> Option<String> + 'a {
    move |sha_hex: &str| {
        state
            .blobs
            .read_uncompressed(sha_hex)
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
    }
}

#[tauri::command]
fn preview_replay_tape(
    state: tauri::State<'_, IngestState>,
    source_trace_id: String,
    mode: Option<String>,
) -> Result<Vec<ReplayTapeEntry>, String> {
    let mode = mode.as_deref().unwrap_or("tools_only");
    if mode == "with_llm" {
        let settings = load_settings(&state.data_dir);
        if !settings.advanced_replay_enabled {
            return Err("advanced replay (Tools + LLM) is disabled".into());
        }
    }
    let reader = blob_reader(&state);
    state
        .db
        .preview_replay_tape(&source_trace_id, mode, Some(&reader))
}

#[tauri::command]
fn start_replay_session(
    state: tauri::State<'_, IngestState>,
    source_trace_id: String,
    mode: Option<String>,
    llm_enabled_span_ids: Option<Vec<String>>,
) -> Result<ReplaySession, String> {
    let mode = mode.as_deref().unwrap_or("tools_only");
    if mode == "with_llm" {
        let settings = load_settings(&state.data_dir);
        if !settings.advanced_replay_enabled {
            return Err("advanced replay (Tools + LLM) is disabled".into());
        }
    }
    let reader = blob_reader(&state);
    state.db.start_replay_session(
        &source_trace_id,
        mode,
        llm_enabled_span_ids,
        Some(&reader),
    )
}

#[tauri::command]
fn get_active_replay_session(
    state: tauri::State<'_, IngestState>,
) -> Result<Option<ReplaySession>, String> {
    state.db.get_active_replay_session()
}

#[tauri::command]
fn cancel_replay_session(
    state: tauri::State<'_, IngestState>,
    id: String,
) -> Result<Option<ReplaySession>, String> {
    state.db.cancel_replay_session(&id)
}

#[tauri::command]
fn list_replay_sessions(
    state: tauri::State<'_, IngestState>,
    limit: Option<i64>,
) -> Result<Vec<ReplaySession>, String> {
    state.db.list_replay_sessions(limit.unwrap_or(20))
}

#[tauri::command]
fn trace_has_replay_tape(
    state: tauri::State<'_, IngestState>,
    trace_id: String,
) -> Result<bool, String> {
    state.db.trace_has_replay_tape(&trace_id)
}

#[tauri::command]
fn trace_has_llm_replay_tape(
    state: tauri::State<'_, IngestState>,
    trace_id: String,
) -> Result<bool, String> {
    let reader = blob_reader(&state);
    state
        .db
        .trace_has_llm_replay_tape(&trace_id, Some(&reader))
}

#[tauri::command]
fn refresh_replay_session_result(
    state: tauri::State<'_, IngestState>,
    id: String,
) -> Result<Option<ReplaySession>, String> {
    state.db.refresh_replay_session_result(&id)
}

#[tauri::command]
fn get_replay_session(
    state: tauri::State<'_, IngestState>,
    id: String,
) -> Result<Option<ReplaySession>, String> {
    state.db.get_replay_session(&id)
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
    state.refresh_disk_stats();
    let snap = state.health.snapshot();
    state
        .db
        .memory_summary(snap.payloads_bytes as i64, snap.db_bytes as i64)
        .map_err(|e| e.to_string())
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
        state.db.delete_trace(&trace_id).map_err(|e| e.to_string())?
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
        let _ = state.blobs.delete_file(sha);
    }
    let n = shas.len();
    state.db.delete_everything().map_err(|e| e.to_string())?;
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
fn truncate_one_blob(
    state: &IngestState,
    sha: &str,
    max_chars: usize,
) -> Result<bool, String> {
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
        state
            .db
            .replace_payload_sha(sha, &new_sha, &path, new_bytes as i64, original_bytes)
            .map_err(|e| e.to_string())?;
        state.blobs.delete_file(sha)?;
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
    load_settings(&state.data_dir)
}

#[tauri::command]
fn set_capture_messages(
    state: tauri::State<'_, IngestState>,
    mode: String,
) -> Result<AppSettings, String> {
    let capture = CaptureMessages::parse(&mode).ok_or_else(|| {
        format!("invalid capture mode '{mode}' (expected full|preview|off)")
    })?;
    let mut settings = load_settings(&state.data_dir);
    settings.capture_messages = capture;
    save_settings(&state.data_dir, &settings)?;
    Ok(settings)
}

#[tauri::command]
fn set_mocks_enabled(
    state: tauri::State<'_, IngestState>,
    enabled: bool,
) -> Result<AppSettings, String> {
    let mut settings = load_settings(&state.data_dir);
    settings.mocks_enabled = enabled;
    save_settings(&state.data_dir, &settings)?;
    println!("[debrix/mocks] master switch mocks_enabled={enabled}");
    Ok(settings)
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
        &ingest,
        &mcp,
        &ports,
        &handles,
        otlp_port,
        mcp_port,
        changed,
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
        &ingest,
        &mcp,
        &ports,
        &handles,
        otlp_port,
        mcp_port,
        changed,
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
    state
        .db
        .set_manual_failed(&trace_id, failed)
        .map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder = tauri::Builder::default();

    // Single-instance must be registered first so Windows/Linux deep links
    // are forwarded to the running process instead of spawning a new one.
    #[cfg(desktop)]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }));
    }

    builder
        .plugin(tauri_plugin_deep_link::init())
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

            let data_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
            std::fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;
            let db_path = data_dir.join("debrix.db");
            println!("[debrix/db] opening {}", db_path.display());
            let db = Db::open(&db_path).map_err(|e| e.to_string())?;
            let payloads_dir = data_dir.join("payloads");
            let blobs =
                BlobStore::open(payloads_dir, DEFAULT_MAX_PAYLOAD_BYTES).map_err(|e| e.to_string())?;
            let health = Health::new();
            let ingest = IngestState::new(db.clone(), blobs.clone(), health, data_dir.clone());
            // Ensure settings file exists with defaults
            if !settings::settings_path(&data_dir).exists() {
                let _ = save_settings(&data_dir, &AppSettings::default());
            }
            let settings = load_settings(&data_dir);
            let ports = PortsState::new(settings.otlp_port, settings.mcp_port);
            let handles = Arc::new(ServerHandles::new());
            ingest.refresh_disk_stats();
            app.manage(ingest.clone());
            app.manage(ports.clone());
            app.manage(handles.clone());

            let mcp = McpState {
                db,
                blobs,
                app: app.handle().clone(),
                ports: ports.clone(),
            };
            app.manage(mcp.clone());
            otlp::spawn_receiver(
                ingest,
                ports.clone(),
                handles.clone(),
                settings.otlp_port,
            );
            mcp::spawn_server(mcp, ports, handles, settings.mcp_port);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            otlp_stats,
            ingest_health,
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
            set_capture_messages,
            set_mocks_enabled,
            mcp_status,
            ports_status,
            set_ports,
            find_free_ports,
            dismiss_ports_client_update,
            set_trace_manual_failed,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
