//! Typed, privacy-reviewed product analytics outbox.

use chrono::{SecondsFormat, Utc};
use rusqlite::{params, Transaction};
use serde::Serialize;
use sha2::{Digest, Sha256};

use super::Db;
use crate::telemetry_identity::TelemetryIdentity;

pub const MIGRATION_V18: &str = r#"
CREATE TABLE analytics_outbox (
  event_id TEXT PRIMARY KEY
    CHECK (length(event_id) = 64 AND event_id NOT GLOB '*[^0123456789abcdef]*'),
  event_name TEXT NOT NULL CHECK (event_name IN (
    'app_opened', 'auth_completed', 'traces_recorded', 'failure_promoted',
    'failure_opened', 'experiment_created', 'experiment_run_started',
    'experiment_run_completed', 'verification_started', 'verification_completed',
    'failure_resolved', 'failure_reopened', 'regression_started',
    'regression_completed', 'update_prompted', 'update_installed',
    'diagnostics_exported'
  )),
  distinct_id TEXT NOT NULL CHECK (length(distinct_id) = 36),
  attribution_kind TEXT NOT NULL CHECK (attribution_kind IN ('account', 'installation')),
  failure_id TEXT CHECK (
    failure_id IS NULL OR (
      length(failure_id) = 34
      AND substr(failure_id, 1, 8) = 'failure_'
      AND substr(failure_id, 9) NOT GLOB '*[^0123456789abcdefghjkmnpqrstvwxyz]*'
      AND event_name IN (
        'failure_promoted', 'failure_opened', 'experiment_created',
        'experiment_run_started', 'experiment_run_completed',
        'verification_started', 'verification_completed', 'failure_resolved',
        'failure_reopened', 'regression_started', 'regression_completed'
      )
    )
  ),
  actor_channel TEXT CHECK (actor_channel IN ('desktop', 'mcp', 'system')),
  manual_failure_marking INTEGER CHECK (manual_failure_marking IN (0, 1)),
  trace_count INTEGER CHECK (trace_count >= 0),
  span_count INTEGER CHECK (span_count >= 0),
  attempt_ordinal INTEGER CHECK (attempt_ordinal >= 1),
  outcome TEXT CHECK (outcome IN (
    'succeeded', 'failed', 'cancelled', 'skipped', 'blocked',
    'passed', 'inconclusive', 'fixed', 'reopened'
  )),
  duration_bucket TEXT CHECK (duration_bucket IN (
    'under_1s', 'under_10s', 'under_1m', 'under_5m', '5m_or_more'
  )),
  route TEXT CHECK (route IN (
    'failures', 'traces', 'tool_mocks', 'connections', 'appearance',
    'data_capture', 'privacy', 'auth', 'update', 'diagnostics', 'recovery'
  )),
  count_bucket TEXT CHECK (count_bucket IN (
    'zero', 'one', 'two_to_five', 'six_to_twenty', 'twenty_one_or_more'
  )),
  occurred_at TEXT NOT NULL,
  retry_count INTEGER NOT NULL DEFAULT 0 CHECK (retry_count >= 0),
  next_attempt_at TEXT NOT NULL,
  last_error_code TEXT CHECK (last_error_code IN ('transport', 'rate_limited', 'provider')),
  created_at TEXT NOT NULL
);

CREATE INDEX idx_analytics_outbox_due
  ON analytics_outbox(next_attempt_at, created_at);
"#;

const MAX_PENDING_EVENTS: i64 = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalyticsEventName {
    AppOpened,
    AuthCompleted,
    TracesRecorded,
    FailurePromoted,
    FailureOpened,
    ExperimentCreated,
    ExperimentRunStarted,
    ExperimentRunCompleted,
    VerificationStarted,
    VerificationCompleted,
    FailureResolved,
    FailureReopened,
    RegressionStarted,
    RegressionCompleted,
    UpdatePrompted,
    UpdateInstalled,
    DiagnosticsExported,
}

impl AnalyticsEventName {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AppOpened => "app_opened",
            Self::AuthCompleted => "auth_completed",
            Self::TracesRecorded => "traces_recorded",
            Self::FailurePromoted => "failure_promoted",
            Self::FailureOpened => "failure_opened",
            Self::ExperimentCreated => "experiment_created",
            Self::ExperimentRunStarted => "experiment_run_started",
            Self::ExperimentRunCompleted => "experiment_run_completed",
            Self::VerificationStarted => "verification_started",
            Self::VerificationCompleted => "verification_completed",
            Self::FailureResolved => "failure_resolved",
            Self::FailureReopened => "failure_reopened",
            Self::RegressionStarted => "regression_started",
            Self::RegressionCompleted => "regression_completed",
            Self::UpdatePrompted => "update_prompted",
            Self::UpdateInstalled => "update_installed",
            Self::DiagnosticsExported => "diagnostics_exported",
        }
    }
}

#[derive(Debug, Clone)]
pub struct AnalyticsEvent {
    pub name: AnalyticsEventName,
    pub dedupe_key: String,
    pub failure_id: Option<String>,
    pub actor_channel: Option<&'static str>,
    pub manual_failure_marking: Option<bool>,
    pub trace_count: Option<u64>,
    pub span_count: Option<u64>,
    pub attempt_ordinal: Option<u32>,
    pub outcome: Option<&'static str>,
    pub duration_bucket: Option<&'static str>,
    pub route: Option<&'static str>,
    pub count_bucket: Option<&'static str>,
}

impl AnalyticsEvent {
    pub fn new(name: AnalyticsEventName, dedupe_key: impl Into<String>) -> Self {
        Self {
            name,
            dedupe_key: dedupe_key.into(),
            failure_id: None,
            actor_channel: None,
            manual_failure_marking: None,
            trace_count: None,
            span_count: None,
            attempt_ordinal: None,
            outcome: None,
            duration_bucket: None,
            route: None,
            count_bucket: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AnalyticsOutboxRow {
    pub event_id: String,
    pub event_name: String,
    pub distinct_id: String,
    pub attribution_kind: String,
    pub failure_id: Option<String>,
    pub actor_channel: Option<String>,
    pub manual_failure_marking: Option<bool>,
    pub trace_count: Option<u64>,
    pub span_count: Option<u64>,
    pub attempt_ordinal: Option<u32>,
    pub outcome: Option<String>,
    pub duration_bucket: Option<String>,
    pub route: Option<String>,
    pub count_bucket: Option<String>,
    pub occurred_at: String,
    pub retry_count: u32,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalyticsOutboxHealth {
    pub pending: u64,
    pub retrying: u64,
    pub full: bool,
}

pub fn duration_bucket_between(started_at: &str, completed_at: &str) -> &'static str {
    let elapsed = chrono::DateTime::parse_from_rfc3339(completed_at)
        .ok()
        .zip(chrono::DateTime::parse_from_rfc3339(started_at).ok())
        .map(|(end, start)| (end - start).num_seconds().max(0))
        .unwrap_or(0);
    match elapsed {
        0 => "under_1s",
        1..=9 => "under_10s",
        10..=59 => "under_1m",
        60..=299 => "under_5m",
        _ => "5m_or_more",
    }
}

fn deterministic_event_id(identity: &TelemetryIdentity, event: &AnalyticsEvent) -> Option<String> {
    let distinct_id = identity.distinct_id()?;
    let mut digest = Sha256::new();
    digest.update(b"debrix-analytics-v1\0");
    digest.update(distinct_id.as_bytes());
    digest.update(b"\0");
    digest.update(event.name.as_str().as_bytes());
    digest.update(b"\0");
    digest.update(event.dedupe_key.as_bytes());
    Some(hex::encode(digest.finalize()))
}

fn append_in_transaction(
    tx: &Transaction<'_>,
    identity: &TelemetryIdentity,
    event: &AnalyticsEvent,
) -> Result<bool, rusqlite::Error> {
    let Some(distinct_id) = identity.distinct_id() else {
        return Ok(false);
    };
    let Some(event_id) = deterministic_event_id(identity, event) else {
        return Ok(false);
    };
    let pending: i64 = tx.query_row("SELECT COUNT(*) FROM analytics_outbox", [], |row| {
        row.get(0)
    })?;
    if pending >= MAX_PENDING_EVENTS {
        return Ok(false);
    }
    let now = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    let inserted = tx.execute(
        r#"
        INSERT OR IGNORE INTO analytics_outbox (
          event_id, event_name, distinct_id, attribution_kind, failure_id,
          actor_channel, manual_failure_marking, trace_count, span_count,
          attempt_ordinal, outcome, duration_bucket, route, count_bucket,
          occurred_at, next_attempt_at, created_at
        ) VALUES (
          ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14,
          ?15, ?15, ?15
        )
        "#,
        params![
            event_id,
            event.name.as_str(),
            distinct_id.to_string(),
            if identity.is_unattributed() {
                "installation"
            } else {
                "account"
            },
            event.failure_id,
            event.actor_channel,
            event.manual_failure_marking,
            event.trace_count,
            event.span_count,
            event.attempt_ordinal,
            event.outcome,
            event.duration_bucket,
            event.route,
            event.count_bucket,
            now,
        ],
    )?;
    Ok(inserted == 1)
}

impl Db {
    pub fn enqueue_analytics(&self, event: AnalyticsEvent) -> Result<bool, rusqlite::Error> {
        let identity = self.telemetry_identity();
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn.transaction()?;
        let inserted = append_in_transaction(&tx, &identity, &event)?;
        tx.commit()?;
        Ok(inserted)
    }

    pub(super) fn enqueue_analytics_tx(
        &self,
        tx: &Transaction<'_>,
        event: &AnalyticsEvent,
    ) -> Result<bool, rusqlite::Error> {
        append_in_transaction(tx, &self.telemetry_identity(), event)
    }

    pub fn due_analytics(&self, limit: u32) -> Result<Vec<AnalyticsOutboxRow>, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        let mut statement = conn.prepare(
            r#"
            SELECT event_id, event_name, distinct_id, attribution_kind, failure_id,
                   actor_channel, manual_failure_marking, trace_count, span_count,
                   attempt_ordinal, outcome, duration_bucket, route, count_bucket,
                   occurred_at, retry_count
            FROM analytics_outbox
            WHERE next_attempt_at <= strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
            ORDER BY created_at, event_id
            LIMIT ?1
            "#,
        )?;
        let rows = statement.query_map(params![limit], |row| {
            Ok(AnalyticsOutboxRow {
                event_id: row.get(0)?,
                event_name: row.get(1)?,
                distinct_id: row.get(2)?,
                attribution_kind: row.get(3)?,
                failure_id: row.get(4)?,
                actor_channel: row.get(5)?,
                manual_failure_marking: row.get(6)?,
                trace_count: row.get(7)?,
                span_count: row.get(8)?,
                attempt_ordinal: row.get(9)?,
                outcome: row.get(10)?,
                duration_bucket: row.get(11)?,
                route: row.get(12)?,
                count_bucket: row.get(13)?,
                occurred_at: row.get(14)?,
                retry_count: row.get(15)?,
            })
        })?;
        rows.collect()
    }

    pub fn accept_analytics(&self, event_id: &str) -> Result<(), rusqlite::Error> {
        self.conn.lock().expect("db lock").execute(
            "DELETE FROM analytics_outbox WHERE event_id = ?1",
            params![event_id],
        )?;
        Ok(())
    }

    pub fn retry_analytics(
        &self,
        event_id: &str,
        retry_count: u32,
        delay_seconds: u64,
        error_code: &'static str,
    ) -> Result<(), rusqlite::Error> {
        self.conn.lock().expect("db lock").execute(
            r#"
            UPDATE analytics_outbox
            SET retry_count = ?2,
                next_attempt_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', ?3),
                last_error_code = ?4
            WHERE event_id = ?1
            "#,
            params![
                event_id,
                retry_count,
                format!("+{delay_seconds} seconds"),
                error_code
            ],
        )?;
        Ok(())
    }

    pub fn purge_analytics(&self) -> Result<u64, rusqlite::Error> {
        let deleted = self
            .conn
            .lock()
            .expect("db lock")
            .execute("DELETE FROM analytics_outbox", [])?;
        Ok(deleted as u64)
    }

    pub fn analytics_outbox_health(&self) -> Result<AnalyticsOutboxHealth, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        conn.query_row(
            r#"
            SELECT COUNT(*), COALESCE(SUM(retry_count > 0), 0)
            FROM analytics_outbox
            "#,
            [],
            |row| {
                let pending: u64 = row.get(0)?;
                Ok(AnalyticsOutboxHealth {
                    pending,
                    retrying: row.get(1)?,
                    full: pending >= MAX_PENDING_EVENTS as u64,
                })
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{AnalyticsEvent, AnalyticsEventName};
    use crate::db::Db;
    use crate::telemetry_identity::TelemetryIdentityState;
    use tempfile::tempdir;
    use uuid::Uuid;

    fn configured_db() -> Db {
        let db = Db::open_in_memory().unwrap();
        db.configure_telemetry_identity(TelemetryIdentityState::new(Some(Uuid::new_v4())));
        db
    }

    #[test]
    fn deterministic_insert_id_deduplicates_without_forensic_source_ids() {
        let db = configured_db();
        let mut event = AnalyticsEvent::new(AnalyticsEventName::TracesRecorded, "batch-digest");
        event.trace_count = Some(2);
        event.span_count = Some(5);
        assert!(db.enqueue_analytics(event.clone()).unwrap());
        assert!(!db.enqueue_analytics(event).unwrap());
        let rows = db.due_analytics(10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].trace_count, Some(2));
        assert_eq!(rows[0].span_count, Some(5));
        assert_eq!(rows[0].event_id.len(), 64);
        assert!(!rows[0].event_id.contains("trace_"));
    }

    #[test]
    fn exact_failure_id_is_restricted_to_reviewed_failure_events() {
        let db = configured_db();
        let mut event = AnalyticsEvent::new(AnalyticsEventName::AppOpened, "bad-scope");
        event.failure_id = Some(crate::failures::FailureId::generate().as_str().to_string());
        assert!(!db.enqueue_analytics(event).unwrap());
        assert_eq!(db.analytics_outbox_health().unwrap().pending, 0);
    }

    #[test]
    fn outbox_survives_restart_until_provider_acceptance() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("debrix.db");
        let installation_id = Uuid::new_v4();
        {
            let db = Db::open(&path).unwrap();
            db.configure_telemetry_identity(TelemetryIdentityState::new(Some(installation_id)));
            assert!(db
                .enqueue_analytics(AnalyticsEvent::new(
                    AnalyticsEventName::AppOpened,
                    "session-1",
                ))
                .unwrap());
        }
        let reopened = Db::open(&path).unwrap();
        let row = reopened.due_analytics(1).unwrap().pop().unwrap();
        assert_eq!(row.distinct_id, installation_id.to_string());
        reopened.accept_analytics(&row.event_id).unwrap();
        assert_eq!(reopened.analytics_outbox_health().unwrap().pending, 0);
    }

    #[test]
    fn domain_rollback_also_rolls_back_analytics_row() {
        let db = configured_db();
        {
            let mut conn = db.conn.lock().unwrap();
            let tx = conn.transaction().unwrap();
            db.enqueue_analytics_tx(
                &tx,
                &AnalyticsEvent::new(AnalyticsEventName::AppOpened, "rolled-back"),
            )
            .unwrap();
        }
        assert_eq!(db.analytics_outbox_health().unwrap().pending, 0);
    }
}
