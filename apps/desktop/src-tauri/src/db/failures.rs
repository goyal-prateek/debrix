use std::collections::{BTreeMap, BTreeSet};

use rusqlite::{params, OptionalExtension, Transaction, TransactionBehavior};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::Db;
#[cfg(test)]
use super::PayloadUpsert;
use crate::failures::*;
use crate::payloads::{sha256_hex, BlobStore};
use crate::semconv;

pub(super) const MIGRATION_V8: &str = r#"
CREATE TABLE failures (
  display_number INTEGER PRIMARY KEY AUTOINCREMENT,
  id TEXT NOT NULL UNIQUE
    CHECK (length(id) = 34
      AND substr(id, 1, 8) = 'failure_'
      AND substr(id, 9) NOT GLOB '*[^0123456789abcdefghjkmnpqrstvwxyz]*'),
  title TEXT NOT NULL CHECK (length(trim(title)) BETWEEN 1 AND 200),
  status TEXT NOT NULL CHECK (status IN ('investigating', 'paused', 'dismissed')),
  owner_label TEXT CHECK (owner_label IS NULL OR length(trim(owner_label)) BETWEEN 1 AND 120),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  last_activity_at TEXT NOT NULL
);

CREATE INDEX idx_failures_status_activity ON failures(status, last_activity_at DESC, id DESC);
CREATE INDEX idx_failures_owner_activity ON failures(owner_label, last_activity_at DESC, id DESC);

CREATE TABLE failure_trace_links (
  id TEXT PRIMARY KEY,
  failure_id TEXT NOT NULL REFERENCES failures(id) ON DELETE CASCADE,
  role TEXT NOT NULL CHECK (role IN ('source', 'reproduction')),
  trace_id TEXT NOT NULL CHECK (length(trim(trace_id)) > 0),
  replay_session_id TEXT,
  created_at TEXT NOT NULL,
  CHECK (role = 'reproduction' OR replay_session_id IS NULL),
  UNIQUE (failure_id, role, trace_id)
);
CREATE UNIQUE INDEX uq_failure_one_source ON failure_trace_links(failure_id) WHERE role = 'source';
CREATE UNIQUE INDEX uq_source_trace_one_failure ON failure_trace_links(trace_id) WHERE role = 'source';
CREATE INDEX idx_failure_trace_links_trace ON failure_trace_links(trace_id, role);

CREATE TABLE failure_evidence_snapshots (
  id TEXT PRIMARY KEY,
  failure_id TEXT NOT NULL UNIQUE REFERENCES failures(id) ON DELETE CASCADE,
  source_trace_id TEXT NOT NULL,
  schema_version INTEGER NOT NULL CHECK (schema_version = 1),
  captured_at TEXT NOT NULL,
  completeness TEXT NOT NULL CHECK (completeness IN ('complete', 'partial')),
  partial_reasons_json TEXT NOT NULL
    CHECK (json_valid(partial_reasons_json) AND json_type(partial_reasons_json) = 'array'),
  digest_sha256 TEXT NOT NULL
    CHECK (length(digest_sha256) = 64 AND digest_sha256 NOT GLOB '*[^0123456789abcdef]*'),
  span_count INTEGER NOT NULL CHECK (span_count >= 0),
  attribute_count INTEGER NOT NULL CHECK (attribute_count >= 0),
  event_count INTEGER NOT NULL CHECK (event_count >= 0),
  payload_count INTEGER NOT NULL CHECK (payload_count >= 0),
  CHECK ((completeness = 'complete' AND json_array_length(partial_reasons_json) = 0)
      OR (completeness = 'partial' AND json_array_length(partial_reasons_json) > 0))
);

CREATE TABLE failure_evidence_traces (
  snapshot_id TEXT PRIMARY KEY REFERENCES failure_evidence_snapshots(id) ON DELETE CASCADE,
  trace_id TEXT NOT NULL,
  service_name TEXT,
  agent_name TEXT,
  started_at_ns INTEGER,
  ended_at_ns INTEGER,
  reported_span_count INTEGER NOT NULL CHECK (reported_span_count >= 0),
  has_otel_error INTEGER NOT NULL CHECK (has_otel_error IN (0, 1)),
  manual_failed INTEGER NOT NULL CHECK (manual_failed IN (0, 1))
);

CREATE TABLE failure_evidence_spans (
  snapshot_id TEXT NOT NULL REFERENCES failure_evidence_snapshots(id) ON DELETE CASCADE,
  span_id TEXT NOT NULL,
  parent_span_id TEXT,
  name TEXT NOT NULL,
  kind INTEGER NOT NULL,
  debrix_kind TEXT,
  status_code INTEGER NOT NULL,
  status_message TEXT,
  start_time_unix_nano INTEGER NOT NULL,
  end_time_unix_nano INTEGER NOT NULL,
  service_name TEXT,
  PRIMARY KEY (snapshot_id, span_id)
);
CREATE INDEX idx_failure_evidence_spans_time
  ON failure_evidence_spans(snapshot_id, start_time_unix_nano, span_id);

CREATE TABLE failure_evidence_attributes (
  snapshot_id TEXT NOT NULL,
  span_id TEXT NOT NULL,
  ordinal INTEGER NOT NULL CHECK (ordinal >= 0),
  key TEXT NOT NULL,
  value TEXT NOT NULL,
  PRIMARY KEY (snapshot_id, span_id, ordinal),
  FOREIGN KEY (snapshot_id, span_id)
    REFERENCES failure_evidence_spans(snapshot_id, span_id) ON DELETE CASCADE
);
CREATE INDEX idx_failure_evidence_attributes_key
  ON failure_evidence_attributes(snapshot_id, key, span_id);

CREATE TABLE failure_evidence_events (
  snapshot_id TEXT NOT NULL,
  span_id TEXT NOT NULL,
  ordinal INTEGER NOT NULL CHECK (ordinal >= 0),
  name TEXT NOT NULL,
  time_unix_nano INTEGER NOT NULL,
  attributes_json TEXT CHECK (attributes_json IS NULL OR json_valid(attributes_json)),
  PRIMARY KEY (snapshot_id, span_id, ordinal),
  FOREIGN KEY (snapshot_id, span_id)
    REFERENCES failure_evidence_spans(snapshot_id, span_id) ON DELETE CASCADE
);
CREATE INDEX idx_failure_evidence_events_time
  ON failure_evidence_events(snapshot_id, time_unix_nano, span_id);

CREATE TABLE failure_evidence_payload_pins (
  snapshot_id TEXT NOT NULL REFERENCES failure_evidence_snapshots(id) ON DELETE CASCADE,
  sha256 TEXT NOT NULL REFERENCES payloads(sha256) ON DELETE RESTRICT,
  kind TEXT,
  service_name TEXT,
  agent_name TEXT,
  bytes INTEGER NOT NULL CHECK (bytes >= 0),
  original_bytes INTEGER CHECK (original_bytes IS NULL OR original_bytes >= 0),
  truncated INTEGER NOT NULL CHECK (truncated IN (0, 1)),
  PRIMARY KEY (snapshot_id, sha256)
);
CREATE INDEX idx_failure_payload_pins_sha ON failure_evidence_payload_pins(sha256);

CREATE TABLE failure_notes (
  id TEXT PRIMARY KEY,
  failure_id TEXT NOT NULL REFERENCES failures(id) ON DELETE CASCADE,
  body TEXT NOT NULL CHECK (length(trim(body)) BETWEEN 1 AND 50000),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE TABLE failure_hypotheses (
  id TEXT PRIMARY KEY,
  failure_id TEXT NOT NULL REFERENCES failures(id) ON DELETE CASCADE,
  statement TEXT NOT NULL CHECK (length(trim(statement)) BETWEEN 1 AND 50000),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE TABLE failure_experiment_plans (
  id TEXT PRIMARY KEY,
  failure_id TEXT NOT NULL REFERENCES failures(id) ON DELETE CASCADE,
  description TEXT NOT NULL CHECK (length(trim(description)) BETWEEN 1 AND 50000),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE INDEX idx_failure_notes_parent ON failure_notes(failure_id, created_at, id);
CREATE INDEX idx_failure_hypotheses_parent ON failure_hypotheses(failure_id, created_at, id);
CREATE INDEX idx_failure_experiment_plans_parent
  ON failure_experiment_plans(failure_id, created_at, id);

CREATE TABLE failure_activity (
  id TEXT PRIMARY KEY,
  failure_id TEXT NOT NULL REFERENCES failures(id) ON DELETE CASCADE,
  sequence INTEGER NOT NULL CHECK (sequence >= 1),
  event_kind TEXT NOT NULL CHECK (event_kind IN (
    'failure_created', 'failure_updated',
    'note_created', 'note_updated', 'note_deleted',
    'hypothesis_created', 'hypothesis_updated', 'hypothesis_deleted',
    'experiment_plan_created', 'experiment_plan_updated', 'experiment_plan_deleted',
    'trace_link_created', 'trace_link_deleted'
  )),
  subject_type TEXT NOT NULL CHECK (subject_type IN (
    'failure', 'note', 'hypothesis', 'experiment_plan', 'trace_link'
  )),
  subject_id TEXT NOT NULL,
  before_json TEXT CHECK (before_json IS NULL OR json_valid(before_json)),
  after_json TEXT CHECK (after_json IS NULL OR json_valid(after_json)),
  actor_kind TEXT NOT NULL CHECK (actor_kind IN ('desktop_user', 'ide_agent', 'system')),
  actor_label TEXT NOT NULL CHECK (length(trim(actor_label)) BETWEEN 1 AND 200),
  occurred_at TEXT NOT NULL,
  CHECK (before_json IS NOT NULL OR after_json IS NOT NULL),
  UNIQUE (failure_id, sequence)
);
CREATE INDEX idx_failure_activity_parent ON failure_activity(failure_id, sequence DESC);

CREATE TRIGGER failure_evidence_snapshots_no_update BEFORE UPDATE ON failure_evidence_snapshots
BEGIN SELECT RAISE(ABORT, 'immutable failure evidence'); END;
CREATE TRIGGER failure_evidence_traces_no_update BEFORE UPDATE ON failure_evidence_traces
BEGIN SELECT RAISE(ABORT, 'immutable failure evidence'); END;
CREATE TRIGGER failure_evidence_spans_no_update BEFORE UPDATE ON failure_evidence_spans
BEGIN SELECT RAISE(ABORT, 'immutable failure evidence'); END;
CREATE TRIGGER failure_evidence_attributes_no_update BEFORE UPDATE ON failure_evidence_attributes
BEGIN SELECT RAISE(ABORT, 'immutable failure evidence'); END;
CREATE TRIGGER failure_evidence_events_no_update BEFORE UPDATE ON failure_evidence_events
BEGIN SELECT RAISE(ABORT, 'immutable failure evidence'); END;
CREATE TRIGGER failure_evidence_payload_pins_no_update BEFORE UPDATE ON failure_evidence_payload_pins
BEGIN SELECT RAISE(ABORT, 'immutable failure evidence'); END;
CREATE TRIGGER failure_activity_no_update BEFORE UPDATE ON failure_activity
BEGIN SELECT RAISE(ABORT, 'append-only failure activity'); END;

CREATE TRIGGER failure_evidence_snapshots_no_delete BEFORE DELETE ON failure_evidence_snapshots
WHEN debrix_failure_aggregate_delete_authorized() != 1
BEGIN SELECT RAISE(ABORT, 'immutable failure evidence'); END;
CREATE TRIGGER failure_evidence_traces_no_delete BEFORE DELETE ON failure_evidence_traces
WHEN debrix_failure_aggregate_delete_authorized() != 1
BEGIN SELECT RAISE(ABORT, 'immutable failure evidence'); END;
CREATE TRIGGER failure_evidence_spans_no_delete BEFORE DELETE ON failure_evidence_spans
WHEN debrix_failure_aggregate_delete_authorized() != 1
BEGIN SELECT RAISE(ABORT, 'immutable failure evidence'); END;
CREATE TRIGGER failure_evidence_attributes_no_delete BEFORE DELETE ON failure_evidence_attributes
WHEN debrix_failure_aggregate_delete_authorized() != 1
BEGIN SELECT RAISE(ABORT, 'immutable failure evidence'); END;
CREATE TRIGGER failure_evidence_events_no_delete BEFORE DELETE ON failure_evidence_events
WHEN debrix_failure_aggregate_delete_authorized() != 1
BEGIN SELECT RAISE(ABORT, 'immutable failure evidence'); END;
CREATE TRIGGER failure_evidence_payload_pins_no_delete BEFORE DELETE ON failure_evidence_payload_pins
WHEN debrix_failure_aggregate_delete_authorized() != 1
BEGIN SELECT RAISE(ABORT, 'immutable failure evidence'); END;
CREATE TRIGGER failure_activity_no_delete BEFORE DELETE ON failure_activity
WHEN debrix_failure_aggregate_delete_authorized() != 1
BEGIN SELECT RAISE(ABORT, 'append-only failure activity'); END;
"#;

#[derive(Debug, Clone)]
struct SourceSpan {
    span_id: String,
    parent_span_id: Option<String>,
    name: String,
    kind: i64,
    debrix_kind: Option<String>,
    status_code: i64,
    status_message: Option<String>,
    start_time_unix_nano: i64,
    end_time_unix_nano: i64,
    service_name: Option<String>,
    attributes: Vec<(i64, String, String)>,
    events: Vec<(i64, String, i64, Option<Value>)>,
}

#[derive(Debug, Clone)]
struct SourceEvidence {
    trace: EvidenceTrace,
    spans: Vec<SourceSpan>,
    payloads: Vec<EvidencePayloadPin>,
    completeness: EvidenceCompleteness,
    partial_reasons: Vec<String>,
}

fn validate_span_relationships(
    spans: &[SourceSpan],
    component: &str,
) -> Result<(), FailureServiceError> {
    let parents = spans
        .iter()
        .map(|span| (span.span_id.as_str(), span.parent_span_id.as_deref()))
        .collect::<BTreeMap<_, _>>();
    for span in spans {
        let mut visited = BTreeSet::from([span.span_id.as_str()]);
        let mut parent = span.parent_span_id.as_deref();
        while let Some(parent_id) = parent.filter(|id| !id.is_empty()) {
            if !visited.insert(parent_id) {
                return Err(FailureServiceError::evidence_corrupt(
                    component,
                    &span.span_id,
                    "span parent relationship contains a cycle",
                ));
            }
            parent = parents.get(parent_id).copied().ok_or_else(|| {
                FailureServiceError::evidence_corrupt(
                    component,
                    &span.span_id,
                    "span parent is missing from the source trace",
                )
            })?;
        }
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CanonicalManifest {
    schema: &'static str,
    schema_version: i64,
    trace: CanonicalTrace,
    spans: Vec<CanonicalSpan>,
    attributes: Vec<CanonicalAttribute>,
    events: Vec<CanonicalEvent>,
    payloads: Vec<CanonicalPayload>,
    completeness: &'static str,
    partial_reasons: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CanonicalTrace {
    trace_id: String,
    service_name: Option<String>,
    agent_name: Option<String>,
    started_at_ns: Option<String>,
    ended_at_ns: Option<String>,
    reported_span_count: i64,
    has_otel_error: bool,
    manual_failed: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CanonicalSpan {
    span_id: String,
    parent_span_id: Option<String>,
    name: String,
    kind: i64,
    debrix_kind: Option<String>,
    status_code: i64,
    status_message: Option<String>,
    start_time_unix_nano: String,
    end_time_unix_nano: String,
    service_name: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CanonicalAttribute {
    span_id: String,
    key: String,
    value: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CanonicalEvent {
    span_id: String,
    name: String,
    time_unix_nano: String,
    attributes: Option<Value>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CanonicalPayload {
    sha256: String,
    kind: Option<String>,
    service_name: Option<String>,
    agent_name: Option<String>,
    bytes: String,
    original_bytes: Option<String>,
    truncated: bool,
}

fn canonicalize_json(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let sorted: BTreeMap<String, Value> = map
                .into_iter()
                .map(|(key, value)| (key, canonicalize_json(value)))
                .collect();
            Value::Object(sorted.into_iter().collect())
        }
        Value::Array(values) => Value::Array(values.into_iter().map(canonicalize_json).collect()),
        other => other,
    }
}

fn evidence_digest(source: &SourceEvidence) -> Result<String, FailureServiceError> {
    let mut spans = source
        .spans
        .iter()
        .map(|span| CanonicalSpan {
            span_id: span.span_id.clone(),
            parent_span_id: span.parent_span_id.clone(),
            name: span.name.clone(),
            kind: span.kind,
            debrix_kind: span.debrix_kind.clone(),
            status_code: span.status_code,
            status_message: span.status_message.clone(),
            start_time_unix_nano: span.start_time_unix_nano.to_string(),
            end_time_unix_nano: span.end_time_unix_nano.to_string(),
            service_name: span.service_name.clone(),
        })
        .collect::<Vec<_>>();
    spans.sort_by(|a, b| a.span_id.cmp(&b.span_id));

    let mut attributes = source
        .spans
        .iter()
        .flat_map(|span| {
            span.attributes
                .iter()
                .map(|(_, key, value)| CanonicalAttribute {
                    span_id: span.span_id.clone(),
                    key: key.clone(),
                    value: value.clone(),
                })
        })
        .collect::<Vec<_>>();
    attributes.sort_by(|a, b| (&a.span_id, &a.key, &a.value).cmp(&(&b.span_id, &b.key, &b.value)));

    let mut events = source
        .spans
        .iter()
        .flat_map(|span| {
            span.events.iter().map(|(_, name, time, attributes)| {
                (
                    span.span_id.clone(),
                    name.clone(),
                    *time,
                    attributes.clone().map(canonicalize_json),
                )
            })
        })
        .collect::<Vec<_>>();
    events.sort_by(|a, b| {
        let aa = serde_json::to_string(&a.3).unwrap_or_default();
        let bb = serde_json::to_string(&b.3).unwrap_or_default();
        (&a.0, a.2, &a.1, aa).cmp(&(&b.0, b.2, &b.1, bb))
    });
    let events = events
        .into_iter()
        .map(|(span_id, name, time, attributes)| CanonicalEvent {
            span_id,
            name,
            time_unix_nano: time.to_string(),
            attributes,
        })
        .collect();

    let mut payloads = source
        .payloads
        .iter()
        .map(|payload| CanonicalPayload {
            sha256: payload.sha256.clone(),
            kind: payload.kind.clone(),
            service_name: payload.service_name.clone(),
            agent_name: payload.agent_name.clone(),
            bytes: payload.bytes.to_string(),
            original_bytes: payload.original_bytes.map(|value| value.to_string()),
            truncated: payload.truncated,
        })
        .collect::<Vec<_>>();
    payloads.sort_by(|a, b| a.sha256.cmp(&b.sha256));

    let manifest = CanonicalManifest {
        schema: EVIDENCE_SCHEMA,
        schema_version: EVIDENCE_SCHEMA_VERSION,
        trace: CanonicalTrace {
            trace_id: source.trace.trace_id.clone(),
            service_name: source.trace.service_name.clone(),
            agent_name: source.trace.agent_name.clone(),
            started_at_ns: source.trace.started_at_ns.map(|value| value.to_string()),
            ended_at_ns: source.trace.ended_at_ns.map(|value| value.to_string()),
            reported_span_count: source.trace.reported_span_count,
            has_otel_error: source.trace.has_otel_error,
            manual_failed: source.trace.manual_failed,
        },
        spans,
        attributes,
        events,
        payloads,
        completeness: source.completeness.as_str(),
        partial_reasons: source.partial_reasons.clone(),
    };
    let bytes = serde_json::to_vec(&manifest)
        .map_err(|_| FailureServiceError::internal("serialize_evidence_manifest", false))?;
    Ok(hex::encode(Sha256::digest(bytes)))
}

pub(super) fn db_error(
    operation: &'static str,
) -> impl FnOnce(rusqlite::Error) -> FailureServiceError {
    move |error| {
        let retryable = matches!(
            error,
            rusqlite::Error::SqliteFailure(ref code, _)
                if matches!(
                    code.code,
                    rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
                )
        );
        eprintln!("[debrix/failures] {operation}: {error}");
        FailureServiceError::internal(operation, retryable)
    }
}

pub(super) fn read_failure(
    tx: &Transaction<'_>,
    failure_id: &FailureId,
) -> Result<Option<Failure>, FailureServiceError> {
    let failure = tx
        .query_row(
            r#"
        SELECT id, display_number, title, status, owner_label, version,
               created_at, updated_at, last_activity_at
        FROM failures WHERE id = ?1
        "#,
            params![failure_id.as_str()],
            |row| {
                let id: String = row.get(0)?;
                let status: String = row.get(3)?;
                Ok((
                    id,
                    row.get(1)?,
                    row.get(2)?,
                    status,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                    row.get(8)?,
                ))
            },
        )
        .optional()
        .map_err(db_error("read_failure"))?
        .map(
            |(
                id,
                display_number,
                title,
                status,
                owner_label,
                version,
                created_at,
                updated_at,
                last_activity_at,
            )| {
                Ok(Failure {
                    id: FailureId::parse(id)?,
                    display_number,
                    title,
                    status: FailureStatus::from_stored(&status)?,
                    owner_label,
                    version,
                    created_at,
                    updated_at,
                    last_activity_at,
                    outcome_contract_state: OutcomeContractState::NotDefined,
                })
            },
        )
        .transpose()?;
    failure
        .map(|mut failure| {
            failure.outcome_contract_state =
                super::verification::read_outcome_contract_state(tx, failure_id)?;
            Ok(failure)
        })
        .transpose()
}

fn source_failure_id(
    tx: &Transaction<'_>,
    trace_id: &str,
) -> Result<Option<FailureId>, FailureServiceError> {
    tx.query_row(
        "SELECT failure_id FROM failure_trace_links WHERE role = 'source' AND trace_id = ?1",
        params![trace_id],
        |row| row.get::<_, String>(0),
    )
    .optional()
    .map_err(db_error("find_promoted_trace"))?
    .map(FailureId::parse)
    .transpose()
}

fn read_snapshot_summary(
    tx: &Transaction<'_>,
    failure_id: &FailureId,
) -> Result<Option<EvidenceSnapshotSummary>, FailureServiceError> {
    tx.query_row(
        r#"
        SELECT id, source_trace_id, schema_version, captured_at, completeness,
               partial_reasons_json, digest_sha256, span_count, attribute_count,
               event_count, payload_count
        FROM failure_evidence_snapshots WHERE failure_id = ?1
        "#,
        params![failure_id.as_str()],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, i64>(7)?,
                row.get::<_, i64>(8)?,
                row.get::<_, i64>(9)?,
                row.get::<_, i64>(10)?,
            ))
        },
    )
    .optional()
    .map_err(db_error("read_failure_snapshot"))?
    .map(
        |(
            id,
            source_trace_id,
            schema_version,
            captured_at,
            completeness,
            partial_reasons_json,
            digest_sha256,
            span_count,
            attribute_count,
            event_count,
            payload_count,
        )| {
            let partial_reasons: Vec<String> = serde_json::from_str(&partial_reasons_json)
                .map_err(|_| {
                    FailureServiceError::evidence_corrupt(
                        "snapshot",
                        &id,
                        "partial reason JSON is invalid",
                    )
                })?;
            Ok(EvidenceSnapshotSummary {
                id,
                source_trace_id,
                schema_version,
                captured_at,
                completeness: EvidenceCompleteness::from_stored(&completeness)?,
                partial_reasons,
                digest_sha256,
                span_count,
                attribute_count,
                event_count,
                payload_count,
            })
        },
    )
    .transpose()
}

fn next_activity_sequence(
    tx: &Transaction<'_>,
    failure_id: &FailureId,
) -> Result<i64, FailureServiceError> {
    tx.query_row(
        "SELECT COALESCE(MAX(sequence), 0) + 1 FROM failure_activity WHERE failure_id = ?1",
        params![failure_id.as_str()],
        |row| row.get(0),
    )
    .map_err(db_error("allocate_failure_activity"))
}

pub(super) struct ActivityAppend<'a> {
    pub(super) event_kind: &'a str,
    pub(super) subject_type: &'a str,
    pub(super) subject_id: &'a str,
    pub(super) before: Option<&'a Value>,
    pub(super) after: Option<&'a Value>,
    pub(super) actor: &'a MutationActor,
    pub(super) occurred_at: &'a str,
}

pub(super) fn append_activity(
    tx: &Transaction<'_>,
    failure_id: &FailureId,
    entry: ActivityAppend<'_>,
) -> Result<ActivityRevision, FailureServiceError> {
    let sequence = next_activity_sequence(tx, failure_id)?;
    let id = generate_prefixed_id("activity");
    let before_json = entry
        .before
        .map(serde_json::to_string)
        .transpose()
        .map_err(|_| FailureServiceError::internal("serialize_activity", false))?;
    let after_json = entry
        .after
        .map(serde_json::to_string)
        .transpose()
        .map_err(|_| FailureServiceError::internal("serialize_activity", false))?;
    tx.execute(
        r#"
        INSERT INTO failure_activity (
          id, failure_id, sequence, event_kind, subject_type, subject_id,
          before_json, after_json, actor_kind, actor_label, occurred_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
        "#,
        params![
            id,
            failure_id.as_str(),
            sequence,
            entry.event_kind,
            entry.subject_type,
            entry.subject_id,
            before_json,
            after_json,
            entry.actor.kind.as_str(),
            entry.actor.label,
            entry.occurred_at,
        ],
    )
    .map_err(db_error("append_failure_activity"))?;
    Ok(ActivityRevision {
        id,
        failure_id: failure_id.clone(),
        sequence,
        event_kind: entry.event_kind.to_owned(),
        subject_type: entry.subject_type.to_owned(),
        subject_id: entry.subject_id.to_owned(),
        before: entry.before.cloned(),
        after: entry.after.cloned(),
        actor: entry.actor.clone(),
        occurred_at: entry.occurred_at.to_owned(),
    })
}

fn capture_source_evidence(
    tx: &Transaction<'_>,
    blobs: &BlobStore,
    trace_id: &str,
) -> Result<(SourceEvidence, String), FailureServiceError> {
    let trace_row = tx
        .query_row(
            r#"
            SELECT service_name, started_at_ns, ended_at_ns, span_count, manual_failed
            FROM traces WHERE trace_id = ?1
            "#,
            params![trace_id],
            |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, Option<i64>>(1)?,
                    row.get::<_, Option<i64>>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, i64>(4)? != 0,
                ))
            },
        )
        .optional()
        .map_err(db_error("read_promotion_trace"))?
        .ok_or_else(|| FailureServiceError::trace_not_found(trace_id))?;

    let mut stmt = tx
        .prepare(
            r#"
            SELECT span_id, parent_span_id, name, kind, debrix_kind, status_code,
                   status_message, start_time_unix_nano, end_time_unix_nano, service_name
            FROM spans WHERE trace_id = ?1
            ORDER BY span_id
            "#,
        )
        .map_err(db_error("read_promotion_spans"))?;
    let mut spans = stmt
        .query_map(params![trace_id], |row| {
            Ok(SourceSpan {
                span_id: row.get(0)?,
                parent_span_id: row.get(1)?,
                name: row.get(2)?,
                kind: row.get(3)?,
                debrix_kind: row.get(4)?,
                status_code: row.get(5)?,
                status_message: row.get(6)?,
                start_time_unix_nano: row.get(7)?,
                end_time_unix_nano: row.get(8)?,
                service_name: row.get(9)?,
                attributes: vec![],
                events: vec![],
            })
        })
        .map_err(db_error("read_promotion_spans"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error("read_promotion_spans"))?;
    drop(stmt);

    for span in &mut spans {
        let mut attrs = tx
            .prepare(
                "SELECT id, key, value FROM attributes WHERE span_id = ?1 ORDER BY key, value, id",
            )
            .map_err(db_error("read_promotion_attributes"))?;
        span.attributes = attrs
            .query_map(params![span.span_id], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .map_err(db_error("read_promotion_attributes"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error("read_promotion_attributes"))?;

        let mut events = tx
            .prepare(
                "SELECT id, name, time_unix_nano, attributes_json FROM events WHERE span_id = ?1",
            )
            .map_err(db_error("read_promotion_events"))?;
        let raw_events = events
            .query_map(params![span.span_id], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, Option<String>>(3)?,
                ))
            })
            .map_err(db_error("read_promotion_events"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error("read_promotion_events"))?;
        span.events = raw_events
            .into_iter()
            .map(|(id, name, time, raw)| {
                let parsed = raw
                    .map(|raw| {
                        serde_json::from_str::<Value>(&raw)
                            .map(canonicalize_json)
                            .map_err(|_| {
                                FailureServiceError::evidence_corrupt(
                                    "event",
                                    &id.to_string(),
                                    "event attribute JSON is invalid",
                                )
                            })
                    })
                    .transpose()?;
                Ok((id, name, time, parsed))
            })
            .collect::<Result<Vec<_>, FailureServiceError>>()?;
        span.events.sort_by(|a, b| {
            let aa = serde_json::to_string(&a.3).unwrap_or_default();
            let bb = serde_json::to_string(&b.3).unwrap_or_default();
            (a.2, &a.1, aa, a.0).cmp(&(b.2, &b.1, bb, b.0))
        });
    }
    validate_span_relationships(&spans, "trace_relationship")?;

    let has_otel_error = spans.iter().any(|span| span.status_code == 2);
    if !has_otel_error && !trace_row.4 {
        return Err(FailureServiceError::trace_not_failed(trace_id));
    }
    let mut roots = spans
        .iter()
        .filter(|span| span.parent_span_id.as_deref().unwrap_or("").is_empty())
        .collect::<Vec<_>>();
    roots.sort_by(|a, b| {
        (a.start_time_unix_nano, &a.span_id).cmp(&(b.start_time_unix_nano, &b.span_id))
    });
    let root = roots
        .first()
        .copied()
        .ok_or_else(|| FailureServiceError::trace_in_flight(trace_id, None))?;
    if root.start_time_unix_nano <= 0 || root.end_time_unix_nano <= root.start_time_unix_nano {
        return Err(FailureServiceError::trace_in_flight(
            trace_id,
            Some(&root.span_id),
        ));
    }

    let agent_name = spans
        .iter()
        .flat_map(|span| {
            span.attributes
                .iter()
                .filter(|(_, key, _)| key == semconv::attr::AGENT_NAME)
                .map(move |(id, _, value)| {
                    (span.start_time_unix_nano, span.span_id.as_str(), *id, value)
                })
        })
        .min_by(|a, b| (a.0, a.1, a.2).cmp(&(b.0, b.1, b.2)))
        .map(|(_, _, _, value)| value.trim().to_string())
        .filter(|value| !value.is_empty());

    let title = [
        root.status_message.as_deref(),
        Some(root.name.as_str()),
        agent_name.as_deref(),
        trace_row.0.as_deref().or(root.service_name.as_deref()),
        Some("Untitled failure"),
    ]
    .into_iter()
    .flatten()
    .map(str::trim)
    .find(|value| !value.is_empty())
    .unwrap_or("Untitled failure");
    let title = cap_chars(title, 200);

    let mut payload_shas = BTreeSet::new();
    let mut refs = tx
        .prepare("SELECT DISTINCT sha256 FROM payload_refs WHERE trace_id = ?1")
        .map_err(db_error("read_promotion_payload_refs"))?;
    for sha in refs
        .query_map(params![trace_id], |row| row.get::<_, String>(0))
        .map_err(db_error("read_promotion_payload_refs"))?
    {
        payload_shas.insert(sha.map_err(db_error("read_promotion_payload_refs"))?);
    }
    for span in &spans {
        for (_, key, value) in &span.attributes {
            if key == semconv::attr::MESSAGES_BLOB_REF || key == semconv::attr::RESPONSE_BLOB_REF {
                let Some(sha) = value.trim().strip_prefix("sha256:") else {
                    return Err(FailureServiceError::evidence_corrupt(
                        "payload_ref",
                        value,
                        "blob reference must use sha256:<lowercase-hex>",
                    ));
                };
                if sha.len() != 64
                    || !sha
                        .bytes()
                        .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
                {
                    return Err(FailureServiceError::evidence_corrupt(
                        "payload_ref",
                        value,
                        "blob reference has an invalid SHA-256",
                    ));
                }
                payload_shas.insert(sha.to_string());
            }
        }
    }

    let mut payloads = Vec::new();
    let mut partial_reasons = Vec::new();
    for sha in payload_shas {
        let meta = tx
            .query_row(
                r#"
                SELECT kind, service_name, agent_name, bytes, original_bytes, truncated
                FROM payloads WHERE sha256 = ?1
                "#,
                params![sha],
                |row| {
                    Ok(EvidencePayloadPin {
                        sha256: sha.clone(),
                        kind: row.get(0)?,
                        service_name: row.get(1)?,
                        agent_name: row.get(2)?,
                        bytes: row.get(3)?,
                        original_bytes: row.get(4)?,
                        truncated: row.get::<_, i64>(5)? != 0,
                    })
                },
            )
            .optional()
            .map_err(db_error("read_promotion_payload"))?
            .ok_or_else(|| {
                FailureServiceError::evidence_corrupt(
                    "payload",
                    &sha,
                    "referenced payload row is missing",
                )
            })?;
        let bytes = blobs.read_uncompressed(&sha).map_err(|_| {
            FailureServiceError::evidence_corrupt(
                "payload",
                &sha,
                "referenced payload blob is unreadable or missing",
            )
        })?;
        if sha256_hex(&bytes) != sha {
            return Err(FailureServiceError::evidence_corrupt(
                "payload",
                &sha,
                "payload content hash does not match its reference",
            ));
        }
        if bytes.len() as i64 != meta.bytes {
            return Err(FailureServiceError::evidence_corrupt(
                "payload",
                &sha,
                "payload byte metadata does not match the blob",
            ));
        }
        if meta.truncated {
            partial_reasons.push(format!("payload_truncated:{sha}"));
        }
        payloads.push(meta);
    }
    payloads.sort_by(|a, b| a.sha256.cmp(&b.sha256));
    partial_reasons.sort();
    let completeness = if partial_reasons.is_empty() {
        EvidenceCompleteness::Complete
    } else {
        EvidenceCompleteness::Partial
    };

    Ok((
        SourceEvidence {
            trace: EvidenceTrace {
                trace_id: trace_id.to_string(),
                service_name: trace_row.0,
                agent_name,
                started_at_ns: trace_row.1,
                ended_at_ns: trace_row.2,
                reported_span_count: trace_row.3.max(0),
                has_otel_error,
                manual_failed: trace_row.4,
            },
            spans,
            payloads,
            completeness,
            partial_reasons,
        },
        title,
    ))
}

impl Db {
    pub fn promote_trace_to_failure(
        &self,
        blobs: &BlobStore,
        input: PromoteTraceInput,
        actor: MutationActor,
    ) -> Result<PromoteTraceResult, FailureServiceError> {
        let trace_id = input.trace_id.trim();
        if trace_id.is_empty() {
            return Err(FailureServiceError::validation(
                "traceId",
                "must not be empty",
            ));
        }
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_promote_trace"))?;

        if let Some(failure_id) = source_failure_id(&tx, trace_id)? {
            let failure = read_failure(&tx, &failure_id)?.ok_or_else(|| {
                FailureServiceError::evidence_corrupt(
                    "trace_link",
                    trace_id,
                    "source link references a missing Failure",
                )
            })?;
            let snapshot = read_snapshot_summary(&tx, &failure_id)?.ok_or_else(|| {
                FailureServiceError::evidence_corrupt(
                    "snapshot",
                    failure_id.as_str(),
                    "promoted Failure has no snapshot",
                )
            })?;
            tx.commit().map_err(db_error("commit_existing_promotion"))?;
            return Ok(PromoteTraceResult {
                failure,
                snapshot,
                already_existed: true,
            });
        }

        let manual_failure_marking = if input.mark_failed_if_needed {
            tx.execute(
                r#"
                UPDATE traces
                SET manual_failed = 1
                WHERE trace_id = ?1
                  AND manual_failed = 0
                  AND NOT EXISTS (
                    SELECT 1 FROM spans
                    WHERE spans.trace_id = traces.trace_id AND status_code = 2
                  )
                "#,
                params![trace_id],
            )
            .map_err(db_error("mark_trace_failed_for_promotion"))?
                == 1
        } else {
            false
        };

        let (source, title) = capture_source_evidence(&tx, blobs, trace_id)?;

        let now = now_rfc3339_millis();
        let failure_id = FailureId::generate();
        let snapshot_id = generate_prefixed_id("snapshot");
        let link_id = generate_prefixed_id("link");
        let digest = evidence_digest(&source)?;
        let span_count = source.spans.len() as i64;
        let attribute_count = source
            .spans
            .iter()
            .map(|span| span.attributes.len() as i64)
            .sum::<i64>();
        let event_count = source
            .spans
            .iter()
            .map(|span| span.events.len() as i64)
            .sum::<i64>();
        let payload_count = source.payloads.len() as i64;
        let partial_reasons_json = serde_json::to_string(&source.partial_reasons)
            .map_err(|_| FailureServiceError::internal("serialize_partial_reasons", false))?;

        tx.execute(
            r#"
            INSERT INTO failures (
              id, title, status, owner_label, version, created_at, updated_at, last_activity_at
            ) VALUES (?1, ?2, 'investigating', NULL, 1, ?3, ?3, ?3)
            "#,
            params![failure_id.as_str(), title, now],
        )
        .map_err(db_error("insert_failure"))?;
        let display_number = tx.last_insert_rowid();
        let failure = Failure {
            id: failure_id.clone(),
            display_number,
            title,
            status: FailureStatus::Investigating,
            owner_label: None,
            version: 1,
            created_at: now.clone(),
            updated_at: now.clone(),
            last_activity_at: now.clone(),
            outcome_contract_state: OutcomeContractState::NotDefined,
        };
        let source_link = FailureTraceLink {
            id: link_id.clone(),
            failure_id: failure_id.clone(),
            role: TraceLinkRole::Source,
            trace_id: trace_id.to_string(),
            replay_session_id: None,
            created_at: now.clone(),
        };
        tx.execute(
            r#"
            INSERT INTO failure_trace_links
              (id, failure_id, role, trace_id, replay_session_id, created_at)
            VALUES (?1, ?2, 'source', ?3, NULL, ?4)
            "#,
            params![link_id, failure_id.as_str(), trace_id, now],
        )
        .map_err(db_error("insert_failure_source_link"))?;
        tx.execute(
            r#"
            INSERT INTO failure_evidence_snapshots (
              id, failure_id, source_trace_id, schema_version, captured_at, completeness,
              partial_reasons_json, digest_sha256, span_count, attribute_count,
              event_count, payload_count
            ) VALUES (?1, ?2, ?3, 1, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
            "#,
            params![
                snapshot_id,
                failure_id.as_str(),
                trace_id,
                now,
                source.completeness.as_str(),
                partial_reasons_json,
                digest,
                span_count,
                attribute_count,
                event_count,
                payload_count,
            ],
        )
        .map_err(db_error("insert_failure_snapshot"))?;
        tx.execute(
            r#"
            INSERT INTO failure_evidence_traces (
              snapshot_id, trace_id, service_name, agent_name, started_at_ns, ended_at_ns,
              reported_span_count, has_otel_error, manual_failed
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
            "#,
            params![
                snapshot_id,
                source.trace.trace_id,
                source.trace.service_name,
                source.trace.agent_name,
                source.trace.started_at_ns,
                source.trace.ended_at_ns,
                source.trace.reported_span_count,
                if source.trace.has_otel_error { 1 } else { 0 },
                if source.trace.manual_failed { 1 } else { 0 },
            ],
        )
        .map_err(db_error("insert_failure_evidence_trace"))?;

        for span in &source.spans {
            tx.execute(
                r#"
                INSERT INTO failure_evidence_spans (
                  snapshot_id, span_id, parent_span_id, name, kind, debrix_kind,
                  status_code, status_message, start_time_unix_nano, end_time_unix_nano,
                  service_name
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                "#,
                params![
                    snapshot_id,
                    span.span_id,
                    span.parent_span_id,
                    span.name,
                    span.kind,
                    span.debrix_kind,
                    span.status_code,
                    span.status_message,
                    span.start_time_unix_nano,
                    span.end_time_unix_nano,
                    span.service_name,
                ],
            )
            .map_err(db_error("insert_failure_evidence_span"))?;
            for (ordinal, (_, key, value)) in span.attributes.iter().enumerate() {
                tx.execute(
                    r#"
                    INSERT INTO failure_evidence_attributes
                      (snapshot_id, span_id, ordinal, key, value)
                    VALUES (?1, ?2, ?3, ?4, ?5)
                    "#,
                    params![snapshot_id, span.span_id, ordinal as i64, key, value],
                )
                .map_err(db_error("insert_failure_evidence_attribute"))?;
            }
            for (ordinal, (_, name, time, attributes)) in span.events.iter().enumerate() {
                let attributes_json = attributes
                    .as_ref()
                    .map(serde_json::to_string)
                    .transpose()
                    .map_err(|_| {
                        FailureServiceError::internal("serialize_evidence_event", false)
                    })?;
                tx.execute(
                    r#"
                    INSERT INTO failure_evidence_events
                      (snapshot_id, span_id, ordinal, name, time_unix_nano, attributes_json)
                    VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                    "#,
                    params![
                        snapshot_id,
                        span.span_id,
                        ordinal as i64,
                        name,
                        time,
                        attributes_json,
                    ],
                )
                .map_err(db_error("insert_failure_evidence_event"))?;
            }
        }
        for payload in &source.payloads {
            tx.execute(
                r#"
                INSERT INTO failure_evidence_payload_pins (
                  snapshot_id, sha256, kind, service_name, agent_name, bytes,
                  original_bytes, truncated
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                "#,
                params![
                    snapshot_id,
                    payload.sha256,
                    payload.kind,
                    payload.service_name,
                    payload.agent_name,
                    payload.bytes,
                    payload.original_bytes,
                    if payload.truncated { 1 } else { 0 },
                ],
            )
            .map_err(db_error("insert_failure_payload_pin"))?;
        }

        let after = json!({"failure": failure, "sourceLink": source_link});
        append_activity(
            &tx,
            &failure_id,
            ActivityAppend {
                event_kind: "failure_created",
                subject_type: "failure",
                subject_id: failure_id.as_str(),
                before: None,
                after: Some(&after),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        let mut analytics_event = super::analytics::AnalyticsEvent::new(
            super::analytics::AnalyticsEventName::FailurePromoted,
            failure_id.as_str(),
        );
        analytics_event.failure_id = Some(failure_id.as_str().to_string());
        analytics_event.actor_channel = Some(match actor.kind {
            ActorKind::DesktopUser => "desktop",
            ActorKind::IdeAgent => "mcp",
            ActorKind::System => "system",
        });
        analytics_event.manual_failure_marking = Some(manual_failure_marking);
        self.enqueue_analytics_tx(&tx, &analytics_event)
            .map_err(db_error("enqueue_failure_promoted_analytics"))?;
        tx.commit().map_err(db_error("commit_promote_trace"))?;

        Ok(PromoteTraceResult {
            failure,
            snapshot: EvidenceSnapshotSummary {
                id: snapshot_id,
                source_trace_id: trace_id.to_string(),
                schema_version: EVIDENCE_SCHEMA_VERSION,
                captured_at: now,
                completeness: source.completeness,
                partial_reasons: source.partial_reasons,
                digest_sha256: digest,
                span_count,
                attribute_count,
                event_count,
                payload_count,
            },
            already_existed: false,
        })
    }

    pub fn get_failure_for_source_trace(
        &self,
        trace_id: &str,
    ) -> Result<Option<Failure>, FailureServiceError> {
        let trace_id = trace_id.trim();
        if trace_id.is_empty() {
            return Err(FailureServiceError::validation(
                "traceId",
                "must not be empty",
            ));
        }
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction()
            .map_err(db_error("begin_get_failure_for_trace"))?;
        let failure = match source_failure_id(&tx, trace_id)? {
            Some(failure_id) => Some(read_failure(&tx, &failure_id)?.ok_or_else(|| {
                FailureServiceError::evidence_corrupt(
                    "trace_link",
                    trace_id,
                    "source link references a missing Failure",
                )
            })?),
            None => None,
        };
        tx.commit()
            .map_err(db_error("commit_get_failure_for_trace"))?;
        Ok(failure)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use opentelemetry_proto::tonic::collector::trace::v1::ExportTraceServiceRequest;
    use opentelemetry_proto::tonic::common::v1::any_value::Value as OtlpValue;
    use opentelemetry_proto::tonic::common::v1::{AnyValue, KeyValue};
    use opentelemetry_proto::tonic::resource::v1::Resource;
    use opentelemetry_proto::tonic::trace::v1::span::Event as SpanEvent;
    use opentelemetry_proto::tonic::trace::v1::{ResourceSpans, ScopeSpans, Span, Status};

    use super::*;

    struct TestBlobs {
        store: BlobStore,
        root: PathBuf,
    }

    impl TestBlobs {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "debrix-fw11-{}-{}",
                std::process::id(),
                ulid::Ulid::new().to_string().to_ascii_lowercase()
            ));
            let store = BlobStore::open(root.clone(), 10 * 1024 * 1024).unwrap();
            Self { store, root }
        }
    }

    impl Drop for TestBlobs {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn actor() -> MutationActor {
        MutationActor {
            kind: ActorKind::System,
            label: "fw1.1 test".into(),
        }
    }

    fn kv(key: &str, value: &str) -> KeyValue {
        KeyValue {
            key: key.into(),
            value: Some(AnyValue {
                value: Some(OtlpValue::StringValue(value.into())),
            }),
            key_strindex: 0,
        }
    }

    fn trace_id(seed: u8) -> String {
        hex::encode([seed; 16])
    }

    fn trace_request(
        seed: u8,
        status_code: i32,
        status_message: &str,
        end_time: u64,
        payload_sha: Option<&str>,
    ) -> ExportTraceServiceRequest {
        let mut attributes = vec![
            kv(semconv::attr::SPAN_KIND, "agent"),
            kv(semconv::attr::AGENT_NAME, "test-agent"),
        ];
        if let Some(sha) = payload_sha {
            attributes.push(kv(
                semconv::attr::MESSAGES_BLOB_REF,
                &format!("sha256:{sha}"),
            ));
        }
        ExportTraceServiceRequest {
            resource_spans: vec![ResourceSpans {
                resource: Some(Resource {
                    attributes: vec![kv("service.name", "failure-test")],
                    ..Default::default()
                }),
                scope_spans: vec![ScopeSpans {
                    spans: vec![Span {
                        trace_id: vec![seed; 16],
                        span_id: vec![seed; 8],
                        name: "root-operation".into(),
                        start_time_unix_nano: 1_000,
                        end_time_unix_nano: end_time,
                        attributes,
                        events: vec![SpanEvent {
                            time_unix_nano: 1_500,
                            name: "failure.context".into(),
                            attributes: vec![kv("z", "last"), kv("a", "first")],
                            ..Default::default()
                        }],
                        status: Some(Status {
                            code: status_code,
                            message: status_message.into(),
                        }),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }],
        }
    }

    fn large_trace_request(
        seed: u8,
        span_count: usize,
        payload_shas: &[String],
    ) -> ExportTraceServiceRequest {
        assert!(span_count > 0);
        let root_span_id = ((seed as u64) << 56 | 1).to_be_bytes().to_vec();
        let spans = (0..span_count)
            .map(|index| {
                let start_time = 1_000 + index as u64 * 10;
                let span_id = (((seed as u64) << 56) | (index as u64 + 1))
                    .to_be_bytes()
                    .to_vec();
                let mut attributes = vec![
                    kv(
                        semconv::attr::SPAN_KIND,
                        if index == 0 { "agent" } else { "tool" },
                    ),
                    kv(semconv::attr::AGENT_NAME, "large-agent"),
                    kv("fixture.index", &index.to_string()),
                ];
                if let Some(sha) = payload_shas.get(index) {
                    attributes.push(kv(
                        semconv::attr::MESSAGES_BLOB_REF,
                        &format!("sha256:{sha}"),
                    ));
                }
                Span {
                    trace_id: vec![seed; 16],
                    span_id,
                    parent_span_id: if index == 0 {
                        Vec::new()
                    } else {
                        root_span_id.clone()
                    },
                    name: if index == 0 {
                        "large-root-operation".into()
                    } else {
                        format!("large-child-{index:04}")
                    },
                    start_time_unix_nano: start_time,
                    end_time_unix_nano: if index == 0 {
                        1_000 + span_count as u64 * 10 + 10
                    } else {
                        start_time + 5
                    },
                    attributes,
                    events: vec![SpanEvent {
                        time_unix_nano: start_time + 2,
                        name: format!("fixture.event.{index:04}"),
                        attributes: vec![
                            kv("sequence", &index.to_string()),
                            kv("fixture", "large"),
                        ],
                        ..Default::default()
                    }],
                    status: Some(Status {
                        code: if index == 0 { 2 } else { 1 },
                        message: if index == 0 {
                            "large fixture failure".into()
                        } else {
                            String::new()
                        },
                    }),
                    ..Default::default()
                }
            })
            .collect();

        ExportTraceServiceRequest {
            resource_spans: vec![ResourceSpans {
                resource: Some(Resource {
                    attributes: vec![kv("service.name", "large-fixture")],
                    ..Default::default()
                }),
                scope_spans: vec![ScopeSpans {
                    spans,
                    ..Default::default()
                }],
                ..Default::default()
            }],
        }
    }

    fn promote(
        db: &Db,
        blobs: &BlobStore,
        seed: u8,
    ) -> Result<PromoteTraceResult, FailureServiceError> {
        promote_with_manual_mark(db, blobs, seed, false)
    }

    fn promote_with_manual_mark(
        db: &Db,
        blobs: &BlobStore,
        seed: u8,
        mark_failed_if_needed: bool,
    ) -> Result<PromoteTraceResult, FailureServiceError> {
        db.promote_trace_to_failure(
            blobs,
            PromoteTraceInput {
                trace_id: trace_id(seed),
                mark_failed_if_needed,
            },
            actor(),
        )
    }

    fn is_manual_failed(db: &Db, seed: u8) -> bool {
        db.conn
            .lock()
            .unwrap()
            .query_row(
                "SELECT manual_failed FROM traces WHERE trace_id = ?1",
                params![trace_id(seed)],
                |row| row.get::<_, i64>(0),
            )
            .unwrap()
            != 0
    }

    #[test]
    fn migration_v8_is_complete_and_v11_owns_outcome_tables() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn.lock().unwrap();
        let applied: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM schema_migrations WHERE version = 8",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(applied, 1);

        for table in [
            "failures",
            "failure_trace_links",
            "failure_evidence_snapshots",
            "failure_evidence_traces",
            "failure_evidence_spans",
            "failure_evidence_attributes",
            "failure_evidence_events",
            "failure_evidence_payload_pins",
            "failure_notes",
            "failure_hypotheses",
            "failure_experiment_plans",
            "failure_activity",
        ] {
            let exists: bool = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
                    params![table],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(exists, "missing {table}");
        }
        assert!(!MIGRATION_V8.contains("failure_outcome_contracts"));
        let outcome_tables: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name LIKE 'failure_outcome%'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(outcome_tables, 3);
        let v11: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM schema_migrations WHERE version = 11",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(v11, 1);
    }

    #[test]
    fn migration_v8_rolls_back_all_ddl_when_the_batch_fails() {
        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        let tx = conn.transaction().unwrap();
        let invalid_batch = format!("{MIGRATION_V8}\nTHIS IS NOT SQL;");
        assert!(tx.execute_batch(&invalid_batch).is_err());
        drop(tx);
        let failure_tables: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'failures'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(failure_tables, 0);
    }

    #[test]
    fn canonical_digest_ignores_row_order_but_not_evidence_values() {
        let root = SourceSpan {
            span_id: "01".into(),
            parent_span_id: None,
            name: "root".into(),
            kind: 1,
            debrix_kind: Some("agent".into()),
            status_code: 2,
            status_message: Some("boom".into()),
            start_time_unix_nano: 2,
            end_time_unix_nano: 20,
            service_name: Some("svc".into()),
            attributes: vec![
                (1, "z".into(), "last".into()),
                (2, "a".into(), "first".into()),
            ],
            events: vec![
                (1, "later".into(), 20, Some(json!({"z": 2, "a": 1}))),
                (
                    2,
                    "earlier".into(),
                    3,
                    Some(json!({"nested": {"z": 2, "a": 1}})),
                ),
            ],
        };
        let child = SourceSpan {
            span_id: "02".into(),
            parent_span_id: Some("01".into()),
            name: "child".into(),
            kind: 2,
            debrix_kind: Some("tool".into()),
            status_code: 1,
            status_message: None,
            start_time_unix_nano: 4,
            end_time_unix_nano: 10,
            service_name: Some("svc".into()),
            attributes: vec![],
            events: vec![],
        };
        let mut source = SourceEvidence {
            trace: EvidenceTrace {
                trace_id: "trace".into(),
                service_name: Some("svc".into()),
                agent_name: Some("agent".into()),
                started_at_ns: Some(2),
                ended_at_ns: Some(20),
                reported_span_count: 2,
                has_otel_error: true,
                manual_failed: false,
            },
            spans: vec![root, child],
            payloads: vec![
                EvidencePayloadPin {
                    sha256: "bb".repeat(32),
                    kind: Some("response".into()),
                    service_name: None,
                    agent_name: None,
                    bytes: 20,
                    original_bytes: Some(20),
                    truncated: false,
                },
                EvidencePayloadPin {
                    sha256: "aa".repeat(32),
                    kind: Some("messages".into()),
                    service_name: None,
                    agent_name: None,
                    bytes: 10,
                    original_bytes: Some(10),
                    truncated: false,
                },
            ],
            completeness: EvidenceCompleteness::Complete,
            partial_reasons: vec![],
        };
        let expected = evidence_digest(&source).unwrap();
        source.spans.reverse();
        source.spans[1].attributes.reverse();
        source.spans[1].events.reverse();
        source.payloads.reverse();
        assert_eq!(evidence_digest(&source).unwrap(), expected);

        source.trace.agent_name = Some("different-agent".into());
        assert_ne!(evidence_digest(&source).unwrap(), expected);
    }

    #[test]
    fn promotion_is_idempotent_immutable_and_survives_source_deletion() {
        let db = Db::open_in_memory().unwrap();
        let blobs = TestBlobs::new();
        let body = br#"[{"role":"user","content":"reproduce"}]"#;
        let (sha, bytes) = blobs.store.put_uncompressed(body).unwrap();
        db.ingest_export(&trace_request(0xA1, 2, "root exploded", 2_000, Some(&sha)))
            .unwrap();
        db.upsert_payload(PayloadUpsert {
            sha256: &sha,
            path: blobs.store.path_for_sha(&sha).to_str().unwrap(),
            bytes: bytes as i64,
            kind: Some("messages"),
            service_name: Some("failure-test"),
            agent_name: Some("test-agent"),
            trace_id: Some(&trace_id(0xA1)),
        })
        .unwrap();
        db.configure_telemetry_identity(crate::telemetry_identity::TelemetryIdentityState::new(
            Some(uuid::Uuid::new_v4()),
        ));

        let first = promote(&db, &blobs.store, 0xA1).unwrap();
        assert!(!first.already_existed);
        assert!(first.failure.id.as_str().starts_with("failure_"));
        assert_eq!(first.failure.display_number, 1);
        assert_eq!(first.failure.title, "root exploded");
        assert_eq!(first.failure.status, FailureStatus::Investigating);
        assert_eq!(
            first.failure.outcome_contract_state,
            OutcomeContractState::NotDefined
        );
        assert_eq!(first.snapshot.completeness, EvidenceCompleteness::Complete);
        assert_eq!(first.snapshot.payload_count, 1);

        let repeated = promote(&db, &blobs.store, 0xA1).unwrap();
        assert!(repeated.already_existed);
        assert_eq!(repeated.failure.id, first.failure.id);
        assert_eq!(
            repeated.snapshot.digest_sha256,
            first.snapshot.digest_sha256
        );
        let analytics = db.due_analytics(10).unwrap();
        assert_eq!(analytics.len(), 1);
        assert_eq!(analytics[0].event_name, "failure_promoted");
        assert_eq!(
            analytics[0].failure_id.as_deref(),
            Some(first.failure.id.as_str())
        );

        let detail = db
            .get_failure_detail(&blobs.store, &first.failure.id)
            .unwrap();
        assert_eq!(detail.activity.len(), 1);
        assert_eq!(detail.activity[0].event_kind, "failure_created");
        assert_eq!(detail.snapshot.spans.len(), 1);
        assert_eq!(detail.snapshot.payload_pins[0].sha256, sha);
        assert_eq!(
            detail.snapshot.summary.digest_sha256,
            first.snapshot.digest_sha256
        );

        {
            let conn = db.conn.lock().unwrap();
            assert!(conn
                .execute(
                    "UPDATE failure_evidence_spans SET name = 'tampered' WHERE snapshot_id = ?1",
                    params![first.snapshot.id],
                )
                .is_err());
            assert!(conn
                .execute(
                    "DELETE FROM failure_activity WHERE failure_id = ?1",
                    params![first.failure.id.as_str()],
                )
                .is_err());
            assert!(conn
                .execute(
                    "DELETE FROM failure_evidence_snapshots WHERE id = ?1",
                    params![first.snapshot.id],
                )
                .is_err());
        }

        db.ingest_export(&trace_request(
            0xA1,
            2,
            "new source message",
            3_000,
            Some(&sha),
        ))
        .unwrap();
        let after_reingest = db
            .get_failure_detail(&blobs.store, &first.failure.id)
            .unwrap();
        assert_eq!(
            after_reingest.snapshot.spans[0].status_message.as_deref(),
            Some("root exploded")
        );
        assert_eq!(
            after_reingest.snapshot.summary.digest_sha256,
            first.snapshot.digest_sha256
        );

        assert!(db.delete_trace(&trace_id(0xA1)).unwrap().is_empty());
        assert!(db.list_spans_for_trace(&trace_id(0xA1)).unwrap().is_empty());
        let after_source_delete = db
            .get_failure_detail(&blobs.store, &first.failure.id)
            .unwrap();
        assert_eq!(
            after_source_delete.snapshot.summary.digest_sha256,
            first.snapshot.digest_sha256
        );
        assert!(blobs.store.exists(&sha));

        let reclaimed = db
            .delete_failure_aggregate(DeleteFailureInput {
                failure_id: first.failure.id,
                expected_version: 1,
                confirm_display_number: 1,
            })
            .unwrap();
        assert_eq!(reclaimed, vec![sha]);
    }

    #[test]
    fn reproduction_tape_comes_from_snapshot_after_source_deletion() {
        let db = Db::open_in_memory().unwrap();
        let blobs = TestBlobs::new();
        db.ingest_export(&trace_request(0xE1, 2, "boom", 2_000, None))
            .unwrap();
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                r#"
                INSERT INTO spans (
                  span_id, trace_id, parent_span_id, name, kind, debrix_kind,
                  status_code, status_message, start_time_unix_nano,
                  end_time_unix_nano, service_name
                ) VALUES (?1, ?2, ?3, 'lookup', 1, 'tool', 0, NULL, 1200, 1500, 'failure-test')
                "#,
                params![
                    hex::encode([0xE2; 8]),
                    trace_id(0xE1),
                    hex::encode([0xE1; 8]),
                ],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO attributes (span_id, key, value) VALUES (?1, ?2, ?3)",
                params![
                    hex::encode([0xE2; 8]),
                    semconv::attr::REPLAY_OUTPUT,
                    r#"{"rows":[1]}"#,
                ],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO attributes (span_id, key, value) VALUES (?1, ?2, 'lookup')",
                params![hex::encode([0xE2; 8]), semconv::attr::TOOL_NAME],
            )
            .unwrap();
        }
        let promoted = promote(&db, &blobs.store, 0xE1).unwrap();
        db.delete_trace(&trace_id(0xE1)).unwrap();
        let detail = db
            .get_failure_detail(&blobs.store, &promoted.failure.id)
            .unwrap();
        let prepared = crate::db::reproductions::prepare_failure_reproduction(
            &detail,
            &blobs.store,
            "tools_only",
            None,
        )
        .unwrap();
        assert_eq!(prepared.tape.len(), 1);
        assert_eq!(prepared.tape[0].name, "lookup");
        assert_eq!(prepared.tape[0].output_json, r#"{"rows":[1]}"#);
    }

    #[test]
    fn promotion_enforces_eligibility_integrity_and_partial_evidence() {
        let db = Db::open_in_memory().unwrap();
        let blobs = TestBlobs::new();

        db.ingest_export(&trace_request(0xB1, 1, "ok", 2_000, None))
            .unwrap();
        assert_eq!(
            promote(&db, &blobs.store, 0xB1).unwrap_err().code,
            FailureErrorCode::TraceNotFailed
        );
        assert!(db.set_manual_failed(&trace_id(0xB1), true).unwrap());
        let manual = promote(&db, &blobs.store, 0xB1).unwrap();
        assert!(manual.failure.title == "ok" || manual.failure.title == "root-operation");

        db.ingest_export(&trace_request(0xB2, 2, "boom", 0, None))
            .unwrap();
        assert_eq!(
            promote(&db, &blobs.store, 0xB2).unwrap_err().code,
            FailureErrorCode::TraceInFlight
        );

        let missing_sha = "ab".repeat(32);
        db.ingest_export(&trace_request(0xB3, 2, "boom", 2_000, Some(&missing_sha)))
            .unwrap();
        assert_eq!(
            promote(&db, &blobs.store, 0xB3).unwrap_err().code,
            FailureErrorCode::EvidenceCorrupt
        );

        db.ingest_export(&trace_request(0xB5, 2, "bad event", 2_000, None))
            .unwrap();
        db.conn
            .lock()
            .unwrap()
            .execute(
                "UPDATE events SET attributes_json = '{' WHERE span_id = ?1",
                params![hex::encode([0xB5; 8])],
            )
            .unwrap();
        assert_eq!(
            promote(&db, &blobs.store, 0xB5).unwrap_err().code,
            FailureErrorCode::EvidenceCorrupt
        );

        let corrupt_body = br#"[{"role":"user","content":"hash mismatch"}]"#;
        let (actual_sha, corrupt_bytes) = blobs.store.put_uncompressed(corrupt_body).unwrap();
        let claimed_sha = "cd".repeat(32);
        fs::copy(
            blobs.store.path_for_sha(&actual_sha),
            blobs.store.path_for_sha(&claimed_sha),
        )
        .unwrap();
        db.ingest_export(&trace_request(
            0xB6,
            2,
            "corrupt payload",
            2_000,
            Some(&claimed_sha),
        ))
        .unwrap();
        db.upsert_payload(PayloadUpsert {
            sha256: &claimed_sha,
            path: blobs.store.path_for_sha(&claimed_sha).to_str().unwrap(),
            bytes: corrupt_bytes as i64,
            kind: Some("messages"),
            service_name: None,
            agent_name: None,
            trace_id: Some(&trace_id(0xB6)),
        })
        .unwrap();
        assert_eq!(
            promote(&db, &blobs.store, 0xB6).unwrap_err().code,
            FailureErrorCode::EvidenceCorrupt
        );

        let partial_body = br#"[{"role":"user","content":"short"}]"#;
        let (partial_sha, partial_bytes) = blobs.store.put_uncompressed(partial_body).unwrap();
        db.ingest_export(&trace_request(
            0xB4,
            2,
            "partial",
            2_000,
            Some(&partial_sha),
        ))
        .unwrap();
        db.upsert_payload(PayloadUpsert {
            sha256: &partial_sha,
            path: blobs.store.path_for_sha(&partial_sha).to_str().unwrap(),
            bytes: partial_bytes as i64,
            kind: Some("messages"),
            service_name: None,
            agent_name: None,
            trace_id: Some(&trace_id(0xB4)),
        })
        .unwrap();
        db.mark_payload_truncated(
            &partial_sha,
            partial_bytes as i64,
            partial_bytes as i64 + 100,
            blobs.store.path_for_sha(&partial_sha).to_str().unwrap(),
        )
        .unwrap();
        let partial = promote(&db, &blobs.store, 0xB4).unwrap();
        assert_eq!(partial.snapshot.completeness, EvidenceCompleteness::Partial);
        assert_eq!(
            partial.snapshot.partial_reasons,
            vec![format!("payload_truncated:{partial_sha}")]
        );

        let failures: i64 = db
            .conn
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM failures", [], |row| row.get(0))
            .unwrap();
        assert_eq!(failures, 2, "failed promotion must leave no aggregate rows");
    }

    #[test]
    fn confirmed_manual_promotion_is_atomic_and_existing_failure_wins() {
        let db = Db::open_in_memory().unwrap();
        let blobs = TestBlobs::new();
        db.ingest_export(&trace_request(0xB7, 1, "ok", 2_000, None))
            .unwrap();

        assert!(db
            .get_failure_for_source_trace(&trace_id(0xB7))
            .unwrap()
            .is_none());
        assert_eq!(
            promote(&db, &blobs.store, 0xB7).unwrap_err().code,
            FailureErrorCode::TraceNotFailed
        );
        assert!(!is_manual_failed(&db, 0xB7));

        let promoted = promote_with_manual_mark(&db, &blobs.store, 0xB7, true).unwrap();
        assert!(!promoted.already_existed);
        assert!(is_manual_failed(&db, 0xB7));
        let detail = db
            .get_failure_detail(&blobs.store, &promoted.failure.id)
            .unwrap();
        assert!(!detail.snapshot.trace.has_otel_error);
        assert!(detail.snapshot.trace.manual_failed);
        assert_eq!(detail.activity.len(), 1);
        assert_eq!(
            db.get_failure_for_source_trace(&trace_id(0xB7)).unwrap(),
            Some(promoted.failure.clone())
        );

        assert!(db.set_manual_failed(&trace_id(0xB7), false).unwrap());
        let repeated = promote(&db, &blobs.store, 0xB7).unwrap();
        assert!(repeated.already_existed);
        assert_eq!(repeated.failure.id, promoted.failure.id);
        assert!(!is_manual_failed(&db, 0xB7));
        assert_eq!(
            db.get_failure_detail(&blobs.store, &promoted.failure.id)
                .unwrap()
                .activity
                .len(),
            1
        );
    }

    #[test]
    fn failed_confirmed_promotion_rolls_back_the_manual_mark() {
        let db = Db::open_in_memory().unwrap();
        let blobs = TestBlobs::new();

        db.ingest_export(&trace_request(0xB8, 1, "in flight", 0, None))
            .unwrap();
        assert_eq!(
            promote_with_manual_mark(&db, &blobs.store, 0xB8, true)
                .unwrap_err()
                .code,
            FailureErrorCode::TraceInFlight
        );
        assert!(!is_manual_failed(&db, 0xB8));
        assert!(db
            .get_failure_for_source_trace(&trace_id(0xB8))
            .unwrap()
            .is_none());

        let missing_sha = "ef".repeat(32);
        db.ingest_export(&trace_request(
            0xB9,
            1,
            "missing evidence",
            2_000,
            Some(&missing_sha),
        ))
        .unwrap();
        assert_eq!(
            promote_with_manual_mark(&db, &blobs.store, 0xB9, true)
                .unwrap_err()
                .code,
            FailureErrorCode::EvidenceCorrupt
        );
        assert!(!is_manual_failed(&db, 0xB9));
        assert!(db
            .get_failure_for_source_trace(&trace_id(0xB9))
            .unwrap()
            .is_none());
    }

    #[test]
    fn otel_error_promotion_does_not_add_a_manual_failure_signal() {
        let db = Db::open_in_memory().unwrap();
        let blobs = TestBlobs::new();
        db.ingest_export(&trace_request(0xBA, 2, "boom", 2_000, None))
            .unwrap();

        let promoted = promote_with_manual_mark(&db, &blobs.store, 0xBA, true).unwrap();
        assert!(!is_manual_failed(&db, 0xBA));
        assert!(
            !db.get_failure_detail(&blobs.store, &promoted.failure.id)
                .unwrap()
                .snapshot
                .trace
                .manual_failed
        );
    }

    #[test]
    fn mutations_pagination_and_activity_obey_versions() {
        let db = Db::open_in_memory().unwrap();
        let blobs = TestBlobs::new();
        for seed in [0xC1, 0xC2] {
            db.ingest_export(&trace_request(seed, 2, "boom", 2_000, None))
                .unwrap();
        }
        let first = promote(&db, &blobs.store, 0xC1).unwrap().failure;
        let second = promote(&db, &blobs.store, 0xC2).unwrap().failure;

        let unchanged = db
            .update_failure_record(
                UpdateFailureInput {
                    failure_id: first.id.clone(),
                    expected_version: 1,
                    patch: FailurePatch::default(),
                },
                actor(),
            )
            .unwrap();
        assert_eq!(unchanged.value.version, 1);
        let updated = db
            .update_failure_record(
                UpdateFailureInput {
                    failure_id: first.id.clone(),
                    expected_version: 1,
                    patch: FailurePatch {
                        title: Some("Investigate parser".into()),
                        status: Some("paused".into()),
                        owner_label: Some(Some(" Runtime ".into())),
                    },
                },
                actor(),
            )
            .unwrap();
        assert_eq!(updated.value.version, 2);
        assert_eq!(updated.value.owner_label.as_deref(), Some("Runtime"));
        assert_eq!(
            db.update_failure_record(
                UpdateFailureInput {
                    failure_id: first.id.clone(),
                    expected_version: 1,
                    patch: FailurePatch::default(),
                },
                actor(),
            )
            .unwrap_err()
            .code,
            FailureErrorCode::VersionConflict
        );

        let dismissed = db
            .update_failure_record(
                UpdateFailureInput {
                    failure_id: first.id.clone(),
                    expected_version: 2,
                    patch: FailurePatch {
                        status: Some("dismissed".into()),
                        ..Default::default()
                    },
                },
                actor(),
            )
            .unwrap();
        assert_eq!(
            db.update_failure_record(
                UpdateFailureInput {
                    failure_id: first.id.clone(),
                    expected_version: dismissed.value.version,
                    patch: FailurePatch {
                        status: Some("paused".into()),
                        ..Default::default()
                    },
                },
                actor(),
            )
            .unwrap_err()
            .code,
            FailureErrorCode::InvalidTransition
        );

        let note = db
            .create_failure_note(
                CreateNoteInput {
                    failure_id: first.id.clone(),
                    body: " First observation ".into(),
                },
                actor(),
            )
            .unwrap();
        assert_eq!(note.value.body, "First observation");
        let note2 = db
            .update_failure_note(
                UpdateNoteInput {
                    failure_id: first.id.clone(),
                    note_id: note.value.id.clone(),
                    expected_version: 1,
                    body: "Second observation".into(),
                },
                actor(),
            )
            .unwrap();
        assert_eq!(note2.value.version, 2);
        let no_op_note = db
            .update_failure_note(
                UpdateNoteInput {
                    failure_id: first.id.clone(),
                    note_id: note.value.id.clone(),
                    expected_version: 2,
                    body: "Second observation".into(),
                },
                actor(),
            )
            .unwrap();
        assert_eq!(no_op_note.value.version, 2);
        let hypothesis = db
            .create_failure_hypothesis(
                CreateHypothesisInput {
                    failure_id: first.id.clone(),
                    statement: "The parser drops a token".into(),
                },
                actor(),
            )
            .unwrap();
        let plan = db
            .create_failure_experiment_plan(
                CreateExperimentPlanInput {
                    failure_id: first.id.clone(),
                    description: "Replay with token logging".into(),
                },
                actor(),
            )
            .unwrap();

        let activity_before_lists = db
            .get_failure_detail(&blobs.store, &first.id)
            .unwrap()
            .activity
            .len();
        let exact_owner = db
            .list_failure_summaries(ListFailuresInput {
                owner_label: OwnerLabelFilter::Exact(" Runtime ".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(exact_owner.items.len(), 1);
        assert_eq!(exact_owner.items[0].failure.id, first.id);
        let unowned = db
            .list_failure_summaries(ListFailuresInput {
                owner_label: OwnerLabelFilter::Unowned,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(unowned.items.len(), 1);
        assert_eq!(unowned.items[0].failure.id, second.id);

        let page1 = db
            .list_failure_summaries(ListFailuresInput {
                limit: Some(1),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(page1.items.len(), 1);
        let page2 = db
            .list_failure_summaries(ListFailuresInput {
                limit: Some(1),
                after: page1.next_cursor.clone(),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(page2.items.len(), 1);
        assert_ne!(page1.items[0].failure.id, page2.items[0].failure.id);
        assert_eq!(
            db.get_failure_detail(&blobs.store, &first.id)
                .unwrap()
                .activity
                .len(),
            activity_before_lists,
            "listing Failures must not append activity"
        );

        db.delete_failure_note(
            DeleteArtifactInput {
                failure_id: first.id.clone(),
                artifact_id: note.value.id,
                expected_version: 2,
            },
            actor(),
        )
        .unwrap();
        let detail = db.get_failure_detail(&blobs.store, &first.id).unwrap();
        assert!(detail.notes.is_empty());
        assert_eq!(detail.hypotheses[0].id, hypothesis.value.id);
        assert_eq!(detail.experiment_plans[0].id, plan.value.id);
        assert_eq!(detail.failure.version, dismissed.value.version);
        assert_eq!(detail.activity.len(), 8);
        assert!(detail
            .activity
            .iter()
            .all(|revision| { revision.before.is_some() || revision.after.is_some() }));
    }

    #[test]
    fn mutations_return_the_committed_revision_and_noops_return_none() {
        let db = Db::open_in_memory().unwrap();
        let blobs = TestBlobs::new();
        db.ingest_export(&trace_request(0xC8, 2, "boom", 2_000, None))
            .unwrap();
        let failure = promote(&db, &blobs.store, 0xC8).unwrap().failure;

        let created = db
            .create_failure_note(
                CreateNoteInput {
                    failure_id: failure.id.clone(),
                    body: "First **observation**".into(),
                },
                actor(),
            )
            .unwrap();
        assert_eq!(created.value.body, "First **observation**");
        let created_activity = created.activity.expect("create revision");
        assert_eq!(created_activity.event_kind, "note_created");
        assert_eq!(created_activity.subject_id, created.value.id);
        assert!(created_activity.before.is_none());
        assert_eq!(
            created_activity
                .after
                .as_ref()
                .and_then(|value| value.get("body"))
                .and_then(Value::as_str),
            Some("First **observation**")
        );

        let unchanged = db
            .update_failure_note(
                UpdateNoteInput {
                    failure_id: failure.id.clone(),
                    note_id: created.value.id.clone(),
                    expected_version: created.value.version,
                    body: created.value.body.clone(),
                },
                actor(),
            )
            .unwrap();
        assert_eq!(unchanged.value.version, created.value.version);
        assert!(unchanged.activity.is_none());

        let updated = db
            .update_failure_record(
                UpdateFailureInput {
                    failure_id: failure.id.clone(),
                    expected_version: failure.version,
                    patch: FailurePatch {
                        title: Some("Investigate Markdown".into()),
                        ..Default::default()
                    },
                },
                actor(),
            )
            .unwrap();
        assert_eq!(updated.value.title, "Investigate Markdown");
        let updated_activity = updated.activity.expect("update revision");
        assert_eq!(updated_activity.event_kind, "failure_updated");
        assert_eq!(updated_activity.sequence, created_activity.sequence + 1);
        assert_eq!(updated_activity.actor.label, "fw1.1 test");
    }

    #[test]
    fn concurrent_promotion_has_one_winner_and_persists_across_restart() {
        use std::sync::{Arc, Barrier};
        use std::thread;

        let blobs = TestBlobs::new();
        let path = blobs.root.join("concurrent.sqlite");
        let db1 = Db::open(&path).unwrap();
        db1.ingest_export(&trace_request(0xCE, 2, "concurrent", 2_000, None))
            .unwrap();
        let db2 = Db::open(&path).unwrap();
        let barrier = Arc::new(Barrier::new(3));
        let first_barrier = barrier.clone();
        let second_barrier = barrier.clone();
        let first_blobs = blobs.store.clone();
        let second_blobs = blobs.store.clone();
        let first = thread::spawn(move || {
            first_barrier.wait();
            promote(&db1, &first_blobs, 0xCE)
        });
        let second = thread::spawn(move || {
            second_barrier.wait();
            promote(&db2, &second_blobs, 0xCE)
        });
        barrier.wait();
        let first = first.join().unwrap().unwrap();
        let second = second.join().unwrap().unwrap();
        assert_eq!(first.failure.id, second.failure.id);
        assert_ne!(first.already_existed, second.already_existed);
        let digest = first.snapshot.digest_sha256;
        let failure_id = first.failure.id;

        let reopened = Db::open(&path).unwrap();
        let detail = reopened
            .get_failure_detail(&blobs.store, &failure_id)
            .unwrap();
        assert_eq!(detail.snapshot.summary.digest_sha256, digest);
        assert_eq!(detail.activity.len(), 1);
        let migration_rows: i64 = reopened
            .conn
            .lock()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM schema_migrations WHERE version = 8",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(migration_rows, 1);
    }

    #[test]
    fn promotion_rejects_corrupt_span_relationships_without_writes() {
        let db = Db::open_in_memory().unwrap();
        let blobs = TestBlobs::new();
        db.ingest_export(&trace_request(0xCF, 2, "boom", 2_000, None))
            .unwrap();
        db.conn
            .lock()
            .unwrap()
            .execute(
                "UPDATE spans SET parent_span_id = 'missing-parent' WHERE trace_id = ?1",
                params![trace_id(0xCF)],
            )
            .unwrap();
        assert_eq!(
            promote(&db, &blobs.store, 0xCF).unwrap_err().code,
            FailureErrorCode::EvidenceCorrupt
        );
        let failures: i64 = db
            .conn
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM failures", [], |row| row.get(0))
            .unwrap();
        assert_eq!(failures, 0);
    }

    #[test]
    fn hard_delete_requires_version_and_confirmation_but_preserves_source() {
        let db = Db::open_in_memory().unwrap();
        let blobs = TestBlobs::new();
        db.ingest_export(&trace_request(0xD0, 2, "delete me", 2_000, None))
            .unwrap();
        let failure = promote(&db, &blobs.store, 0xD0).unwrap().failure;
        assert_eq!(
            db.delete_failure_aggregate(DeleteFailureInput {
                failure_id: failure.id.clone(),
                expected_version: 1,
                confirm_display_number: failure.display_number + 1,
            })
            .unwrap_err()
            .code,
            FailureErrorCode::ValidationError
        );
        assert_eq!(
            db.delete_failure_aggregate(DeleteFailureInput {
                failure_id: failure.id.clone(),
                expected_version: 2,
                confirm_display_number: failure.display_number,
            })
            .unwrap_err()
            .code,
            FailureErrorCode::VersionConflict
        );
        db.delete_failure_aggregate(DeleteFailureInput {
            failure_id: failure.id,
            expected_version: 1,
            confirm_display_number: failure.display_number,
        })
        .unwrap();
        assert_eq!(db.list_spans_for_trace(&trace_id(0xD0)).unwrap().len(), 1);
    }

    #[test]
    fn pinned_payloads_use_copy_on_write_and_delete_everything_is_authorized() {
        let db = Db::open_in_memory().unwrap();
        let blobs = TestBlobs::new();
        let original = br#"[{"role":"user","content":"a very long conversation"}]"#;
        let truncated = br#"[{"role":"user","content":"short"}]"#;
        let (old_sha, old_bytes) = blobs.store.put_uncompressed(original).unwrap();
        let (new_sha, new_bytes) = blobs.store.put_uncompressed(truncated).unwrap();
        db.ingest_export(&trace_request(0xD1, 2, "boom", 2_000, Some(&old_sha)))
            .unwrap();
        db.upsert_payload(PayloadUpsert {
            sha256: &old_sha,
            path: blobs.store.path_for_sha(&old_sha).to_str().unwrap(),
            bytes: old_bytes as i64,
            kind: Some("messages"),
            service_name: None,
            agent_name: None,
            trace_id: Some(&trace_id(0xD1)),
        })
        .unwrap();
        let failure = promote(&db, &blobs.store, 0xD1).unwrap();

        let reclaim_old = db
            .replace_payload_sha(
                &old_sha,
                &new_sha,
                blobs.store.path_for_sha(&new_sha).to_str().unwrap(),
                new_bytes as i64,
                old_bytes as i64,
            )
            .unwrap();
        assert!(!reclaim_old, "a pinned source blob must remain retained");
        assert!(db.get_payload_meta(&old_sha).unwrap().is_some());
        assert_eq!(
            db.list_payload_shas_for_trace(&trace_id(0xD1)).unwrap(),
            vec![new_sha.clone()]
        );
        let detail = db
            .get_failure_detail(&blobs.store, &failure.failure.id)
            .unwrap();
        assert_eq!(detail.snapshot.payload_pins[0].sha256, old_sha);
        assert_eq!(
            detail.snapshot.summary.digest_sha256,
            failure.snapshot.digest_sha256
        );

        let deleted_shas = db.delete_everything().unwrap();
        assert_eq!(deleted_shas.len(), 2);
        let conn = db.conn.lock().unwrap();
        let failures: i64 = conn
            .query_row("SELECT COUNT(*) FROM failures", [], |row| row.get(0))
            .unwrap();
        let payloads: i64 = conn
            .query_row("SELECT COUNT(*) FROM payloads", [], |row| row.get(0))
            .unwrap();
        assert_eq!((failures, payloads), (0, 0));
    }

    #[test]
    fn failure_payload_chunks_are_pin_scoped_utf8_safe_and_read_only() {
        let db = Db::open_in_memory().unwrap();
        let blobs = TestBlobs::new();
        let body = format!("{}🙂tail", "a".repeat(1_023));
        let (sha, bytes) = blobs.store.put_uncompressed(body.as_bytes()).unwrap();
        db.ingest_export(&trace_request(0xD2, 2, "chunk me", 2_000, Some(&sha)))
            .unwrap();
        db.upsert_payload(PayloadUpsert {
            sha256: &sha,
            path: blobs.store.path_for_sha(&sha).to_str().unwrap(),
            bytes: bytes as i64,
            kind: Some("messages"),
            service_name: None,
            agent_name: None,
            trace_id: Some(&trace_id(0xD2)),
        })
        .unwrap();
        let promoted = promote(&db, &blobs.store, 0xD2).unwrap();
        let before = promoted.failure.clone();

        let first = db
            .get_failure_payload_chunk(
                &blobs.store,
                FailurePayloadChunkInput {
                    failure_id: before.id.clone(),
                    blob_ref: format!("sha256:{sha}"),
                    offset: Some(0),
                    limit: Some(MIN_FAILURE_PAYLOAD_CHUNK_BYTES),
                },
            )
            .unwrap();
        assert_eq!(first.offset, 0);
        assert_eq!(first.next_offset, 1_023);
        assert_eq!(first.text, "a".repeat(1_023));
        assert!(!first.done);

        let final_chunk = db
            .get_failure_payload_chunk(
                &blobs.store,
                FailurePayloadChunkInput {
                    failure_id: before.id.clone(),
                    blob_ref: format!("sha256:{sha}"),
                    offset: Some(first.next_offset),
                    limit: Some(MIN_FAILURE_PAYLOAD_CHUNK_BYTES),
                },
            )
            .unwrap();
        assert_eq!(final_chunk.text, "🙂tail");
        assert_eq!(final_chunk.next_offset, bytes);
        assert_eq!(final_chunk.total_bytes, bytes);
        assert!(final_chunk.done);

        let invalid_offset = db
            .get_failure_payload_chunk(
                &blobs.store,
                FailurePayloadChunkInput {
                    failure_id: before.id.clone(),
                    blob_ref: format!("sha256:{sha}"),
                    offset: Some(1_024),
                    limit: Some(MIN_FAILURE_PAYLOAD_CHUNK_BYTES),
                },
            )
            .unwrap_err();
        assert_eq!(invalid_offset.code, FailureErrorCode::ValidationError);

        db.conn
            .lock()
            .unwrap()
            .execute(
                "UPDATE payloads SET bytes = bytes + 1 WHERE sha256 = ?1",
                params![sha],
            )
            .unwrap();
        let bad_metadata = db
            .get_failure_payload_chunk(
                &blobs.store,
                FailurePayloadChunkInput {
                    failure_id: before.id.clone(),
                    blob_ref: format!("sha256:{sha}"),
                    offset: None,
                    limit: None,
                },
            )
            .unwrap_err();
        assert_eq!(bad_metadata.code, FailureErrorCode::EvidenceCorrupt);
        db.conn
            .lock()
            .unwrap()
            .execute(
                "UPDATE payloads SET bytes = bytes - 1 WHERE sha256 = ?1",
                params![sha],
            )
            .unwrap();

        assert!(db.delete_trace(&trace_id(0xD2)).unwrap().is_empty());
        let after_delete = db
            .get_failure_payload_chunk(
                &blobs.store,
                FailurePayloadChunkInput {
                    failure_id: before.id.clone(),
                    blob_ref: format!("sha256:{sha}"),
                    offset: Some(1_023),
                    limit: Some(MIN_FAILURE_PAYLOAD_CHUNK_BYTES),
                },
            )
            .unwrap();
        assert_eq!(after_delete.text, final_chunk.text);

        let detail = db.get_failure_detail(&blobs.store, &before.id).unwrap();
        assert_eq!(detail.failure.version, before.version);
        assert_eq!(detail.failure.last_activity_at, before.last_activity_at);
        assert_eq!(detail.activity.len(), 1);

        let unowned_sha = "cd".repeat(32);
        let error = db
            .get_failure_payload_chunk(
                &blobs.store,
                FailurePayloadChunkInput {
                    failure_id: before.id.clone(),
                    blob_ref: format!("sha256:{unowned_sha}"),
                    offset: None,
                    limit: None,
                },
            )
            .unwrap_err();
        assert_eq!(error.code, FailureErrorCode::FailureNotFound);

        let missing_failure = db
            .get_failure_payload_chunk(
                &blobs.store,
                FailurePayloadChunkInput {
                    failure_id: FailureId::generate(),
                    blob_ref: format!("sha256:{sha}"),
                    offset: None,
                    limit: None,
                },
            )
            .unwrap_err();
        assert_eq!(missing_failure.code, FailureErrorCode::FailureNotFound);

        let wrong_body = b"this is valid UTF-8, but belongs to another digest";
        let (wrong_sha, _) = blobs.store.put_uncompressed(wrong_body).unwrap();
        fs::copy(
            blobs.store.path_for_sha(&wrong_sha),
            blobs.store.path_for_sha(&sha),
        )
        .unwrap();
        let hash_mismatch = db
            .get_failure_payload_chunk(
                &blobs.store,
                FailurePayloadChunkInput {
                    failure_id: before.id.clone(),
                    blob_ref: format!("sha256:{sha}"),
                    offset: None,
                    limit: None,
                },
            )
            .unwrap_err();
        assert_eq!(hash_mismatch.code, FailureErrorCode::EvidenceCorrupt);

        blobs.store.delete_file(&sha).unwrap();
        let missing_blob = db
            .get_failure_payload_chunk(
                &blobs.store,
                FailurePayloadChunkInput {
                    failure_id: before.id,
                    blob_ref: format!("sha256:{sha}"),
                    offset: None,
                    limit: None,
                },
            )
            .unwrap_err();
        assert_eq!(missing_blob.code, FailureErrorCode::EvidenceCorrupt);
    }

    #[test]
    fn failure_payload_chunk_rejects_non_text_pinned_evidence() {
        let db = Db::open_in_memory().unwrap();
        let blobs = TestBlobs::new();
        let body = vec![0xff; 2_048];
        let (sha, bytes) = blobs.store.put_uncompressed(&body).unwrap();
        db.ingest_export(&trace_request(0xD3, 2, "binary", 2_000, Some(&sha)))
            .unwrap();
        db.upsert_payload(PayloadUpsert {
            sha256: &sha,
            path: blobs.store.path_for_sha(&sha).to_str().unwrap(),
            bytes: bytes as i64,
            kind: Some("response"),
            service_name: None,
            agent_name: None,
            trace_id: Some(&trace_id(0xD3)),
        })
        .unwrap();
        let failure = promote(&db, &blobs.store, 0xD3).unwrap().failure;
        let error = db
            .get_failure_payload_chunk(
                &blobs.store,
                FailurePayloadChunkInput {
                    failure_id: failure.id,
                    blob_ref: format!("sha256:{sha}"),
                    offset: None,
                    limit: None,
                },
            )
            .unwrap_err();
        assert_eq!(error.code, FailureErrorCode::EvidenceCorrupt);
    }

    #[test]
    fn failure_payload_chunk_default_streams_large_pinned_text() {
        let db = Db::open_in_memory().unwrap();
        let blobs = TestBlobs::new();
        let body = "x".repeat(DEFAULT_FAILURE_PAYLOAD_CHUNK_BYTES as usize + 17);
        let (sha, bytes) = blobs.store.put_uncompressed(body.as_bytes()).unwrap();
        db.ingest_export(&trace_request(0xD4, 2, "large", 2_000, Some(&sha)))
            .unwrap();
        db.upsert_payload(PayloadUpsert {
            sha256: &sha,
            path: blobs.store.path_for_sha(&sha).to_str().unwrap(),
            bytes: bytes as i64,
            kind: Some("messages"),
            service_name: None,
            agent_name: None,
            trace_id: Some(&trace_id(0xD4)),
        })
        .unwrap();
        let failure = promote(&db, &blobs.store, 0xD4).unwrap().failure;
        let first = db
            .get_failure_payload_chunk(
                &blobs.store,
                FailurePayloadChunkInput {
                    failure_id: failure.id.clone(),
                    blob_ref: format!("sha256:{sha}"),
                    offset: None,
                    limit: None,
                },
            )
            .unwrap();
        assert_eq!(first.next_offset, DEFAULT_FAILURE_PAYLOAD_CHUNK_BYTES);
        assert!(!first.done);
        let second = db
            .get_failure_payload_chunk(
                &blobs.store,
                FailurePayloadChunkInput {
                    failure_id: failure.id,
                    blob_ref: format!("sha256:{sha}"),
                    offset: Some(first.next_offset),
                    limit: None,
                },
            )
            .unwrap();
        assert_eq!(second.text, "x".repeat(17));
        assert_eq!(second.total_bytes, bytes);
        assert!(second.done);
    }

    #[test]
    fn large_snapshot_survives_restart_and_mutable_source_deletion() {
        const SPAN_COUNT: usize = 512;
        const PAYLOAD_COUNT: usize = 8;

        let blobs = TestBlobs::new();
        let db_path = blobs.root.join("large-snapshot.db");
        let trace_id = trace_id(0xD5);
        let mut payload_shas = Vec::with_capacity(PAYLOAD_COUNT);

        let db = Db::open(&db_path).unwrap();
        for index in 0..PAYLOAD_COUNT {
            let body = format!(r#"[{{"role":"user","content":"large fixture payload {index}"}}]"#);
            let (sha, bytes) = blobs.store.put_uncompressed(body.as_bytes()).unwrap();
            db.upsert_payload(PayloadUpsert {
                sha256: &sha,
                path: blobs.store.path_for_sha(&sha).to_str().unwrap(),
                bytes: bytes as i64,
                kind: Some("messages"),
                service_name: Some("large-fixture"),
                agent_name: Some("large-agent"),
                trace_id: Some(&trace_id),
            })
            .unwrap();
            payload_shas.push(sha);
        }
        db.ingest_export(&large_trace_request(0xD5, SPAN_COUNT, &payload_shas))
            .unwrap();

        let promoted = promote(&db, &blobs.store, 0xD5).unwrap();
        let failure_id = promoted.failure.id;
        let digest = promoted.snapshot.digest_sha256;
        let detail = db.get_failure_detail(&blobs.store, &failure_id).unwrap();
        assert_eq!(detail.snapshot.summary.span_count, SPAN_COUNT as i64);
        assert_eq!(
            detail.snapshot.summary.attribute_count,
            (SPAN_COUNT * 3 + PAYLOAD_COUNT) as i64
        );
        assert_eq!(detail.snapshot.summary.event_count, SPAN_COUNT as i64);
        assert_eq!(detail.snapshot.summary.payload_count, PAYLOAD_COUNT as i64);
        assert_eq!(detail.snapshot.summary.digest_sha256, digest);

        assert!(db.delete_trace(&trace_id).unwrap().is_empty());
        drop(db);

        let reopened = Db::open(&db_path).unwrap();
        let detail = reopened
            .get_failure_detail(&blobs.store, &failure_id)
            .unwrap();
        assert_eq!(detail.snapshot.summary.digest_sha256, digest);
        assert_eq!(detail.snapshot.spans.len(), SPAN_COUNT);
        assert_eq!(detail.snapshot.payload_pins.len(), PAYLOAD_COUNT);
        assert_eq!(detail.snapshot.trace.reported_span_count, SPAN_COUNT as i64);
        assert!(payload_shas.iter().all(|sha| blobs.store.exists(sha)));

        let deleted_shas = reopened.delete_everything().unwrap();
        assert_eq!(deleted_shas.len(), PAYLOAD_COUNT);
        assert!(deleted_shas.iter().all(|sha| payload_shas.contains(sha)));
        let error = reopened
            .get_failure_detail(&blobs.store, &failure_id)
            .unwrap_err();
        assert_eq!(error.code, FailureErrorCode::FailureNotFound);
    }

    #[test]
    fn realistic_gate_scale_envelope_meets_persistence_budgets() {
        const SPAN_COUNT: usize = 5_000;
        const PAYLOAD_COUNT: usize = 128;
        const FAILURE_COUNT: usize = 100;
        const INGEST_BUDGET: Duration = Duration::from_secs(30);
        const PROMOTION_BUDGET: Duration = Duration::from_secs(30);
        const FAILURE_BATCH_BUDGET: Duration = Duration::from_secs(45);
        const READ_AND_BACKUP_BUDGET: Duration = Duration::from_secs(20);

        fn assert_budget(label: &str, elapsed: Duration, budget: Duration) {
            eprintln!("gate scale budget {label}: observed={elapsed:?}, budget={budget:?}");
            assert!(
                elapsed <= budget,
                "{label} exceeded its Gate scale budget: {elapsed:?} > {budget:?}"
            );
        }

        let blobs = TestBlobs::new();
        let db_path = blobs.root.join("gate-scale.db");
        let backup_path = blobs.root.join("recovery").join("gate-scale-latest.db");
        let large_seed = 0xD6;
        let large_trace_id = trace_id(large_seed);
        let mut payload_shas = Vec::with_capacity(PAYLOAD_COUNT);
        let db = Db::open(&db_path).unwrap();

        for index in 0..PAYLOAD_COUNT {
            let body = format!(
                r#"[{{"role":"user","content":"bounded scale fixture payload {index:03}"}}]"#
            );
            let (sha, bytes) = blobs.store.put_uncompressed(body.as_bytes()).unwrap();
            db.upsert_payload(PayloadUpsert {
                sha256: &sha,
                path: blobs.store.path_for_sha(&sha).to_str().unwrap(),
                bytes: bytes as i64,
                kind: Some("messages"),
                service_name: Some("gate-scale"),
                agent_name: Some("large-agent"),
                trace_id: Some(&large_trace_id),
            })
            .unwrap();
            payload_shas.push(sha);
        }

        let started = Instant::now();
        db.ingest_export(&large_trace_request(large_seed, SPAN_COUNT, &payload_shas))
            .unwrap();
        assert_budget("5,000-span ingest", started.elapsed(), INGEST_BUDGET);

        let started = Instant::now();
        let promoted = promote(&db, &blobs.store, large_seed).unwrap();
        assert_budget(
            "5,000-span immutable promotion",
            started.elapsed(),
            PROMOTION_BUDGET,
        );
        let large_failure_id = promoted.failure.id;

        let started = Instant::now();
        for seed in 1..=FAILURE_COUNT as u8 {
            db.ingest_export(&trace_request(
                seed,
                2,
                "bounded failure fixture",
                2_000 + u64::from(seed),
                None,
            ))
            .unwrap();
            promote(&db, &blobs.store, seed).unwrap();
        }
        assert_budget(
            "100-Failure ingest and promotion",
            started.elapsed(),
            FAILURE_BATCH_BUDGET,
        );

        let started = Instant::now();
        let page = db
            .list_failure_summaries(ListFailuresInput {
                limit: Some(100),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(page.items.len(), FAILURE_COUNT);
        assert!(page.next_cursor.is_some());
        let detail = db
            .get_failure_detail(&blobs.store, &large_failure_id)
            .unwrap();
        assert_eq!(detail.snapshot.spans.len(), SPAN_COUNT);
        assert_eq!(detail.snapshot.payload_pins.len(), PAYLOAD_COUNT);
        let payload = db
            .get_failure_payload_chunk(
                &blobs.store,
                FailurePayloadChunkInput {
                    failure_id: large_failure_id.clone(),
                    blob_ref: format!("sha256:{}", payload_shas[0]),
                    offset: Some(0),
                    limit: Some(1_024),
                },
            )
            .unwrap();
        assert!(payload.done);
        assert!(payload.text.contains("bounded scale fixture payload 000"));
        let audit = db.get_failure_audit_report(&large_failure_id).unwrap();
        assert_eq!(audit.subject.failure_id, large_failure_id);
        {
            let conn = db.conn.lock().expect("db lock");
            let plan = conn
                .prepare(
                    "EXPLAIN QUERY PLAN
                     SELECT span_id
                     FROM failure_evidence_spans
                     WHERE snapshot_id = ?1
                     ORDER BY start_time_unix_nano, span_id",
                )
                .unwrap()
                .query_map(params![detail.snapshot.summary.id], |row| {
                    row.get::<_, String>(3)
                })
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            assert!(
                plan.iter()
                    .any(|step| step.contains("idx_failure_evidence_spans_time")),
                "large snapshot query must use its ordered snapshot index: {plan:?}"
            );
        }
        db.create_verified_backup(&backup_path).unwrap();
        assert_budget(
            "5,000-span read, audit, and verified backup",
            started.elapsed(),
            READ_AND_BACKUP_BUDGET,
        );
        drop(db);

        let started = Instant::now();
        let reopened = Db::open(&db_path).unwrap();
        let detail = reopened
            .get_failure_detail(&blobs.store, &large_failure_id)
            .unwrap();
        assert_eq!(detail.snapshot.summary.span_count, SPAN_COUNT as i64);
        assert_eq!(detail.snapshot.summary.payload_count, PAYLOAD_COUNT as i64);
        assert!(Db::open(&backup_path).is_ok());
        assert_budget(
            "restart and verified snapshot read",
            started.elapsed(),
            READ_AND_BACKUP_BUDGET,
        );
    }
}

#[derive(Debug, Clone)]
struct ArtifactRow {
    id: String,
    failure_id: FailureId,
    value: String,
    version: i64,
    created_at: String,
    updated_at: String,
}

#[derive(Clone, Copy)]
struct ArtifactSpec {
    table: &'static str,
    column: &'static str,
    id_prefix: &'static str,
    subject_type: &'static str,
    resource_id_detail: &'static str,
    created_event: &'static str,
    updated_event: &'static str,
    deleted_event: &'static str,
}

const NOTE_SPEC: ArtifactSpec = ArtifactSpec {
    table: "failure_notes",
    column: "body",
    id_prefix: "note",
    subject_type: "note",
    resource_id_detail: "note",
    created_event: "note_created",
    updated_event: "note_updated",
    deleted_event: "note_deleted",
};
const HYPOTHESIS_SPEC: ArtifactSpec = ArtifactSpec {
    table: "failure_hypotheses",
    column: "statement",
    id_prefix: "hypothesis",
    subject_type: "hypothesis",
    resource_id_detail: "hypothesis",
    created_event: "hypothesis_created",
    updated_event: "hypothesis_updated",
    deleted_event: "hypothesis_deleted",
};
const PLAN_SPEC: ArtifactSpec = ArtifactSpec {
    table: "failure_experiment_plans",
    column: "description",
    id_prefix: "plan",
    subject_type: "experiment_plan",
    resource_id_detail: "plan",
    created_event: "experiment_plan_created",
    updated_event: "experiment_plan_updated",
    deleted_event: "experiment_plan_deleted",
};

fn read_artifact_rows(
    tx: &Transaction<'_>,
    failure_id: &FailureId,
    spec: ArtifactSpec,
) -> Result<Vec<ArtifactRow>, FailureServiceError> {
    let sql = format!(
        "SELECT id, failure_id, {}, version, created_at, updated_at FROM {} WHERE failure_id = ?1 ORDER BY created_at, id",
        spec.column, spec.table
    );
    let mut stmt = tx
        .prepare(&sql)
        .map_err(db_error("read_failure_artifacts"))?;
    let rows = stmt
        .query_map(params![failure_id.as_str()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
            ))
        })
        .map_err(db_error("read_failure_artifacts"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error("read_failure_artifacts"))?;
    rows.into_iter()
        .map(
            |(id, stored_failure_id, value, version, created_at, updated_at)| {
                let stored_failure_id = FailureId::parse(stored_failure_id)?;
                if stored_failure_id != *failure_id {
                    return Err(FailureServiceError::evidence_corrupt(
                        spec.subject_type,
                        &id,
                        "artifact parent does not match its query",
                    ));
                }
                Ok(ArtifactRow {
                    id,
                    failure_id: stored_failure_id,
                    value,
                    version,
                    created_at,
                    updated_at,
                })
            },
        )
        .collect()
}

fn read_artifact(
    tx: &Transaction<'_>,
    failure_id: &FailureId,
    artifact_id: &str,
    spec: ArtifactSpec,
) -> Result<Option<ArtifactRow>, FailureServiceError> {
    let sql = format!(
        "SELECT id, failure_id, {}, version, created_at, updated_at FROM {} WHERE failure_id = ?1 AND id = ?2",
        spec.column, spec.table
    );
    tx.query_row(&sql, params![failure_id.as_str(), artifact_id], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, i64>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, String>(5)?,
        ))
    })
    .optional()
    .map_err(db_error("read_failure_artifact"))?
    .map(
        |(id, stored_failure_id, value, version, created_at, updated_at)| {
            Ok(ArtifactRow {
                id,
                failure_id: FailureId::parse(stored_failure_id)?,
                value,
                version,
                created_at,
                updated_at,
            })
        },
    )
    .transpose()
}

fn artifact_json(row: &ArtifactRow, spec: ArtifactSpec) -> Value {
    let mut object = serde_json::Map::new();
    object.insert("id".into(), Value::String(row.id.clone()));
    object.insert(
        "failureId".into(),
        Value::String(row.failure_id.as_str().to_string()),
    );
    object.insert(spec.column.to_string(), Value::String(row.value.clone()));
    object.insert("version".into(), json!(row.version));
    object.insert("createdAt".into(), Value::String(row.created_at.clone()));
    object.insert("updatedAt".into(), Value::String(row.updated_at.clone()));
    Value::Object(object)
}

fn read_notes(
    tx: &Transaction<'_>,
    failure_id: &FailureId,
) -> Result<Vec<FailureNote>, FailureServiceError> {
    read_artifact_rows(tx, failure_id, NOTE_SPEC).map(|rows| {
        rows.into_iter()
            .map(|row| FailureNote {
                id: row.id,
                failure_id: row.failure_id,
                body: row.value,
                version: row.version,
                created_at: row.created_at,
                updated_at: row.updated_at,
            })
            .collect()
    })
}

fn read_hypotheses(
    tx: &Transaction<'_>,
    failure_id: &FailureId,
) -> Result<Vec<FailureHypothesis>, FailureServiceError> {
    read_artifact_rows(tx, failure_id, HYPOTHESIS_SPEC).map(|rows| {
        rows.into_iter()
            .map(|row| FailureHypothesis {
                id: row.id,
                failure_id: row.failure_id,
                statement: row.value,
                version: row.version,
                created_at: row.created_at,
                updated_at: row.updated_at,
            })
            .collect()
    })
}

fn read_experiment_plans(
    tx: &Transaction<'_>,
    failure_id: &FailureId,
) -> Result<Vec<FailureExperimentPlan>, FailureServiceError> {
    read_artifact_rows(tx, failure_id, PLAN_SPEC).map(|rows| {
        rows.into_iter()
            .map(|row| FailureExperimentPlan {
                id: row.id,
                failure_id: row.failure_id,
                description: row.value,
                version: row.version,
                created_at: row.created_at,
                updated_at: row.updated_at,
            })
            .collect()
    })
}

impl Db {
    fn create_artifact(
        &self,
        failure_id: &FailureId,
        value: &str,
        actor: MutationActor,
        spec: ArtifactSpec,
    ) -> Result<FailureMutationResult<ArtifactRow>, FailureServiceError> {
        let value = normalize_required(value, 50_000, spec.column)?;
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_create_failure_artifact"))?;
        read_failure(&tx, failure_id)?
            .ok_or_else(|| FailureServiceError::failure_not_found(failure_id, None))?;
        let now = now_rfc3339_millis();
        let row = ArtifactRow {
            id: generate_prefixed_id(spec.id_prefix),
            failure_id: failure_id.clone(),
            value,
            version: 1,
            created_at: now.clone(),
            updated_at: now.clone(),
        };
        let sql = format!(
            "INSERT INTO {} (id, failure_id, {}, version, created_at, updated_at) VALUES (?1, ?2, ?3, 1, ?4, ?4)",
            spec.table, spec.column
        );
        tx.execute(&sql, params![row.id, failure_id.as_str(), row.value, now])
            .map_err(db_error("create_failure_artifact"))?;
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, failure_id.as_str()],
        )
        .map_err(db_error("touch_failure_activity"))?;
        let after = artifact_json(&row, spec);
        let activity = append_activity(
            &tx,
            failure_id,
            ActivityAppend {
                event_kind: spec.created_event,
                subject_type: spec.subject_type,
                subject_id: &row.id,
                before: None,
                after: Some(&after),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        tx.commit()
            .map_err(db_error("commit_create_failure_artifact"))?;
        Ok(FailureMutationResult {
            value: row,
            activity: Some(activity),
        })
    }

    fn update_artifact(
        &self,
        failure_id: &FailureId,
        artifact_id: &str,
        expected_version: i64,
        value: &str,
        actor: MutationActor,
        spec: ArtifactSpec,
    ) -> Result<FailureMutationResult<ArtifactRow>, FailureServiceError> {
        if expected_version < 1 {
            return Err(FailureServiceError::validation(
                "expectedVersion",
                "must be at least 1",
            ));
        }
        let value = normalize_required(value, 50_000, spec.column)?;
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_update_failure_artifact"))?;
        let before = read_artifact(&tx, failure_id, artifact_id, spec)?.ok_or_else(|| {
            FailureServiceError::failure_not_found(
                failure_id,
                Some((spec.resource_id_detail, artifact_id)),
            )
        })?;
        if before.version != expected_version {
            return Err(FailureServiceError::version_conflict(
                spec.subject_type,
                artifact_id,
                expected_version,
                before.version,
            ));
        }
        if before.value == value {
            tx.commit()
                .map_err(db_error("commit_noop_artifact_update"))?;
            return Ok(FailureMutationResult {
                value: before,
                activity: None,
            });
        }
        let now = now_rfc3339_millis();
        let after = ArtifactRow {
            id: before.id.clone(),
            failure_id: before.failure_id.clone(),
            value,
            version: before.version + 1,
            created_at: before.created_at.clone(),
            updated_at: now.clone(),
        };
        let sql = format!(
            "UPDATE {} SET {} = ?1, version = version + 1, updated_at = ?2 WHERE failure_id = ?3 AND id = ?4 AND version = ?5",
            spec.table, spec.column
        );
        let changed = tx
            .execute(
                &sql,
                params![
                    after.value,
                    now,
                    failure_id.as_str(),
                    artifact_id,
                    expected_version,
                ],
            )
            .map_err(db_error("update_failure_artifact"))?;
        if changed != 1 {
            return Err(FailureServiceError::version_conflict(
                spec.subject_type,
                artifact_id,
                expected_version,
                before.version,
            ));
        }
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, failure_id.as_str()],
        )
        .map_err(db_error("touch_failure_activity"))?;
        let before_json = artifact_json(&before, spec);
        let after_json = artifact_json(&after, spec);
        let activity = append_activity(
            &tx,
            failure_id,
            ActivityAppend {
                event_kind: spec.updated_event,
                subject_type: spec.subject_type,
                subject_id: artifact_id,
                before: Some(&before_json),
                after: Some(&after_json),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        tx.commit()
            .map_err(db_error("commit_update_failure_artifact"))?;
        Ok(FailureMutationResult {
            value: after,
            activity: Some(activity),
        })
    }

    fn delete_artifact(
        &self,
        input: DeleteArtifactInput,
        actor: MutationActor,
        spec: ArtifactSpec,
    ) -> Result<FailureMutationResult<DeleteResult>, FailureServiceError> {
        if input.expected_version < 1 {
            return Err(FailureServiceError::validation(
                "expectedVersion",
                "must be at least 1",
            ));
        }
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_delete_failure_artifact"))?;
        let before =
            read_artifact(&tx, &input.failure_id, &input.artifact_id, spec)?.ok_or_else(|| {
                FailureServiceError::failure_not_found(
                    &input.failure_id,
                    Some((spec.resource_id_detail, &input.artifact_id)),
                )
            })?;
        if before.version != input.expected_version {
            return Err(FailureServiceError::version_conflict(
                spec.subject_type,
                &input.artifact_id,
                input.expected_version,
                before.version,
            ));
        }
        let sql = format!(
            "DELETE FROM {} WHERE failure_id = ?1 AND id = ?2 AND version = ?3",
            spec.table
        );
        tx.execute(
            &sql,
            params![
                input.failure_id.as_str(),
                input.artifact_id,
                input.expected_version,
            ],
        )
        .map_err(db_error("delete_failure_artifact"))?;
        let now = now_rfc3339_millis();
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, input.failure_id.as_str()],
        )
        .map_err(db_error("touch_failure_activity"))?;
        let before_json = artifact_json(&before, spec);
        let activity = append_activity(
            &tx,
            &input.failure_id,
            ActivityAppend {
                event_kind: spec.deleted_event,
                subject_type: spec.subject_type,
                subject_id: &input.artifact_id,
                before: Some(&before_json),
                after: None,
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        tx.commit()
            .map_err(db_error("commit_delete_failure_artifact"))?;
        Ok(FailureMutationResult {
            value: DeleteResult { deleted: true },
            activity: Some(activity),
        })
    }

    pub fn create_failure_note(
        &self,
        input: CreateNoteInput,
        actor: MutationActor,
    ) -> Result<FailureMutationResult<FailureNote>, FailureServiceError> {
        self.create_artifact(&input.failure_id, &input.body, actor, NOTE_SPEC)
            .map(|result| FailureMutationResult {
                value: FailureNote {
                    id: result.value.id,
                    failure_id: result.value.failure_id,
                    body: result.value.value,
                    version: result.value.version,
                    created_at: result.value.created_at,
                    updated_at: result.value.updated_at,
                },
                activity: result.activity,
            })
    }

    pub fn update_failure_note(
        &self,
        input: UpdateNoteInput,
        actor: MutationActor,
    ) -> Result<FailureMutationResult<FailureNote>, FailureServiceError> {
        self.update_artifact(
            &input.failure_id,
            &input.note_id,
            input.expected_version,
            &input.body,
            actor,
            NOTE_SPEC,
        )
        .map(|result| FailureMutationResult {
            value: FailureNote {
                id: result.value.id,
                failure_id: result.value.failure_id,
                body: result.value.value,
                version: result.value.version,
                created_at: result.value.created_at,
                updated_at: result.value.updated_at,
            },
            activity: result.activity,
        })
    }

    pub fn delete_failure_note(
        &self,
        input: DeleteArtifactInput,
        actor: MutationActor,
    ) -> Result<FailureMutationResult<DeleteResult>, FailureServiceError> {
        self.delete_artifact(input, actor, NOTE_SPEC)
    }

    pub fn create_failure_hypothesis(
        &self,
        input: CreateHypothesisInput,
        actor: MutationActor,
    ) -> Result<FailureMutationResult<FailureHypothesis>, FailureServiceError> {
        self.create_artifact(&input.failure_id, &input.statement, actor, HYPOTHESIS_SPEC)
            .map(|result| FailureMutationResult {
                value: FailureHypothesis {
                    id: result.value.id,
                    failure_id: result.value.failure_id,
                    statement: result.value.value,
                    version: result.value.version,
                    created_at: result.value.created_at,
                    updated_at: result.value.updated_at,
                },
                activity: result.activity,
            })
    }

    pub fn update_failure_hypothesis(
        &self,
        input: UpdateHypothesisInput,
        actor: MutationActor,
    ) -> Result<FailureMutationResult<FailureHypothesis>, FailureServiceError> {
        self.update_artifact(
            &input.failure_id,
            &input.hypothesis_id,
            input.expected_version,
            &input.statement,
            actor,
            HYPOTHESIS_SPEC,
        )
        .map(|result| FailureMutationResult {
            value: FailureHypothesis {
                id: result.value.id,
                failure_id: result.value.failure_id,
                statement: result.value.value,
                version: result.value.version,
                created_at: result.value.created_at,
                updated_at: result.value.updated_at,
            },
            activity: result.activity,
        })
    }

    pub fn delete_failure_hypothesis(
        &self,
        input: DeleteArtifactInput,
        actor: MutationActor,
    ) -> Result<FailureMutationResult<DeleteResult>, FailureServiceError> {
        self.delete_artifact(input, actor, HYPOTHESIS_SPEC)
    }

    pub fn create_failure_experiment_plan(
        &self,
        input: CreateExperimentPlanInput,
        actor: MutationActor,
    ) -> Result<FailureMutationResult<FailureExperimentPlan>, FailureServiceError> {
        self.create_artifact(&input.failure_id, &input.description, actor, PLAN_SPEC)
            .map(|result| FailureMutationResult {
                value: FailureExperimentPlan {
                    id: result.value.id,
                    failure_id: result.value.failure_id,
                    description: result.value.value,
                    version: result.value.version,
                    created_at: result.value.created_at,
                    updated_at: result.value.updated_at,
                },
                activity: result.activity,
            })
    }

    pub fn update_failure_experiment_plan(
        &self,
        input: UpdateExperimentPlanInput,
        actor: MutationActor,
    ) -> Result<FailureMutationResult<FailureExperimentPlan>, FailureServiceError> {
        self.update_artifact(
            &input.failure_id,
            &input.plan_id,
            input.expected_version,
            &input.description,
            actor,
            PLAN_SPEC,
        )
        .map(|result| FailureMutationResult {
            value: FailureExperimentPlan {
                id: result.value.id,
                failure_id: result.value.failure_id,
                description: result.value.value,
                version: result.value.version,
                created_at: result.value.created_at,
                updated_at: result.value.updated_at,
            },
            activity: result.activity,
        })
    }

    pub fn delete_failure_experiment_plan(
        &self,
        input: DeleteArtifactInput,
        actor: MutationActor,
    ) -> Result<FailureMutationResult<DeleteResult>, FailureServiceError> {
        self.delete_artifact(input, actor, PLAN_SPEC)
    }
}

impl Db {
    pub fn list_failure_summaries(
        &self,
        input: ListFailuresInput,
    ) -> Result<ListFailuresPage, FailureServiceError> {
        let limit = input.limit.unwrap_or(50);
        if !(1..=100).contains(&limit) {
            return Err(FailureServiceError::validation(
                "limit",
                "must be between 1 and 100",
            ));
        }
        let mut include_investigating = input.statuses.is_empty();
        let mut include_paused = input.statuses.is_empty();
        let mut include_dismissed = input.statuses.is_empty();
        let mut include_fixed = input.statuses.is_empty();
        for raw in input.statuses {
            match raw.trim() {
                "investigating" => include_investigating = true,
                "paused" => include_paused = true,
                "dismissed" => include_dismissed = true,
                "fixed" => include_fixed = true,
                "verified" => {
                    return Err(FailureServiceError::validation(
                        "statuses",
                        "verified is evidence, not a Failure status",
                    ))
                }
                _ => {
                    return Err(FailureServiceError::validation(
                        "statuses",
                        "contains an unknown Failure status",
                    ))
                }
            }
        }
        let (owner_mode, owner_exact) = match input.owner_label {
            OwnerLabelFilter::Any => (0i64, None),
            OwnerLabelFilter::Unowned => (1i64, None),
            OwnerLabelFilter::Exact(value) => {
                (2i64, Some(normalize_required(&value, 120, "ownerLabel")?))
            }
        };
        let cursor = input
            .after
            .as_deref()
            .map(FailureCursor::decode)
            .transpose()?;
        let cursor_time = cursor
            .as_ref()
            .map(|cursor| cursor.last_activity_at.as_str());
        let cursor_id = cursor.as_ref().map(|cursor| cursor.id.as_str());

        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn
            .prepare(
                r#"
                SELECT f.id, f.display_number, f.title, f.status, f.owner_label, f.version,
                       f.created_at, f.updated_at, f.last_activity_at, l.trace_id, s.completeness
                FROM failures f
                JOIN failure_trace_links l
                  ON l.failure_id = f.id AND l.role = 'source'
                JOIN failure_evidence_snapshots s ON s.failure_id = f.id
                WHERE ((?1 = 1 AND f.status = 'investigating')
                    OR (?2 = 1 AND f.status = 'paused')
                    OR (?3 = 1 AND f.status = 'dismissed')
                    OR (?4 = 1 AND f.status = 'fixed'))
                  AND (?5 = 0
                    OR (?5 = 1 AND f.owner_label IS NULL)
                    OR (?5 = 2 AND f.owner_label = ?6))
                  AND (?7 IS NULL
                    OR f.last_activity_at < ?7
                    OR (f.last_activity_at = ?7 AND f.id < ?8))
                ORDER BY f.last_activity_at DESC, f.id DESC
                LIMIT ?9
                "#,
            )
            .map_err(db_error("list_failures"))?;
        let rows = stmt
            .query_map(
                params![
                    if include_investigating { 1 } else { 0 },
                    if include_paused { 1 } else { 0 },
                    if include_dismissed { 1 } else { 0 },
                    if include_fixed { 1 } else { 0 },
                    owner_mode,
                    owner_exact,
                    cursor_time,
                    cursor_id,
                    limit + 1,
                ],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, Option<String>>(4)?,
                        row.get::<_, i64>(5)?,
                        row.get::<_, String>(6)?,
                        row.get::<_, String>(7)?,
                        row.get::<_, String>(8)?,
                        row.get::<_, String>(9)?,
                        row.get::<_, String>(10)?,
                    ))
                },
            )
            .map_err(db_error("list_failures"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error("list_failures"))?;
        drop(stmt);
        let mut items = rows
            .into_iter()
            .map(
                |(
                    id,
                    display_number,
                    title,
                    status,
                    owner_label,
                    version,
                    created_at,
                    updated_at,
                    last_activity_at,
                    source_trace_id,
                    completeness,
                )| {
                    let id = FailureId::parse(id)?;
                    let outcome_contract_state =
                        super::verification::read_outcome_contract_state(&conn, &id)?;
                    Ok(FailureSummary {
                        failure: Failure {
                            id,
                            display_number,
                            title,
                            status: FailureStatus::from_stored(&status)?,
                            owner_label,
                            version,
                            created_at,
                            updated_at,
                            last_activity_at,
                            outcome_contract_state,
                        },
                        source_trace_id,
                        evidence_completeness: EvidenceCompleteness::from_stored(&completeness)?,
                    })
                },
            )
            .collect::<Result<Vec<_>, FailureServiceError>>()?;
        let has_more = items.len() > limit as usize;
        if has_more {
            items.truncate(limit as usize);
        }
        let next_cursor = if has_more {
            items
                .last()
                .map(|item| FailureCursor {
                    version: 1,
                    last_activity_at: item.failure.last_activity_at.clone(),
                    id: item.failure.id.clone(),
                })
                .map(|cursor| cursor.encode())
                .transpose()?
        } else {
            None
        };
        Ok(ListFailuresPage { items, next_cursor })
    }

    pub fn update_failure_record(
        &self,
        input: UpdateFailureInput,
        actor: MutationActor,
    ) -> Result<FailureMutationResult<Failure>, FailureServiceError> {
        if input.expected_version < 1 {
            return Err(FailureServiceError::validation(
                "expectedVersion",
                "must be at least 1",
            ));
        }
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_update_failure"))?;
        let before = read_failure(&tx, &input.failure_id)?
            .ok_or_else(|| FailureServiceError::failure_not_found(&input.failure_id, None))?;
        if before.version != input.expected_version {
            return Err(FailureServiceError::version_conflict(
                "failure",
                input.failure_id.as_str(),
                input.expected_version,
                before.version,
            ));
        }
        let title = input
            .patch
            .title
            .as_deref()
            .map(|title| normalize_required(title, 200, "title"))
            .transpose()?
            .unwrap_or_else(|| before.title.clone());
        let status = input
            .patch
            .status
            .as_deref()
            .map(|status| FailureStatus::parse_write(status, before.status))
            .transpose()?
            .unwrap_or(before.status);
        let owner_label = match input.patch.owner_label {
            Some(owner_label) => normalize_optional(owner_label, 120, "ownerLabel")?,
            None => before.owner_label.clone(),
        };
        if title == before.title && status == before.status && owner_label == before.owner_label {
            tx.commit()
                .map_err(db_error("commit_noop_failure_update"))?;
            return Ok(FailureMutationResult {
                value: before,
                activity: None,
            });
        }
        let now = now_rfc3339_millis();
        let after = Failure {
            id: before.id.clone(),
            display_number: before.display_number,
            title,
            status,
            owner_label,
            version: before.version + 1,
            created_at: before.created_at.clone(),
            updated_at: now.clone(),
            last_activity_at: now.clone(),
            outcome_contract_state: before.outcome_contract_state,
        };
        let changed = tx
            .execute(
                r#"
                UPDATE failures
                SET title = ?1, status = ?2, owner_label = ?3, version = version + 1,
                    updated_at = ?4, last_activity_at = ?4
                WHERE id = ?5 AND version = ?6
                "#,
                params![
                    after.title,
                    after.status.as_str(),
                    after.owner_label,
                    now,
                    input.failure_id.as_str(),
                    input.expected_version,
                ],
            )
            .map_err(db_error("update_failure"))?;
        if changed != 1 {
            return Err(FailureServiceError::version_conflict(
                "failure",
                input.failure_id.as_str(),
                input.expected_version,
                before.version,
            ));
        }
        let before_json = serde_json::to_value(&before)
            .map_err(|_| FailureServiceError::internal("serialize_failure_revision", false))?;
        let after_json = serde_json::to_value(&after)
            .map_err(|_| FailureServiceError::internal("serialize_failure_revision", false))?;
        let event_kind = if before.status == FailureStatus::Fixed
            && after.status == FailureStatus::Investigating
        {
            "failure_reopened"
        } else {
            "failure_updated"
        };
        let activity = append_activity(
            &tx,
            &input.failure_id,
            ActivityAppend {
                event_kind,
                subject_type: "failure",
                subject_id: input.failure_id.as_str(),
                before: Some(&before_json),
                after: Some(&after_json),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        if event_kind == "failure_reopened" {
            let mut analytics_event = super::analytics::AnalyticsEvent::new(
                super::analytics::AnalyticsEventName::FailureReopened,
                format!("{}:{}", input.failure_id.as_str(), after.version),
            );
            analytics_event.failure_id = Some(input.failure_id.as_str().to_string());
            analytics_event.outcome = Some("reopened");
            analytics_event.actor_channel = Some(match actor.kind {
                ActorKind::DesktopUser => "desktop",
                ActorKind::IdeAgent => "mcp",
                ActorKind::System => "system",
            });
            self.enqueue_analytics_tx(&tx, &analytics_event)
                .map_err(db_error("enqueue_failure_reopened_analytics"))?;
        }
        tx.commit().map_err(db_error("commit_update_failure"))?;
        Ok(FailureMutationResult {
            value: after,
            activity: Some(activity),
        })
    }

    pub fn delete_failure_aggregate(
        &self,
        input: DeleteFailureInput,
    ) -> Result<Vec<String>, FailureServiceError> {
        if input.expected_version < 1 {
            return Err(FailureServiceError::validation(
                "expectedVersion",
                "must be at least 1",
            ));
        }
        let mut conn = self.conn.lock().expect("db lock");
        let _authorization = self.authorize_aggregate_delete();
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_delete_failure"))?;
        let failure = read_failure(&tx, &input.failure_id)?
            .ok_or_else(|| FailureServiceError::failure_not_found(&input.failure_id, None))?;
        if failure.version != input.expected_version {
            return Err(FailureServiceError::version_conflict(
                "failure",
                input.failure_id.as_str(),
                input.expected_version,
                failure.version,
            ));
        }
        if failure.display_number != input.confirm_display_number {
            return Err(FailureServiceError::validation(
                "confirmDisplayNumber",
                "must exactly match the current Failure display number",
            ));
        }
        let mut stmt = tx
            .prepare(
                r#"
                SELECT p.sha256
                FROM failure_evidence_payload_pins p
                JOIN failure_evidence_snapshots s ON s.id = p.snapshot_id
                WHERE s.failure_id = ?1
                UNION
                SELECT p.sha256
                FROM branch_execution_payload_pins p
                JOIN branch_execution_snapshots s ON s.id = p.snapshot_id
                WHERE s.failure_id = ?1
                UNION
                SELECT p.sha256
                FROM failure_verification_payload_pins p
                JOIN failure_verification_snapshots s ON s.id = p.snapshot_id
                WHERE s.failure_id = ?1
                "#,
            )
            .map_err(db_error("read_failure_delete_pins"))?;
        let shas = stmt
            .query_map(params![input.failure_id.as_str()], |row| {
                row.get::<_, String>(0)
            })
            .map_err(db_error("read_failure_delete_pins"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error("read_failure_delete_pins"))?;
        drop(stmt);
        // Regression attempts point at their aggregate with ON DELETE SET NULL
        // so ordinary trace cleanup never erases their identity. During an
        // authorized aggregate delete, remove those child attempts first;
        // otherwise the FK action would transiently violate the immutable
        // purpose/recipe pin before the Failure cascade reaches the attempt.
        tx.execute(
            r#"
            DELETE FROM failure_verification_attempts
            WHERE failure_id = ?1 AND purpose = 'regression_rerun'
            "#,
            params![input.failure_id.as_str()],
        )
        .map_err(db_error("delete_failure_regression_attempts"))?;
        tx.execute(
            "DELETE FROM local_export_audit WHERE subject_type = 'failure' AND subject_id = ?1",
            params![input.failure_id.as_str()],
        )
        .map_err(db_error("delete_failure_export_audit"))?;
        tx.execute(
            "DELETE FROM failures WHERE id = ?1",
            params![input.failure_id.as_str()],
        )
        .map_err(db_error("delete_failure"))?;
        let mut orphaned = Vec::new();
        for sha in shas {
            let refs: i64 = tx
                .query_row(
                    r#"
                    SELECT
                      (SELECT COUNT(*) FROM payload_refs WHERE sha256 = ?1) +
                      (SELECT COUNT(*) FROM failure_evidence_payload_pins WHERE sha256 = ?1) +
                      (SELECT COUNT(*) FROM branch_execution_payload_pins WHERE sha256 = ?1) +
                      (SELECT COUNT(*) FROM failure_verification_payload_pins WHERE sha256 = ?1)
                    "#,
                    params![sha],
                    |row| row.get(0),
                )
                .map_err(db_error("check_failure_delete_payload_refs"))?;
            if refs == 0 {
                tx.execute("DELETE FROM payloads WHERE sha256 = ?1", params![sha])
                    .map_err(db_error("delete_failure_orphan_payload"))?;
                orphaned.push(sha);
            }
        }
        tx.commit().map_err(db_error("commit_delete_failure"))?;
        Ok(orphaned)
    }
}

fn load_snapshot(
    tx: &Transaction<'_>,
    blobs: &BlobStore,
    failure_id: &FailureId,
) -> Result<EvidenceSnapshot, FailureServiceError> {
    let summary = read_snapshot_summary(tx, failure_id)?.ok_or_else(|| {
        FailureServiceError::evidence_corrupt(
            "snapshot",
            failure_id.as_str(),
            "Failure snapshot is missing",
        )
    })?;
    if summary.schema_version != EVIDENCE_SCHEMA_VERSION {
        return Err(FailureServiceError::evidence_corrupt(
            "snapshot",
            &summary.id,
            "snapshot schema version is unsupported",
        ));
    }
    let trace = tx
        .query_row(
            r#"
            SELECT trace_id, service_name, agent_name, started_at_ns, ended_at_ns,
                   reported_span_count, has_otel_error, manual_failed
            FROM failure_evidence_traces WHERE snapshot_id = ?1
            "#,
            params![summary.id],
            |row| {
                Ok(EvidenceTrace {
                    trace_id: row.get(0)?,
                    service_name: row.get(1)?,
                    agent_name: row.get(2)?,
                    started_at_ns: row.get(3)?,
                    ended_at_ns: row.get(4)?,
                    reported_span_count: row.get(5)?,
                    has_otel_error: row.get::<_, i64>(6)? != 0,
                    manual_failed: row.get::<_, i64>(7)? != 0,
                })
            },
        )
        .optional()
        .map_err(db_error("read_failure_evidence_trace"))?
        .ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "trace",
                &summary.source_trace_id,
                "snapshot trace row is missing",
            )
        })?;
    if trace.trace_id != summary.source_trace_id {
        return Err(FailureServiceError::evidence_corrupt(
            "trace",
            &trace.trace_id,
            "snapshot source trace identifiers disagree",
        ));
    }

    let mut stmt = tx
        .prepare(
            r#"
            SELECT span_id, parent_span_id, name, kind, debrix_kind, status_code,
                   status_message, start_time_unix_nano, end_time_unix_nano, service_name
            FROM failure_evidence_spans WHERE snapshot_id = ?1 ORDER BY span_id
            "#,
        )
        .map_err(db_error("read_failure_evidence_spans"))?;
    let raw_spans = stmt
        .query_map(params![summary.id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, i64>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, i64>(7)?,
                row.get::<_, i64>(8)?,
                row.get::<_, Option<String>>(9)?,
            ))
        })
        .map_err(db_error("read_failure_evidence_spans"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error("read_failure_evidence_spans"))?;
    drop(stmt);

    let mut evidence_spans = Vec::with_capacity(raw_spans.len());
    let mut source_spans = Vec::with_capacity(raw_spans.len());
    for (
        span_id,
        parent_span_id,
        name,
        kind,
        debrix_kind,
        status_code,
        status_message,
        start_time_unix_nano,
        end_time_unix_nano,
        service_name,
    ) in raw_spans
    {
        let mut attrs = tx
            .prepare(
                r#"
                SELECT ordinal, key, value FROM failure_evidence_attributes
                WHERE snapshot_id = ?1 AND span_id = ?2 ORDER BY ordinal
                "#,
            )
            .map_err(db_error("read_failure_evidence_attributes"))?;
        let attributes = attrs
            .query_map(params![summary.id, span_id], |row| {
                Ok(EvidenceAttribute {
                    ordinal: row.get(0)?,
                    key: row.get(1)?,
                    value: row.get(2)?,
                })
            })
            .map_err(db_error("read_failure_evidence_attributes"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error("read_failure_evidence_attributes"))?;
        let mut event_stmt = tx
            .prepare(
                r#"
                SELECT ordinal, name, time_unix_nano, attributes_json
                FROM failure_evidence_events
                WHERE snapshot_id = ?1 AND span_id = ?2 ORDER BY ordinal
                "#,
            )
            .map_err(db_error("read_failure_evidence_events"))?;
        let raw_events = event_stmt
            .query_map(params![summary.id, span_id], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, Option<String>>(3)?,
                ))
            })
            .map_err(db_error("read_failure_evidence_events"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error("read_failure_evidence_events"))?;
        let events = raw_events
            .into_iter()
            .map(|(ordinal, name, time_unix_nano, raw)| {
                let attributes = raw
                    .map(|raw| {
                        serde_json::from_str(&raw)
                            .map(canonicalize_json)
                            .map_err(|_| {
                                FailureServiceError::evidence_corrupt(
                                    "event",
                                    &format!("{}:{ordinal}", span_id),
                                    "stored event JSON is invalid",
                                )
                            })
                    })
                    .transpose()?;
                Ok(EvidenceEvent {
                    ordinal,
                    name,
                    time_unix_nano,
                    attributes,
                })
            })
            .collect::<Result<Vec<_>, FailureServiceError>>()?;
        source_spans.push(SourceSpan {
            span_id: span_id.clone(),
            parent_span_id: parent_span_id.clone(),
            name: name.clone(),
            kind,
            debrix_kind: debrix_kind.clone(),
            status_code,
            status_message: status_message.clone(),
            start_time_unix_nano,
            end_time_unix_nano,
            service_name: service_name.clone(),
            attributes: attributes
                .iter()
                .map(|attr| (attr.ordinal, attr.key.clone(), attr.value.clone()))
                .collect(),
            events: events
                .iter()
                .map(|event| {
                    (
                        event.ordinal,
                        event.name.clone(),
                        event.time_unix_nano,
                        event.attributes.clone(),
                    )
                })
                .collect(),
        });
        evidence_spans.push(EvidenceSpan {
            span_id,
            parent_span_id,
            name,
            kind,
            debrix_kind,
            status_code,
            status_message,
            start_time_unix_nano,
            end_time_unix_nano,
            service_name,
            attributes,
            events,
        });
    }

    let mut pins = tx
        .prepare(
            r#"
            SELECT sha256, kind, service_name, agent_name, bytes, original_bytes, truncated
            FROM failure_evidence_payload_pins WHERE snapshot_id = ?1 ORDER BY sha256
            "#,
        )
        .map_err(db_error("read_failure_payload_pins"))?;
    let payload_pins = pins
        .query_map(params![summary.id], |row| {
            Ok(EvidencePayloadPin {
                sha256: row.get(0)?,
                kind: row.get(1)?,
                service_name: row.get(2)?,
                agent_name: row.get(3)?,
                bytes: row.get(4)?,
                original_bytes: row.get(5)?,
                truncated: row.get::<_, i64>(6)? != 0,
            })
        })
        .map_err(db_error("read_failure_payload_pins"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error("read_failure_payload_pins"))?;
    for pin in &payload_pins {
        let payload_row_exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM payloads WHERE sha256 = ?1)",
                params![pin.sha256],
                |row| row.get(0),
            )
            .map_err(db_error("validate_failure_payload_pin"))?;
        if !payload_row_exists {
            return Err(FailureServiceError::evidence_corrupt(
                "payload_pin",
                &pin.sha256,
                "pinned payload row is missing",
            ));
        }
        let bytes = blobs.read_uncompressed(&pin.sha256).map_err(|_| {
            FailureServiceError::evidence_corrupt(
                "payload_pin",
                &pin.sha256,
                "pinned payload blob is missing or unreadable",
            )
        })?;
        if sha256_hex(&bytes) != pin.sha256 || bytes.len() as i64 != pin.bytes {
            return Err(FailureServiceError::evidence_corrupt(
                "payload_pin",
                &pin.sha256,
                "pinned payload hash or byte metadata does not match",
            ));
        }
    }

    let actual_attributes = evidence_spans
        .iter()
        .map(|span| span.attributes.len() as i64)
        .sum::<i64>();
    let actual_events = evidence_spans
        .iter()
        .map(|span| span.events.len() as i64)
        .sum::<i64>();
    if summary.span_count != evidence_spans.len() as i64
        || summary.attribute_count != actual_attributes
        || summary.event_count != actual_events
        || summary.payload_count != payload_pins.len() as i64
    {
        return Err(FailureServiceError::evidence_corrupt(
            "snapshot",
            &summary.id,
            "stored evidence counts do not match their rows",
        ));
    }
    let expected_partial: Vec<String> = payload_pins
        .iter()
        .filter(|pin| pin.truncated)
        .map(|pin| format!("payload_truncated:{}", pin.sha256))
        .collect();
    if expected_partial != summary.partial_reasons
        || (expected_partial.is_empty() && summary.completeness != EvidenceCompleteness::Complete)
        || (!expected_partial.is_empty() && summary.completeness != EvidenceCompleteness::Partial)
    {
        return Err(FailureServiceError::evidence_corrupt(
            "snapshot",
            &summary.id,
            "completeness metadata does not match pinned payloads",
        ));
    }
    let source = SourceEvidence {
        trace: trace.clone(),
        spans: source_spans,
        payloads: payload_pins.clone(),
        completeness: summary.completeness,
        partial_reasons: summary.partial_reasons.clone(),
    };
    validate_span_relationships(&source.spans, "snapshot_relationship")?;
    if evidence_digest(&source)? != summary.digest_sha256 {
        return Err(FailureServiceError::evidence_corrupt(
            "snapshot",
            &summary.id,
            "stored digest does not match the immutable evidence rows",
        ));
    }
    Ok(EvidenceSnapshot {
        summary,
        trace,
        spans: evidence_spans,
        payload_pins,
    })
}

fn load_failure_detail(
    tx: &Transaction<'_>,
    blobs: &BlobStore,
    failure_id: &FailureId,
) -> Result<FailureDetail, FailureServiceError> {
    let failure = read_failure(tx, failure_id)?
        .ok_or_else(|| FailureServiceError::failure_not_found(failure_id, None))?;
    let snapshot = load_snapshot(tx, blobs, failure_id)?;
    let mut links_stmt = tx
        .prepare(
            r#"
            SELECT id, role, trace_id, replay_session_id, created_at
            FROM failure_trace_links WHERE failure_id = ?1 ORDER BY created_at, id
            "#,
        )
        .map_err(db_error("read_failure_trace_links"))?;
    let trace_links = links_stmt
        .query_map(params![failure_id.as_str()], |row| {
            let role: String = row.get(1)?;
            Ok((
                row.get::<_, String>(0)?,
                role,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, String>(4)?,
            ))
        })
        .map_err(db_error("read_failure_trace_links"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error("read_failure_trace_links"))?
        .into_iter()
        .map(|(id, role, trace_id, replay_session_id, created_at)| {
            let role = match role.as_str() {
                "source" => TraceLinkRole::Source,
                "reproduction" => TraceLinkRole::Reproduction,
                _ => {
                    return Err(FailureServiceError::evidence_corrupt(
                        "trace_link",
                        &id,
                        "stored link role is invalid",
                    ))
                }
            };
            Ok(FailureTraceLink {
                id,
                failure_id: failure_id.clone(),
                role,
                trace_id,
                replay_session_id,
                created_at,
            })
        })
        .collect::<Result<Vec<_>, FailureServiceError>>()?;
    let source_links = trace_links
        .iter()
        .filter(|link| link.role == TraceLinkRole::Source)
        .collect::<Vec<_>>();
    if source_links.len() != 1 || source_links[0].trace_id != snapshot.summary.source_trace_id {
        return Err(FailureServiceError::evidence_corrupt(
            "trace_link",
            failure_id.as_str(),
            "Failure must have exactly one matching source link",
        ));
    }

    let notes = read_notes(tx, failure_id)?;
    let hypotheses = read_hypotheses(tx, failure_id)?;
    let experiment_plans = read_experiment_plans(tx, failure_id)?;
    let mut activity_stmt = tx
        .prepare(
            r#"
            SELECT id, sequence, event_kind, subject_type, subject_id, before_json,
                   after_json, actor_kind, actor_label, occurred_at
            FROM failure_activity WHERE failure_id = ?1 ORDER BY sequence
            "#,
        )
        .map_err(db_error("read_failure_activity"))?;
    let raw_activity = activity_stmt
        .query_map(params![failure_id.as_str()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, String>(8)?,
                row.get::<_, String>(9)?,
            ))
        })
        .map_err(db_error("read_failure_activity"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error("read_failure_activity"))?;
    let activity = raw_activity
        .into_iter()
        .map(
            |(
                id,
                sequence,
                event_kind,
                subject_type,
                subject_id,
                before_json,
                after_json,
                actor_kind,
                actor_label,
                occurred_at,
            )| {
                let parse = |raw: Option<String>| -> Result<Option<Value>, FailureServiceError> {
                    raw.map(|raw| {
                        serde_json::from_str(&raw).map_err(|_| {
                            FailureServiceError::evidence_corrupt(
                                "activity",
                                &id,
                                "revision JSON is invalid",
                            )
                        })
                    })
                    .transpose()
                };
                let kind = match actor_kind.as_str() {
                    "desktop_user" => ActorKind::DesktopUser,
                    "ide_agent" => ActorKind::IdeAgent,
                    "system" => ActorKind::System,
                    _ => {
                        return Err(FailureServiceError::evidence_corrupt(
                            "activity",
                            &id,
                            "actor kind is invalid",
                        ))
                    }
                };
                let before = parse(before_json)?;
                let after = parse(after_json)?;
                Ok(ActivityRevision {
                    id,
                    failure_id: failure_id.clone(),
                    sequence,
                    event_kind,
                    subject_type,
                    subject_id,
                    before,
                    after,
                    actor: MutationActor {
                        kind,
                        label: actor_label,
                    },
                    occurred_at,
                })
            },
        )
        .collect::<Result<Vec<_>, FailureServiceError>>()?;
    if activity
        .iter()
        .enumerate()
        .any(|(index, row)| row.sequence != index as i64 + 1)
    {
        return Err(FailureServiceError::evidence_corrupt(
            "activity",
            failure_id.as_str(),
            "activity sequence has a gap",
        ));
    }
    Ok(FailureDetail {
        failure,
        snapshot,
        trace_links,
        notes,
        hypotheses,
        experiment_plans,
        reproductions: Vec::new(),
        activity,
    })
}

impl Db {
    pub fn get_failure_detail(
        &self,
        blobs: &BlobStore,
        failure_id: &FailureId,
    ) -> Result<FailureDetail, FailureServiceError> {
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn.transaction().map_err(db_error("begin_get_failure"))?;
        let mut detail = load_failure_detail(&tx, blobs, failure_id)?;
        tx.commit().map_err(db_error("commit_get_failure"))?;
        drop(conn);
        detail.reproductions = self.list_failure_reproduction_attempts(failure_id)?;
        Ok(detail)
    }

    pub fn get_failure_payload_chunk(
        &self,
        blobs: &BlobStore,
        input: FailurePayloadChunkInput,
    ) -> Result<FailurePayloadChunk, FailureServiceError> {
        let input = input.validate()?;
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction()
            .map_err(db_error("begin_get_failure_payload_chunk"))?;
        let failure_exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM failures WHERE id = ?1)",
                params![input.failure_id.as_str()],
                |row| row.get(0),
            )
            .map_err(db_error("find_failure_payload_failure"))?;
        if !failure_exists {
            return Err(FailureServiceError::failure_not_found(
                &input.failure_id,
                None,
            ));
        }

        let pinned_bytes: Option<i64> = tx
            .query_row(
                r#"
                SELECT pin.bytes
                FROM failure_evidence_payload_pins pin
                JOIN failure_evidence_snapshots snapshot ON snapshot.id = pin.snapshot_id
                WHERE snapshot.failure_id = ?1 AND pin.sha256 = ?2
                "#,
                params![input.failure_id.as_str(), input.sha256],
                |row| row.get(0),
            )
            .optional()
            .map_err(db_error("find_failure_payload_pin"))?;
        let Some(pinned_bytes) = pinned_bytes else {
            return Err(FailureServiceError::failure_not_found(
                &input.failure_id,
                Some(("payload", &format!("sha256:{}", input.sha256))),
            ));
        };
        let payload_bytes: Option<i64> = tx
            .query_row(
                "SELECT bytes FROM payloads WHERE sha256 = ?1",
                params![input.sha256],
                |row| row.get(0),
            )
            .optional()
            .map_err(db_error("read_failure_payload_metadata"))?;
        let payload_bytes = payload_bytes.ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "payload_pin",
                &input.sha256,
                "pinned payload row is missing",
            )
        })?;
        if pinned_bytes < 0 || payload_bytes != pinned_bytes {
            return Err(FailureServiceError::evidence_corrupt(
                "payload_pin",
                &input.sha256,
                "pinned payload byte metadata does not match",
            ));
        }
        if !blobs.exists(&input.sha256) {
            return Err(FailureServiceError::evidence_corrupt(
                "payload_pin",
                &input.sha256,
                "pinned payload blob is missing",
            ));
        }
        let bytes = blobs.read_uncompressed(&input.sha256).map_err(|_| {
            FailureServiceError::evidence_corrupt(
                "payload_pin",
                &input.sha256,
                "pinned payload blob is unreadable",
            )
        })?;
        if bytes.len() as i64 != pinned_bytes || sha256_hex(&bytes) != input.sha256 {
            return Err(FailureServiceError::evidence_corrupt(
                "payload_pin",
                &input.sha256,
                "pinned payload hash or byte metadata does not match",
            ));
        }
        let text = std::str::from_utf8(&bytes).map_err(|_| {
            FailureServiceError::evidence_corrupt(
                "payload_pin",
                &input.sha256,
                "pinned payload is not UTF-8 text",
            )
        })?;
        let total_bytes = bytes.len() as u64;
        if input.offset > total_bytes {
            return Err(FailureServiceError::validation(
                "offset",
                "must not exceed the payload byte length",
            ));
        }
        let start = input.offset as usize;
        if !text.is_char_boundary(start) {
            return Err(FailureServiceError::validation(
                "offset",
                "must be a UTF-8 character boundary",
            ));
        }
        let mut end = input.offset.saturating_add(input.limit).min(total_bytes) as usize;
        while end > start && !text.is_char_boundary(end) {
            end -= 1;
        }
        let chunk = FailurePayloadChunk {
            offset: input.offset,
            text: text[start..end].to_owned(),
            next_offset: end as u64,
            total_bytes,
            done: end == bytes.len(),
        };
        tx.commit()
            .map_err(db_error("commit_get_failure_payload_chunk"))?;
        Ok(chunk)
    }
}
