//! Trace write use-cases (mark failed, etc.).

use crate::db::Db;

pub fn set_manual_failed(db: &Db, trace_id: &str, failed: bool) -> Result<bool, String> {
    db.set_manual_failed(trace_id, failed)
        .map_err(|e| e.to_string())
}
