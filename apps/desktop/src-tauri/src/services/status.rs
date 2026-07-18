//! Aggregate app status for UI + MCP diagnostics.

use std::path::Path;

use serde::Serialize;

use crate::db::{Db, ReplaySession};
use crate::health::{Health, HealthSnapshot};
use crate::payloads::BlobStore;
use crate::ports::{PortsState, PortsStatus};
use crate::settings::AppSettings;

use super::replay;
use super::settings as settings_svc;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStatus {
    pub ports: PortsStatus,
    pub health: HealthSnapshot,
    pub settings: AppSettingsPublic,
    pub mocks_enabled: bool,
    pub active_replay: Option<ReplaySession>,
}

/// Settings slice safe for agents (avoids internal Pro field names).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettingsPublic {
    pub capture_messages: String,
    pub mocks_enabled: bool,
    pub truncate_chars_per_message: usize,
    pub otlp_port: u16,
    pub mcp_port: u16,
    /// Whether tools+LLM replay is available.
    pub tools_and_llm_replay_enabled: bool,
}

impl From<&AppSettings> for AppSettingsPublic {
    fn from(s: &AppSettings) -> Self {
        Self {
            capture_messages: s.capture_messages.as_str().to_string(),
            mocks_enabled: s.mocks_enabled,
            truncate_chars_per_message: s.truncate_chars_per_message,
            otlp_port: s.otlp_port,
            mcp_port: s.mcp_port,
            tools_and_llm_replay_enabled: s.advanced_replay_enabled,
        }
    }
}

pub fn refresh_disk_stats(health: &Health, blobs: &BlobStore, data_dir: &Path) {
    let payloads = blobs.total_bytes_on_disk();
    let db_bytes = std::fs::metadata(data_dir.join("debrix.db"))
        .map(|m| m.len())
        .unwrap_or(0);
    health.set_disk_stats(payloads, db_bytes);
}

pub fn snapshot(
    db: &Db,
    blobs: &BlobStore,
    data_dir: &Path,
    health: &Health,
    ports: &PortsState,
) -> Result<AppStatus, String> {
    refresh_disk_stats(health, blobs, data_dir);
    let settings = settings_svc::get(data_dir);
    let active_replay = replay::status(db)?;
    Ok(AppStatus {
        ports: ports.snapshot(),
        health: health.snapshot(),
        mocks_enabled: settings.mocks_enabled,
        settings: AppSettingsPublic::from(&settings),
        active_replay,
    })
}
