//! Shared ingest / payload health surfaced to the desktop UI.

use std::sync::{Arc, Mutex};

use serde::Serialize;

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthSnapshot {
    pub last_ingest_error: Option<String>,
    pub last_payload_error: Option<String>,
    pub pending_ingest: u64,
    pub payloads_bytes: u64,
    pub db_bytes: u64,
    pub analytics_outbox_pending: u64,
    pub analytics_outbox_retrying: u64,
    pub analytics_outbox_full: bool,
}

#[derive(Clone, Default)]
pub struct Health {
    inner: Arc<Mutex<HealthSnapshot>>,
}

impl Health {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn snapshot(&self) -> HealthSnapshot {
        self.inner.lock().expect("health lock").clone()
    }

    pub fn set_ingest_error(&self, msg: Option<String>) {
        self.inner.lock().expect("health lock").last_ingest_error = msg;
    }

    pub fn set_payload_error(&self, msg: Option<String>) {
        self.inner.lock().expect("health lock").last_payload_error = msg;
    }

    pub fn set_pending_ingest(&self, n: u64) {
        self.inner.lock().expect("health lock").pending_ingest = n;
    }

    pub fn add_pending_ingest(&self, delta: i64) {
        let mut g = self.inner.lock().expect("health lock");
        if delta >= 0 {
            g.pending_ingest = g.pending_ingest.saturating_add(delta as u64);
        } else {
            g.pending_ingest = g.pending_ingest.saturating_sub((-delta) as u64);
        }
    }

    pub fn set_disk_stats(&self, payloads_bytes: u64, db_bytes: u64) {
        let mut g = self.inner.lock().expect("health lock");
        g.payloads_bytes = payloads_bytes;
        g.db_bytes = db_bytes;
    }
}
