//! Deterministic Replay use-cases (feature gating + session lifecycle).

use std::path::Path;

use crate::db::{Db, ReplaySession, ReplayTapeEntry};
use crate::payloads::BlobStore;
use crate::settings::load_settings;

/// Normalize public / UI mode strings to internal `tools_only` | `with_llm`.
pub fn normalize_mode(mode: Option<&str>) -> Result<&'static str, String> {
    let raw = mode.unwrap_or("tools_only").trim();
    match raw {
        "" | "tools" | "tools_only" => Ok("tools_only"),
        "tools_and_llm" | "with_llm" => Ok("with_llm"),
        other => Err(format!(
            "invalid replay mode '{other}' (expected tools|tools_only|tools_and_llm|with_llm)"
        )),
    }
}

fn ensure_llm_allowed(data_dir: &Path, mode: &str) -> Result<(), String> {
    if mode == "with_llm" {
        let settings = load_settings(data_dir);
        if !settings.advanced_replay_enabled {
            return Err("advanced replay (Tools + LLM) is disabled".into());
        }
    }
    Ok(())
}

fn blob_reader<'a>(blobs: &'a BlobStore) -> impl Fn(&str) -> Option<String> + 'a {
    move |sha_hex: &str| {
        blobs
            .read_uncompressed(sha_hex)
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
    }
}

pub fn preview(
    db: &Db,
    blobs: &BlobStore,
    data_dir: &Path,
    source_trace_id: &str,
    mode: Option<&str>,
) -> Result<Vec<ReplayTapeEntry>, String> {
    let mode = normalize_mode(mode)?;
    ensure_llm_allowed(data_dir, mode)?;
    let reader = blob_reader(blobs);
    db.preview_replay_tape(source_trace_id, mode, Some(&reader))
}

pub fn start(
    db: &Db,
    blobs: &BlobStore,
    data_dir: &Path,
    source_trace_id: &str,
    mode: Option<&str>,
    llm_enabled_span_ids: Option<Vec<String>>,
) -> Result<ReplaySession, String> {
    let mode = normalize_mode(mode)?;
    ensure_llm_allowed(data_dir, mode)?;
    let reader = blob_reader(blobs);
    db.start_replay_session(
        source_trace_id,
        mode,
        llm_enabled_span_ids,
        Some(&reader),
    )
}

pub fn cancel(db: &Db, id: &str) -> Result<Option<ReplaySession>, String> {
    db.cancel_replay_session(id)
}

/// Cancel by id, or the current active session when `id` is None.
pub fn cancel_active_or_id(
    db: &Db,
    id: Option<&str>,
) -> Result<Option<ReplaySession>, String> {
    if let Some(id) = id.filter(|s| !s.is_empty()) {
        return cancel(db, id);
    }
    let Some(active) = db.get_active_replay_session()? else {
        return Ok(None);
    };
    cancel(db, &active.id)
}

pub fn get_active(db: &Db) -> Result<Option<ReplaySession>, String> {
    db.get_active_replay_session()
}

pub fn get(db: &Db, id: &str) -> Result<Option<ReplaySession>, String> {
    db.get_replay_session(id)
}

pub fn list(db: &Db, limit: i64) -> Result<Vec<ReplaySession>, String> {
    db.list_replay_sessions(limit)
}

pub fn refresh_result(db: &Db, id: &str) -> Result<Option<ReplaySession>, String> {
    db.refresh_replay_session_result(id)
}

pub fn trace_has_tape(db: &Db, trace_id: &str) -> Result<bool, String> {
    db.trace_has_replay_tape(trace_id)
}

pub fn trace_has_llm_tape(
    db: &Db,
    blobs: &BlobStore,
    trace_id: &str,
) -> Result<bool, String> {
    let reader = blob_reader(blobs);
    db.trace_has_llm_replay_tape(trace_id, Some(&reader))
}

/// Active session, optionally refreshed for result linkage.
pub fn status(db: &Db) -> Result<Option<ReplaySession>, String> {
    let Some(active) = db.get_active_replay_session()? else {
        return Ok(None);
    };
    // Prefer a refreshed view so result_trace_id is current when available.
    if let Ok(Some(refreshed)) = db.refresh_replay_session_result(&active.id) {
        return Ok(Some(refreshed));
    }
    Ok(Some(active))
}
