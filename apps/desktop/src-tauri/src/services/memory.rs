//! Memory / payload disk summary use-cases.

use std::path::Path;

use crate::db::{Db, MemorySummary};
use crate::health::Health;
use crate::payloads::BlobStore;

use super::status::refresh_disk_stats;

pub fn summary(
    db: &Db,
    blobs: &BlobStore,
    data_dir: &Path,
    health: &Health,
) -> Result<MemorySummary, String> {
    refresh_disk_stats(health, blobs, data_dir);
    let snap = health.snapshot();
    db.memory_summary(snap.payloads_bytes as i64, snap.db_bytes as i64)
        .map_err(|e| e.to_string())
}
