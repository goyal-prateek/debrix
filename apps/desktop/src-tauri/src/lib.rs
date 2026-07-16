pub mod db;
pub mod otlp;
mod semconv;

use db::{Db, SpanDetail, SpanRow, TimelineBucket, TraceListFilter, TraceRow};
use otlp::IngestState;
use tauri::Manager;

/// Return how many spans the in-process OTLP receiver has accepted this session.
#[tauri::command]
fn otlp_stats(state: tauri::State<'_, IngestState>) -> (u64, u64) {
    (state.request_count(), state.span_count())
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
    state.db.query_records_where(
        &where_clause,
        limit.unwrap_or(100),
        from_ns,
        to_ns,
    )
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
            std::fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;
            let db_path = data_dir.join("debrix.db");
            println!("[debrix/db] opening {}", db_path.display());
            let db = Db::open(&db_path).map_err(|e| e.to_string())?;
            let ingest = IngestState::new(db);
            app.manage(ingest.clone());
            otlp::spawn_receiver(ingest);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            otlp_stats,
            list_recent_spans,
            list_traces,
            list_spans_for_trace,
            get_span_detail,
            db_span_count,
            query_records_where,
            timeline_buckets
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
