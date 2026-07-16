pub mod db;
pub mod otlp;
mod semconv;

use db::{Db, SpanRow};
use otlp::IngestState;
use tauri::Manager;

/// Return how many spans the in-process OTLP receiver has accepted this session.
#[tauri::command]
fn otlp_stats(state: tauri::State<'_, IngestState>) -> (u64, u64) {
    (state.request_count(), state.span_count())
}

/// Recent spans from SQLite (table-dump UI for Phase 0).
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

/// Total spans persisted in SQLite.
#[tauri::command]
fn db_span_count(state: tauri::State<'_, IngestState>) -> Result<i64, String> {
    state.db.span_count().map_err(|e| e.to_string())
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
            db_span_count
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
