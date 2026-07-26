use std::collections::{HashMap, HashSet};

use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde_json::{json, Value};

use super::{
    cursor_consumed, normalize_replay_mode, parse_cursor_json, replay_output_preview,
    replay_tool_key, Db, ReplayConsume, ReplaySession, ReplayTapeEntry,
};
use crate::failures::{
    generate_prefixed_id, now_rfc3339_millis, ActivityRevision, CancelFailureReproductionInput,
    FailureDetail, FailureErrorCode, FailureId, FailureReproductionAttempt,
    FailureReproductionPreview, FailureReproductionPreviewEntry, FailureServiceError,
    MutationActor, ReproductionStatus, ReproductionStatusComparison,
};
use crate::payloads::BlobStore;
use crate::semconv;

pub(super) const MIGRATION_V9: &str = r#"
CREATE TABLE replay_sessions_v9 (
  id TEXT PRIMARY KEY,
  source_trace_id TEXT NOT NULL,
  failure_id TEXT REFERENCES failures(id) ON DELETE CASCADE,
  source_snapshot_id TEXT REFERENCES failure_evidence_snapshots(id) ON DELETE CASCADE,
  source_evidence_digest TEXT,
  mode TEXT NOT NULL CHECK (mode IN ('tools_only', 'with_llm')),
  status TEXT NOT NULL CHECK (status IN ('armed', 'running', 'completed', 'cancelled', 'failed')),
  result_trace_id TEXT,
  result_seen_at TEXT,
  agent_name TEXT,
  tape_json TEXT NOT NULL,
  cursor_json TEXT,
  diff_json TEXT,
  created_at TEXT NOT NULL,
  started_at TEXT,
  updated_at TEXT NOT NULL,
  completed_at TEXT,
  failure_code TEXT,
  failure_message TEXT,
  CHECK (
    (failure_id IS NULL AND source_snapshot_id IS NULL AND source_evidence_digest IS NULL)
    OR
    (failure_id IS NOT NULL AND source_snapshot_id IS NOT NULL AND source_evidence_digest IS NOT NULL)
  ),
  CHECK (status = 'failed' OR (failure_code IS NULL AND failure_message IS NULL))
);

INSERT INTO replay_sessions_v9 (
  id, source_trace_id, failure_id, source_snapshot_id, source_evidence_digest,
  mode, status, result_trace_id, result_seen_at, agent_name, tape_json, cursor_json, diff_json,
  created_at, started_at, updated_at, completed_at, failure_code, failure_message
)
SELECT
  id,
  source_trace_id,
  NULL,
  NULL,
  NULL,
  CASE WHEN mode IN ('tools_only', 'with_llm') THEN mode ELSE 'tools_only' END,
  CASE
    WHEN status IN ('armed', 'running', 'completed', 'cancelled') THEN status
    ELSE 'cancelled'
  END,
  result_trace_id,
  NULL,
  agent_name,
  tape_json,
  cursor_json,
  diff_json,
  CASE
    WHEN instr(created_at, 'T') > 0 THEN created_at
    ELSE strftime('%Y-%m-%dT%H:%M:%fZ', created_at)
  END,
  CASE
    WHEN status IN ('running', 'completed')
    THEN CASE
      WHEN instr(created_at, 'T') > 0 THEN created_at
      ELSE strftime('%Y-%m-%dT%H:%M:%fZ', created_at)
    END
    ELSE NULL
  END,
  CASE
    WHEN instr(updated_at, 'T') > 0 THEN updated_at
    ELSE strftime('%Y-%m-%dT%H:%M:%fZ', updated_at)
  END,
  CASE
    WHEN completed_at IS NULL THEN NULL
    WHEN instr(completed_at, 'T') > 0 THEN completed_at
    ELSE strftime('%Y-%m-%dT%H:%M:%fZ', completed_at)
  END,
  NULL,
  NULL
FROM replay_sessions;

DROP TABLE replay_sessions;
ALTER TABLE replay_sessions_v9 RENAME TO replay_sessions;

CREATE INDEX idx_replay_sessions_status ON replay_sessions(status);
CREATE INDEX idx_replay_sessions_created ON replay_sessions(created_at DESC);
CREATE INDEX idx_replay_sessions_failure_created
  ON replay_sessions(failure_id, created_at DESC, id DESC);
CREATE UNIQUE INDEX uq_replay_one_active
  ON replay_sessions((1)) WHERE status IN ('armed', 'running');

DROP INDEX uq_failure_one_source;
DROP INDEX uq_source_trace_one_failure;
DROP INDEX idx_failure_trace_links_trace;
ALTER TABLE failure_trace_links RENAME TO failure_trace_links_v8;

CREATE TABLE failure_trace_links (
  id TEXT PRIMARY KEY,
  failure_id TEXT NOT NULL REFERENCES failures(id) ON DELETE CASCADE,
  role TEXT NOT NULL CHECK (role IN ('source', 'reproduction')),
  trace_id TEXT NOT NULL CHECK (length(trim(trace_id)) > 0),
  replay_session_id TEXT REFERENCES replay_sessions(id) ON DELETE CASCADE,
  created_at TEXT NOT NULL,
  CHECK (
    (role = 'source' AND replay_session_id IS NULL)
    OR
    (role = 'reproduction' AND replay_session_id IS NOT NULL)
  )
);

INSERT INTO failure_trace_links
SELECT * FROM failure_trace_links_v8;
DROP TABLE failure_trace_links_v8;

CREATE UNIQUE INDEX uq_failure_one_source
  ON failure_trace_links(failure_id) WHERE role = 'source';
CREATE UNIQUE INDEX uq_source_trace_one_failure
  ON failure_trace_links(trace_id) WHERE role = 'source';
CREATE INDEX idx_failure_trace_links_trace
  ON failure_trace_links(trace_id, role);
CREATE UNIQUE INDEX uq_failure_reproduction_session
  ON failure_trace_links(replay_session_id)
  WHERE role = 'reproduction' AND replay_session_id IS NOT NULL;

DROP TRIGGER failure_activity_no_update;
DROP TRIGGER failure_activity_no_delete;
DROP INDEX idx_failure_activity_parent;
ALTER TABLE failure_activity RENAME TO failure_activity_v8;

CREATE TABLE failure_activity (
  id TEXT PRIMARY KEY,
  failure_id TEXT NOT NULL REFERENCES failures(id) ON DELETE CASCADE,
  sequence INTEGER NOT NULL CHECK (sequence >= 1),
  event_kind TEXT NOT NULL CHECK (event_kind IN (
    'failure_created', 'failure_updated',
    'note_created', 'note_updated', 'note_deleted',
    'hypothesis_created', 'hypothesis_updated', 'hypothesis_deleted',
    'experiment_plan_created', 'experiment_plan_updated', 'experiment_plan_deleted',
    'trace_link_created', 'trace_link_deleted',
    'reproduction_armed', 'reproduction_running', 'reproduction_completed',
    'reproduction_cancelled', 'reproduction_failed'
  )),
  subject_type TEXT NOT NULL CHECK (subject_type IN (
    'failure', 'note', 'hypothesis', 'experiment_plan', 'trace_link', 'reproduction'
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

INSERT INTO failure_activity
SELECT * FROM failure_activity_v8;
DROP TABLE failure_activity_v8;

CREATE INDEX idx_failure_activity_parent ON failure_activity(failure_id, sequence DESC);
CREATE TRIGGER failure_activity_no_update BEFORE UPDATE ON failure_activity
BEGIN SELECT RAISE(ABORT, 'append-only failure activity'); END;
CREATE TRIGGER failure_activity_no_delete BEFORE DELETE ON failure_activity
WHEN debrix_failure_aggregate_delete_authorized() != 1
BEGIN SELECT RAISE(ABORT, 'append-only failure activity'); END;
"#;

#[derive(Debug, Clone)]
pub(crate) struct PreparedFailureReproduction {
    pub failure_id: FailureId,
    pub source_trace_id: String,
    pub source_snapshot_id: String,
    pub source_evidence_digest: String,
    pub mode: String,
    pub agent_name: Option<String>,
    pub tape: Vec<ReplayTapeEntry>,
}

fn replay_attribute<'a>(detail: &'a FailureDetail, span_id: &str, key: &str) -> Option<&'a str> {
    detail
        .snapshot
        .spans
        .iter()
        .find(|span| span.span_id == span_id)?
        .attributes
        .iter()
        .find(|attribute| attribute.key == key)
        .map(|attribute| attribute.value.as_str())
}

fn pinned_blob_text(
    detail: &FailureDetail,
    blobs: &BlobStore,
    blob_ref: &str,
) -> Result<Option<String>, FailureServiceError> {
    let sha = blob_ref.strip_prefix("sha256:").unwrap_or(blob_ref);
    if !detail
        .snapshot
        .payload_pins
        .iter()
        .any(|pin| pin.sha256 == sha)
    {
        return Err(FailureServiceError::evidence_corrupt(
            "payload_pin",
            sha,
            "replay output blob is not pinned by this Failure",
        ));
    }
    let bytes = blobs.read_uncompressed(sha).map_err(|_| {
        FailureServiceError::evidence_corrupt(
            "payload_pin",
            sha,
            "pinned replay output could not be read",
        )
    })?;
    String::from_utf8(bytes).map(Some).map_err(|_| {
        FailureServiceError::evidence_corrupt(
            "payload_pin",
            sha,
            "pinned replay output is not UTF-8",
        )
    })
}

pub(crate) fn prepare_failure_reproduction(
    detail: &FailureDetail,
    blobs: &BlobStore,
    mode: &str,
    llm_enabled_span_ids: Option<&[String]>,
) -> Result<PreparedFailureReproduction, FailureServiceError> {
    let mode = normalize_replay_mode(mode)
        .map_err(|_| FailureServiceError::validation("mode", "must be tools_only or with_llm"))?;
    if mode == "tools_only"
        && llm_enabled_span_ids
            .map(|ids| !ids.is_empty())
            .unwrap_or(false)
    {
        return Err(FailureServiceError::validation(
            "llmEnabledSpanIds",
            "must be empty for tools_only reproductions",
        ));
    }
    if mode == "with_llm"
        && llm_enabled_span_ids
            .map(|ids| ids.is_empty())
            .unwrap_or(false)
    {
        return Err(FailureServiceError::validation(
            "llmEnabledSpanIds",
            "must select at least one frozen LLM span",
        ));
    }

    let selected = llm_enabled_span_ids
        .map(|ids| ids.iter().map(String::as_str).collect::<HashSet<_>>())
        .unwrap_or_default();
    if llm_enabled_span_ids.is_some_and(|ids| selected.len() != ids.len()) {
        return Err(FailureServiceError::validation(
            "llmEnabledSpanIds",
            "must not contain duplicate span IDs",
        ));
    }
    let available_llm = detail
        .snapshot
        .spans
        .iter()
        .filter(|span| span.debrix_kind.as_deref() == Some("llm"))
        .map(|span| span.span_id.as_str())
        .collect::<HashSet<_>>();
    if mode == "with_llm" && selected.iter().any(|id| !available_llm.contains(id)) {
        return Err(FailureServiceError::validation(
            "llmEnabledSpanIds",
            "contains a span that is not an LLM span in this frozen snapshot",
        ));
    }

    let mut tape = Vec::new();
    for span in &detail.snapshot.spans {
        let kind = match span.debrix_kind.as_deref() {
            Some("mcp") => "mcp",
            Some("llm") if mode == "with_llm" => "llm",
            Some("tool") => "tool",
            _ => continue,
        };
        let output = if kind == "llm" {
            if let Some(value) =
                replay_attribute(detail, &span.span_id, semconv::attr::REPLAY_OUTPUT)
                    .filter(|value| !value.trim().is_empty())
            {
                Some(value.to_owned())
            } else if let Some(value) =
                replay_attribute(detail, &span.span_id, semconv::attr::RESPONSE)
                    .filter(|value| !value.trim().is_empty())
            {
                Some(value.to_owned())
            } else if let Some(blob_ref) =
                replay_attribute(detail, &span.span_id, semconv::attr::RESPONSE_BLOB_REF)
            {
                pinned_blob_text(detail, blobs, blob_ref)?
            } else {
                None
            }
        } else {
            replay_attribute(detail, &span.span_id, semconv::attr::REPLAY_OUTPUT)
                .filter(|value| !value.trim().is_empty())
                .map(str::to_owned)
        };
        let Some(output_json) = output else {
            continue;
        };
        if serde_json::from_str::<Value>(&output_json).is_err() {
            return Err(FailureServiceError::evidence_corrupt(
                "span",
                &span.span_id,
                "recorded replay output is not valid JSON",
            ));
        }
        let name = if kind == "llm" {
            span.name.clone()
        } else {
            replay_attribute(detail, &span.span_id, semconv::attr::TOOL_NAME)
                .or_else(|| replay_attribute(detail, &span.span_id, semconv::attr::MCP_TOOL))
                .unwrap_or(&span.name)
                .to_owned()
        };
        let server =
            replay_attribute(detail, &span.span_id, semconv::attr::MCP_SERVER).map(str::to_owned);
        let sequence_index =
            replay_attribute(detail, &span.span_id, semconv::attr::REPLAY_SEQUENCE_INDEX)
                .and_then(|value| value.parse::<i64>().ok())
                .unwrap_or(span.start_time_unix_nano);
        tape.push(ReplayTapeEntry {
            kind: kind.to_owned(),
            name,
            server,
            sequence_index,
            output_json: output_json.clone(),
            enabled: kind != "llm"
                || llm_enabled_span_ids.is_none()
                || selected.contains(span.span_id.as_str()),
            span_id: Some(span.span_id.clone()),
            preview: Some(replay_output_preview(&output_json)),
        });
    }
    tape.sort_by(|left, right| {
        left.sequence_index
            .cmp(&right.sequence_index)
            .then(left.span_id.cmp(&right.span_id))
    });
    if tape.is_empty() {
        return Err(FailureServiceError::replay_not_available(
            "the frozen snapshot has no recorded tool or MCP outputs",
        ));
    }
    if mode == "with_llm" && !tape.iter().any(|entry| entry.kind == "llm") {
        return Err(FailureServiceError::replay_not_available(
            "the frozen snapshot has no recorded LLM responses",
        ));
    }
    Ok(PreparedFailureReproduction {
        failure_id: detail.failure.id.clone(),
        source_trace_id: detail.snapshot.summary.source_trace_id.clone(),
        source_snapshot_id: detail.snapshot.summary.id.clone(),
        source_evidence_digest: detail.snapshot.summary.digest_sha256.clone(),
        mode: mode.to_owned(),
        agent_name: detail.snapshot.trace.agent_name.clone(),
        tape,
    })
}

pub(crate) fn preview_from_prepared(
    prepared: &PreparedFailureReproduction,
) -> FailureReproductionPreview {
    FailureReproductionPreview {
        failure_id: prepared.failure_id.clone(),
        source_snapshot_id: prepared.source_snapshot_id.clone(),
        source_evidence_digest: prepared.source_evidence_digest.clone(),
        mode: prepared.mode.clone(),
        entries: prepared
            .tape
            .iter()
            .map(|entry| FailureReproductionPreviewEntry {
                kind: entry.kind.clone(),
                name: entry.name.clone(),
                server: entry.server.clone(),
                sequence_index: entry.sequence_index,
                span_id: entry.span_id.clone(),
                preview: entry.preview.clone(),
            })
            .collect(),
        llm_total: prepared
            .tape
            .iter()
            .filter(|entry| entry.kind == "llm")
            .count(),
    }
}

fn parse_attempt(
    session: ReplaySession,
    result_trace_available: bool,
    result_trace_started_at_ns: Option<i64>,
) -> Result<FailureReproductionAttempt, FailureServiceError> {
    let failure_id = FailureId::parse(session.failure_id.clone().ok_or_else(|| {
        FailureServiceError::evidence_corrupt(
            "reproduction",
            &session.id,
            "Failure ownership is missing",
        )
    })?)?;
    let status_comparison = session
        .diff_json
        .as_deref()
        .map(serde_json::from_str::<ReproductionStatusComparison>)
        .transpose()
        .map_err(|_| {
            FailureServiceError::evidence_corrupt(
                "reproduction",
                &session.id,
                "stored status comparison is invalid",
            )
        })?;
    Ok(FailureReproductionAttempt {
        replay_session_id: session.id.clone(),
        failure_id,
        source_trace_id: session.source_trace_id,
        source_snapshot_id: session.source_snapshot_id.ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "reproduction",
                &session.id,
                "source snapshot reference is missing",
            )
        })?,
        source_evidence_digest: session.source_evidence_digest.ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "reproduction",
                &session.id,
                "source evidence digest is missing",
            )
        })?,
        mode: session.mode,
        status: ReproductionStatus::from_stored(&session.status, &session.id)?,
        consumed: session.consumed,
        tape_len: session.tape_len,
        llm_pinned: session.llm_pinned,
        llm_total: session.llm_total,
        result_trace_id: session.result_trace_id,
        result_trace_available,
        result_was_available: session.result_seen_at.is_some() || result_trace_available,
        result_trace_started_at_ns,
        created_at: session.created_at,
        started_at: session.started_at,
        updated_at: session.updated_at,
        completed_at: session.completed_at,
        failure_code: session.failure_code,
        failure_message: session.failure_message,
        status_comparison,
    })
}

impl Db {
    pub(crate) fn start_failure_reproduction_record(
        &self,
        prepared: PreparedFailureReproduction,
        actor: MutationActor,
    ) -> Result<FailureReproductionAttempt, FailureServiceError> {
        let now = now_rfc3339_millis();
        let id = generate_prefixed_id("replay");
        let tape_json = serde_json::to_string(&prepared.tape)
            .map_err(|_| FailureServiceError::internal("serialize_reproduction_tape", false))?;
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(super::failures::db_error(
                "begin_start_failure_reproduction",
            ))?;
        let stored = tx
            .query_row(
                "SELECT digest_sha256 FROM failure_evidence_snapshots WHERE id = ?1 AND failure_id = ?2",
                params![
                    prepared.source_snapshot_id,
                    prepared.failure_id.as_str()
                ],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(super::failures::db_error("validate_reproduction_snapshot"))?;
        if stored.as_deref() != Some(prepared.source_evidence_digest.as_str()) {
            return Err(FailureServiceError::evidence_corrupt(
                "snapshot",
                &prepared.source_snapshot_id,
                "snapshot digest changed before reproduction could be armed",
            ));
        }
        if let Some(active_id) = tx
            .query_row(
                r#"
                SELECT id FROM failure_verification_attempts
                WHERE status IN ('armed', 'bound', 'awaiting_result')
                LIMIT 1
                "#,
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(super::failures::db_error(
                "find_active_verification_for_reproduction",
            ))?
        {
            return Err(FailureServiceError::verification_conflict(
                &active_id,
                "verification_active",
            ));
        }
        if let Some((attempt_id, branch_id)) = tx
            .query_row(
                r#"
                SELECT id, branch_id FROM branch_attempts
                WHERE status IN ('armed', 'replaying', 'waiting', 'running_live')
                LIMIT 1
                "#,
                [],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()
            .map_err(super::failures::db_error(
                "find_active_branch_for_reproduction",
            ))?
        {
            return Err(FailureServiceError::branch_already_active(
                &attempt_id,
                &branch_id,
            ));
        }
        if let Some((active_id, active_failure, active_source)) = tx
            .query_row(
                "SELECT id, failure_id, source_trace_id FROM replay_sessions WHERE status IN ('armed', 'running') LIMIT 1",
                [],
                |row| Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, String>(2)?,
                )),
            )
            .optional()
            .map_err(super::failures::db_error("find_active_reproduction"))?
        {
            return Err(FailureServiceError::replay_already_active(
                &active_id,
                active_failure.as_deref(),
                &active_source,
            ));
        }
        tx.execute(
            r#"
            INSERT INTO replay_sessions (
              id, source_trace_id, failure_id, source_snapshot_id, source_evidence_digest,
              mode, status, result_trace_id, result_seen_at, agent_name, tape_json, cursor_json,
              diff_json, created_at, started_at, updated_at, completed_at,
              failure_code, failure_message
            ) VALUES (
              ?1, ?2, ?3, ?4, ?5, ?6, 'armed', NULL, NULL, ?7, ?8, '{}',
              NULL, ?9, NULL, ?9, NULL, NULL, NULL
            )
            "#,
            params![
                id,
                prepared.source_trace_id,
                prepared.failure_id.as_str(),
                prepared.source_snapshot_id,
                prepared.source_evidence_digest,
                prepared.mode,
                prepared.agent_name,
                tape_json,
                now,
            ],
        )
        .map_err(super::failures::db_error("insert_failure_reproduction"))?;
        let session = read_replay_session_tx(&tx, &id)?
            .ok_or_else(|| FailureServiceError::internal("read_created_reproduction", false))?;
        let after = stable_attempt_value(&session)?;
        super::failures::append_activity(
            &tx,
            &prepared.failure_id,
            super::failures::ActivityAppend {
                event_kind: "reproduction_armed",
                subject_type: "reproduction",
                subject_id: &id,
                before: None,
                after: Some(&after),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, prepared.failure_id.as_str()],
        )
        .map_err(super::failures::db_error("touch_failure_reproduction"))?;
        tx.commit().map_err(super::failures::db_error(
            "commit_start_failure_reproduction",
        ))?;
        drop(conn);
        self.read_failure_reproduction_attempt(&id)?
            .ok_or_else(|| FailureServiceError::internal("read_created_reproduction", false))
    }

    pub(crate) fn list_failure_reproduction_attempts(
        &self,
        failure_id: &FailureId,
    ) -> Result<Vec<FailureReproductionAttempt>, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        let exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM failures WHERE id = ?1)",
                params![failure_id.as_str()],
                |row| row.get(0),
            )
            .map_err(super::failures::db_error("find_failure_reproductions"))?;
        if !exists {
            return Err(FailureServiceError::failure_not_found(failure_id, None));
        }
        let ids = {
            let mut stmt = conn
                .prepare(
                    "SELECT id FROM replay_sessions WHERE failure_id = ?1 ORDER BY created_at DESC, id DESC",
                )
                .map_err(super::failures::db_error("list_failure_reproductions"))?;
            let rows = stmt
                .query_map(params![failure_id.as_str()], |row| row.get::<_, String>(0))
                .map_err(super::failures::db_error("list_failure_reproductions"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(super::failures::db_error("list_failure_reproductions"))?;
            rows
        };
        drop(conn);
        ids.into_iter()
            .map(|id| {
                self.read_failure_reproduction_attempt(&id)?.ok_or_else(|| {
                    FailureServiceError::evidence_corrupt(
                        "reproduction",
                        &id,
                        "attempt disappeared while it was being read",
                    )
                })
            })
            .collect()
    }

    pub(crate) fn cancel_failure_reproduction_record(
        &self,
        input: CancelFailureReproductionInput,
        actor: MutationActor,
    ) -> Result<FailureReproductionAttempt, FailureServiceError> {
        self.transition_failure_reproduction(
            &input.failure_id,
            &input.replay_session_id,
            ReproductionStatus::Cancelled,
            None,
            None,
            actor,
        )?;
        self.read_failure_reproduction_attempt(&input.replay_session_id)?
            .ok_or_else(|| {
                FailureServiceError::failure_not_found(
                    &input.failure_id,
                    Some(("replaySession", &input.replay_session_id)),
                )
            })
    }

    pub(super) fn consume_failure_reproduction(
        &self,
        active: &ReplaySession,
        kind: &str,
        name: &str,
        server: Option<&str>,
        trace_id: Option<&str>,
    ) -> Result<ReplayConsume, String> {
        let failure_id = FailureId::parse(active.failure_id.clone().unwrap_or_default())
            .map_err(|error| error.to_string())?;
        let Some(trace_id) = trace_id.filter(|id| is_trace_id(id)) else {
            self.transition_failure_reproduction(
                &failure_id,
                &active.id,
                ReproductionStatus::Failed,
                Some("SDK_TRACE_ID_REQUIRED"),
                Some("Upgrade debrix-sdk so replay requests include the current OTel trace ID."),
                MutationActor {
                    kind: crate::failures::ActorKind::System,
                    label: "Replay engine".into(),
                },
            )
            .map_err(|error| error.to_string())?;
            return Ok(ReplayConsume::Passthrough);
        };
        if active
            .result_trace_id
            .as_deref()
            .is_some_and(|bound| bound != trace_id)
        {
            return Ok(ReplayConsume::Passthrough);
        }

        let key = replay_tool_key(kind, name, server);
        let want_idx = active.cursor.get(&key).copied().unwrap_or(0);
        let mut seen = 0usize;
        let entry = active.tape.iter().find(|entry| {
            if replay_tool_key(&entry.kind, &entry.name, entry.server.as_deref()) != key {
                return false;
            }
            let matches = seen == want_idx;
            seen += 1;
            matches
        });
        let Some(entry) = entry else {
            return Ok(ReplayConsume::Miss);
        };
        let mut cursor = active.cursor.clone();
        cursor.insert(key, want_idx + 1);
        let consumed = cursor_consumed(&cursor);
        let done = consumed >= active.tape_len;
        let next_status = if done {
            ReproductionStatus::Completed
        } else if active.status == "armed" {
            ReproductionStatus::Running
        } else {
            ReproductionStatus::from_stored(&active.status, &active.id)
                .map_err(|error| error.to_string())?
        };
        let consumed_entry = self
            .consume_failure_reproduction_tx(&failure_id, active, trace_id, cursor, next_status)
            .map_err(|error| error.to_string())?;
        if !consumed_entry {
            return Ok(ReplayConsume::Miss);
        }
        if entry.enabled {
            Ok(ReplayConsume::Replay(entry.output_json.clone()))
        } else {
            Ok(ReplayConsume::Passthrough)
        }
    }

    fn consume_failure_reproduction_tx(
        &self,
        failure_id: &FailureId,
        active: &ReplaySession,
        trace_id: &str,
        cursor: HashMap<String, usize>,
        next_status: ReproductionStatus,
    ) -> Result<bool, FailureServiceError> {
        let now = now_rfc3339_millis();
        let cursor_json = serde_json::to_string(&cursor)
            .map_err(|_| FailureServiceError::internal("serialize_reproduction_cursor", false))?;
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(super::failures::db_error(
                "begin_consume_failure_reproduction",
            ))?;
        let current = read_replay_session_tx(&tx, &active.id)?.ok_or_else(|| {
            FailureServiceError::failure_not_found(failure_id, Some(("replaySession", &active.id)))
        })?;
        if !matches!(current.status.as_str(), "armed" | "running") {
            return Ok(false);
        }
        if current
            .result_trace_id
            .as_deref()
            .is_some_and(|bound| bound != trace_id)
        {
            return Ok(false);
        }
        if current.cursor != active.cursor {
            return Ok(false);
        }
        let before = stable_attempt_value(&current)?;
        let started_at = current.started_at.clone().unwrap_or_else(|| now.clone());
        let completed_at = if next_status == ReproductionStatus::Completed {
            Some(now.clone())
        } else {
            current.completed_at.clone()
        };
        tx.execute(
            r#"
            UPDATE replay_sessions
            SET result_trace_id = COALESCE(result_trace_id, ?1),
                result_seen_at = CASE
                  WHEN result_seen_at IS NULL
                   AND EXISTS (SELECT 1 FROM traces WHERE trace_id = ?1)
                  THEN ?5
                  ELSE result_seen_at
                END,
                status = ?2,
                cursor_json = ?3,
                started_at = ?4,
                updated_at = ?5,
                completed_at = ?6
            WHERE id = ?7
            "#,
            params![
                trace_id,
                next_status.as_str(),
                cursor_json,
                started_at,
                now,
                completed_at,
                active.id,
            ],
        )
        .map_err(super::failures::db_error("consume_failure_reproduction"))?;
        if current.result_trace_id.is_none() {
            tx.execute(
                r#"
                INSERT INTO failure_trace_links (
                  id, failure_id, role, trace_id, replay_session_id, created_at
                ) VALUES (?1, ?2, 'reproduction', ?3, ?4, ?5)
                "#,
                params![
                    generate_prefixed_id("trace_link"),
                    failure_id.as_str(),
                    trace_id,
                    active.id,
                    now,
                ],
            )
            .map_err(super::failures::db_error("link_reproduction_trace"))?;
        }
        let after_session = read_replay_session_tx(&tx, &active.id)?
            .ok_or_else(|| FailureServiceError::internal("read_consumed_reproduction", false))?;
        let status_changed = current.status != after_session.status;
        if status_changed {
            let after = stable_attempt_value(&after_session)?;
            super::failures::append_activity(
                &tx,
                failure_id,
                super::failures::ActivityAppend {
                    event_kind: match next_status {
                        ReproductionStatus::Running => "reproduction_running",
                        ReproductionStatus::Completed => "reproduction_completed",
                        _ => "reproduction_running",
                    },
                    subject_type: "reproduction",
                    subject_id: &active.id,
                    before: Some(&before),
                    after: Some(&after),
                    actor: &MutationActor {
                        kind: crate::failures::ActorKind::System,
                        label: "Replay engine".into(),
                    },
                    occurred_at: &now,
                },
            )?;
            tx.execute(
                "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
                params![now, failure_id.as_str()],
            )
            .map_err(super::failures::db_error("touch_failure_reproduction"))?;
        }
        tx.commit().map_err(super::failures::db_error(
            "commit_consume_failure_reproduction",
        ))?;
        Ok(true)
    }

    fn transition_failure_reproduction(
        &self,
        failure_id: &FailureId,
        replay_session_id: &str,
        next_status: ReproductionStatus,
        failure_code: Option<&str>,
        failure_message: Option<&str>,
        actor: MutationActor,
    ) -> Result<ActivityRevision, FailureServiceError> {
        let now = now_rfc3339_millis();
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(super::failures::db_error("begin_transition_reproduction"))?;
        let current = read_replay_session_tx(&tx, replay_session_id)?
            .filter(|session| session.failure_id.as_deref() == Some(failure_id.as_str()))
            .ok_or_else(|| {
                FailureServiceError::failure_not_found(
                    failure_id,
                    Some(("replaySession", replay_session_id)),
                )
            })?;
        let current_status = ReproductionStatus::from_stored(&current.status, replay_session_id)?;
        let allowed = matches!(
            (current_status, next_status),
            (
                ReproductionStatus::Armed | ReproductionStatus::Running,
                ReproductionStatus::Running
                    | ReproductionStatus::Completed
                    | ReproductionStatus::Cancelled
                    | ReproductionStatus::Failed
            )
        );
        if !allowed {
            return Err(FailureServiceError::new(
                FailureErrorCode::InvalidTransition,
                "That reproduction lifecycle transition is not allowed.",
                json!({
                    "from": current_status.as_str(),
                    "to": next_status.as_str(),
                }),
            ));
        }
        let before = stable_attempt_value(&current)?;
        tx.execute(
            r#"
            UPDATE replay_sessions
            SET status = ?1,
                updated_at = ?2,
                completed_at = CASE WHEN ?1 IN ('completed', 'cancelled', 'failed') THEN ?2 ELSE completed_at END,
                failure_code = ?3,
                failure_message = ?4
            WHERE id = ?5
            "#,
            params![
                next_status.as_str(),
                now,
                failure_code,
                failure_message,
                replay_session_id,
            ],
        )
        .map_err(super::failures::db_error("transition_reproduction"))?;
        let after_session = read_replay_session_tx(&tx, replay_session_id)?.ok_or_else(|| {
            FailureServiceError::internal("read_transitioned_reproduction", false)
        })?;
        let after = stable_attempt_value(&after_session)?;
        let activity = super::failures::append_activity(
            &tx,
            failure_id,
            super::failures::ActivityAppend {
                event_kind: match next_status {
                    ReproductionStatus::Running => "reproduction_running",
                    ReproductionStatus::Completed => "reproduction_completed",
                    ReproductionStatus::Cancelled => "reproduction_cancelled",
                    ReproductionStatus::Failed => "reproduction_failed",
                    ReproductionStatus::Armed => "reproduction_armed",
                },
                subject_type: "reproduction",
                subject_id: replay_session_id,
                before: Some(&before),
                after: Some(&after),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, failure_id.as_str()],
        )
        .map_err(super::failures::db_error("touch_failure_reproduction"))?;
        tx.commit()
            .map_err(super::failures::db_error("commit_transition_reproduction"))?;
        Ok(activity)
    }

    fn read_failure_reproduction_attempt(
        &self,
        id: &str,
    ) -> Result<Option<FailureReproductionAttempt>, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        let Some(session) = read_replay_session_conn(&conn, id)? else {
            return Ok(None);
        };
        if session.failure_id.is_none() {
            return Ok(None);
        }
        let (available, started_at_ns) = match session.result_trace_id.as_deref() {
            Some(trace_id) => conn
                .query_row(
                    "SELECT 1, started_at_ns FROM traces WHERE trace_id = ?1",
                    params![trace_id],
                    |row| Ok((true, row.get::<_, Option<i64>>(1)?)),
                )
                .optional()
                .map_err(super::failures::db_error("read_reproduction_result"))?
                .unwrap_or((false, None)),
            None => (false, None),
        };
        let comparison = if available && session.status == "completed" {
            let source_status = conn
                .query_row(
                    r#"
                    SELECT CASE WHEN has_otel_error = 1 OR manual_failed = 1
                                THEN 'error' ELSE 'ok' END
                    FROM failure_evidence_traces WHERE snapshot_id = ?1
                    "#,
                    params![session.source_snapshot_id],
                    |row| row.get::<_, String>(0),
                )
                .optional()
                .map_err(super::failures::db_error("read_reproduction_source_status"))?;
            let result_status = session.result_trace_id.as_deref().and_then(|trace_id| {
                conn.query_row(
                    r#"
                        SELECT CASE
                          WHEN manual_failed = 1 OR EXISTS (
                            SELECT 1 FROM spans
                            WHERE spans.trace_id = traces.trace_id AND status_code = 2
                          ) THEN 'error' ELSE 'ok' END
                        FROM traces WHERE trace_id = ?1
                        "#,
                    params![trace_id],
                    |row| row.get::<_, String>(0),
                )
                .optional()
                .ok()
                .flatten()
            });
            Some(
                json!({
                    "summary": match (&source_status, &result_status) {
                        (Some(source), Some(result)) =>
                            Some(format!("{source} source → {result} result")),
                        _ => Some("reproduction completed".to_owned()),
                    },
                    "sourceStatus": source_status,
                    "resultStatus": result_status,
                    "sourceErrorSummary": null,
                    "resultErrorSummary": null,
                })
                .to_string(),
            )
        } else {
            session.diff_json.clone()
        };
        drop(conn);
        let mut session = session;
        session.diff_json = comparison;
        parse_attempt(session, available, started_at_ns).map(Some)
    }
}

fn is_trace_id(value: &str) -> bool {
    value.len() == 32
        && value
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        && value.bytes().any(|byte| byte != b'0')
}

fn stable_attempt_value(session: &ReplaySession) -> Result<Value, FailureServiceError> {
    Ok(json!({
        "replaySessionId": session.id,
        "failureId": session.failure_id,
        "sourceTraceId": session.source_trace_id,
        "sourceSnapshotId": session.source_snapshot_id,
        "sourceEvidenceDigest": session.source_evidence_digest,
        "mode": session.mode,
        "status": session.status,
        "consumed": session.consumed,
        "tapeLen": session.tape_len,
        "llmPinned": session.llm_pinned,
        "llmTotal": session.llm_total,
        "resultTraceId": session.result_trace_id,
        "resultSeenAt": session.result_seen_at,
        "createdAt": session.created_at,
        "startedAt": session.started_at,
        "updatedAt": session.updated_at,
        "completedAt": session.completed_at,
        "failureCode": session.failure_code,
        "failureMessage": session.failure_message,
    }))
}

fn read_replay_session_tx(
    tx: &rusqlite::Transaction<'_>,
    id: &str,
) -> Result<Option<ReplaySession>, FailureServiceError> {
    read_replay_session_query(tx, id)
}

fn read_replay_session_conn(
    conn: &rusqlite::Connection,
    id: &str,
) -> Result<Option<ReplaySession>, FailureServiceError> {
    read_replay_session_query(conn, id)
}

fn read_replay_session_query(
    conn: &rusqlite::Connection,
    id: &str,
) -> Result<Option<ReplaySession>, FailureServiceError> {
    let row = conn
        .query_row(
            r#"
            SELECT id, source_trace_id, failure_id, source_snapshot_id,
                   source_evidence_digest, mode, status, result_trace_id,
                   result_seen_at, agent_name, tape_json, cursor_json, diff_json,
                   created_at, started_at, updated_at, completed_at, failure_code,
                   failure_message
            FROM replay_sessions WHERE id = ?1
            "#,
            params![id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, Option<String>>(7)?,
                    row.get::<_, Option<String>>(8)?,
                    row.get::<_, Option<String>>(9)?,
                    row.get::<_, String>(10)?,
                    row.get::<_, Option<String>>(11)?,
                    row.get::<_, Option<String>>(12)?,
                    row.get::<_, String>(13)?,
                    row.get::<_, Option<String>>(14)?,
                    row.get::<_, String>(15)?,
                    row.get::<_, Option<String>>(16)?,
                    row.get::<_, Option<String>>(17)?,
                    row.get::<_, Option<String>>(18)?,
                ))
            },
        )
        .optional()
        .map_err(super::failures::db_error("read_reproduction_session"))?;
    let Some((
        id,
        source_trace_id,
        failure_id,
        source_snapshot_id,
        source_evidence_digest,
        mode,
        status,
        result_trace_id,
        result_seen_at,
        agent_name,
        tape_json,
        cursor_json,
        diff_json,
        created_at,
        started_at,
        updated_at,
        completed_at,
        failure_code,
        failure_message,
    )) = row
    else {
        return Ok(None);
    };
    let tape = serde_json::from_str::<Vec<ReplayTapeEntry>>(&tape_json).map_err(|_| {
        FailureServiceError::evidence_corrupt("reproduction", &id, "stored replay tape is invalid")
    })?;
    let cursor = if failure_id.is_some() {
        cursor_json
            .as_deref()
            .map(serde_json::from_str::<HashMap<String, usize>>)
            .transpose()
            .map_err(|_| {
                FailureServiceError::evidence_corrupt(
                    "reproduction",
                    &id,
                    "stored replay cursor is invalid",
                )
            })?
            .unwrap_or_default()
    } else {
        parse_cursor_json(cursor_json.as_deref())
    };
    Ok(Some(ReplaySession {
        id,
        source_trace_id,
        failure_id,
        source_snapshot_id,
        source_evidence_digest,
        mode,
        status,
        result_trace_id,
        result_seen_at,
        agent_name,
        consumed: cursor_consumed(&cursor),
        tape_len: tape.len(),
        llm_pinned: tape
            .iter()
            .filter(|entry| entry.kind == "llm" && entry.enabled)
            .count(),
        llm_total: tape.iter().filter(|entry| entry.kind == "llm").count(),
        tape,
        cursor,
        diff_json,
        created_at,
        started_at,
        updated_at,
        completed_at,
        failure_code,
        failure_message,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::failures::{ActorKind, DeleteFailureInput, MutationActor, ReproductionStatus};
    use crate::verification::CancelVerificationAttemptInput;

    fn failure_id() -> FailureId {
        FailureId::parse("failure_01arz3ndektsv4rrffq69g5fav").unwrap()
    }

    fn trace_id(suffix: char) -> String {
        format!("0123456789abcdef0123456789abcde{suffix}")
    }

    fn seed_failure(db: &Db) {
        let conn = db.conn.lock().unwrap();
        conn.execute(
            r#"
            INSERT INTO failures (
              display_number, id, title, status, owner_label, version,
              created_at, updated_at, last_activity_at
            ) VALUES (
              1, ?1, 'Frozen failure', 'dismissed', NULL, 1,
              '2026-07-25T00:00:00.000Z',
              '2026-07-25T00:00:00.000Z',
              '2026-07-25T00:00:00.000Z'
            )
            "#,
            params![failure_id().as_str()],
        )
        .unwrap();
        conn.execute(
            r#"
            INSERT INTO failure_evidence_snapshots (
              id, failure_id, source_trace_id, schema_version, captured_at,
              completeness, partial_reasons_json, digest_sha256, span_count,
              attribute_count, event_count, payload_count
            ) VALUES (
              'snapshot_test', ?1, ?2, 1, '2026-07-25T00:00:00.000Z',
              'complete', '[]', ?3, 0, 0, 0, 0
            )
            "#,
            params![failure_id().as_str(), trace_id('0'), "a".repeat(64)],
        )
        .unwrap();
        conn.execute(
            r#"
            INSERT INTO failure_evidence_traces (
              snapshot_id, trace_id, service_name, agent_name, started_at_ns,
              ended_at_ns, reported_span_count, has_otel_error, manual_failed
            ) VALUES (
              'snapshot_test', ?1, 'svc', 'agent', 100, 200, 0, 1, 0
            )
            "#,
            params![trace_id('0')],
        )
        .unwrap();
    }

    fn prepared(entries: usize) -> PreparedFailureReproduction {
        PreparedFailureReproduction {
            failure_id: failure_id(),
            source_trace_id: trace_id('0'),
            source_snapshot_id: "snapshot_test".into(),
            source_evidence_digest: "a".repeat(64),
            mode: "tools_only".into(),
            agent_name: Some("agent".into()),
            tape: (0..entries)
                .map(|index| ReplayTapeEntry {
                    kind: "tool".into(),
                    name: "lookup".into(),
                    server: None,
                    sequence_index: index as i64,
                    output_json: format!("\"recorded-{index}\""),
                    enabled: true,
                    span_id: Some(format!("span-{index}")),
                    preview: Some(format!("recorded-{index}")),
                })
                .collect(),
        }
    }

    fn desktop_actor() -> MutationActor {
        MutationActor {
            kind: ActorKind::DesktopUser,
            label: "Desktop user".into(),
        }
    }

    #[test]
    fn migration_v9_extends_replay_and_activity_contracts() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn.lock().unwrap();
        let applied: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM schema_migrations WHERE version = 9",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(applied, 1);
        let columns = conn
            .prepare("PRAGMA table_info(replay_sessions)")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(1))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        for name in [
            "failure_id",
            "source_snapshot_id",
            "source_evidence_digest",
            "result_seen_at",
            "started_at",
            "failure_code",
            "failure_message",
        ] {
            assert!(
                columns.iter().any(|column| column == name),
                "missing {name}"
            );
        }
        let activity_sql: String = conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'failure_activity'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(activity_sql.contains("reproduction_completed"));
        assert!(activity_sql.contains("'reproduction'"));
    }

    #[test]
    fn migration_v9_preserves_legacy_sessions_and_activity() {
        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(super::super::MIGRATION_V1).unwrap();
        conn.execute_batch(super::super::MIGRATION_V2).unwrap();
        conn.execute_batch(super::super::MIGRATION_V3).unwrap();
        conn.execute_batch(super::super::MIGRATION_V4).unwrap();
        conn.execute_batch(super::super::MIGRATION_V5).unwrap();
        conn.execute_batch(super::super::MIGRATION_V6).unwrap();
        conn.execute_batch(super::super::MIGRATION_V7).unwrap();
        conn.execute_batch(super::super::failures::MIGRATION_V8)
            .unwrap();
        conn.execute(
            r#"
            INSERT INTO replay_sessions (
              id, source_trace_id, mode, status, tape_json, cursor_json,
              created_at, updated_at
            ) VALUES (
              'replay_legacy', 'legacy-trace', 'tools_only', 'armed',
              '[]', '{}', '2026-07-25 01:02:03', '2026-07-25 01:02:04'
            )
            "#,
            [],
        )
        .unwrap();
        conn.execute(
            r#"
            INSERT INTO failures (
              display_number, id, title, status, version,
              created_at, updated_at, last_activity_at
            ) VALUES (
              1, ?1, 'Legacy', 'investigating', 1,
              '2026-07-25T00:00:00.000Z',
              '2026-07-25T00:00:00.000Z',
              '2026-07-25T00:00:00.000Z'
            )
            "#,
            params![failure_id().as_str()],
        )
        .unwrap();
        conn.execute(
            r#"
            INSERT INTO failure_activity (
              id, failure_id, sequence, event_kind, subject_type, subject_id,
              before_json, after_json, actor_kind, actor_label, occurred_at
            ) VALUES (
              'activity_legacy', ?1, 1, 'failure_created', 'failure', ?1,
              NULL, '{}', 'system', 'Migration', '2026-07-25T00:00:00.000Z'
            )
            "#,
            params![failure_id().as_str()],
        )
        .unwrap();

        let tx = conn.transaction().unwrap();
        tx.execute_batch(MIGRATION_V9).unwrap();
        tx.commit().unwrap();

        let (failure_owner, created_at): (Option<String>, String) = conn
            .query_row(
                "SELECT failure_id, created_at FROM replay_sessions WHERE id = 'replay_legacy'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(failure_owner, None);
        assert_eq!(created_at, "2026-07-25T01:02:03.000Z");
        let activity_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM failure_activity", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(activity_count, 1);
    }

    #[test]
    fn migration_v9_rolls_back_rebuilds_when_the_batch_fails() {
        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(super::super::MIGRATION_V1).unwrap();
        conn.execute_batch(super::super::MIGRATION_V2).unwrap();
        conn.execute_batch(super::super::MIGRATION_V3).unwrap();
        conn.execute_batch(super::super::MIGRATION_V4).unwrap();
        conn.execute_batch(super::super::MIGRATION_V5).unwrap();
        conn.execute_batch(super::super::MIGRATION_V6).unwrap();
        conn.execute_batch(super::super::MIGRATION_V7).unwrap();
        conn.execute_batch(super::super::failures::MIGRATION_V8)
            .unwrap();
        conn.execute(
            r#"
            INSERT INTO replay_sessions (
              id, source_trace_id, mode, status, tape_json, cursor_json,
              created_at, updated_at
            ) VALUES (
              'replay_before_failure', 'legacy-trace', 'tools_only', 'armed',
              '[]', '{}', '2026-07-25 01:02:03', '2026-07-25 01:02:04'
            )
            "#,
            [],
        )
        .unwrap();
        let tx = conn.transaction().unwrap();
        let invalid = format!("{MIGRATION_V9}\nTHIS IS NOT SQL;");
        assert!(tx.execute_batch(&invalid).is_err());
        drop(tx);

        let preserved: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM replay_sessions WHERE id = 'replay_before_failure'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(preserved, 1);
        let v9_columns: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('replay_sessions') WHERE name = 'failure_id'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(v9_columns, 0);
    }

    #[test]
    fn failure_reproduction_binds_first_trace_and_records_lifecycle() {
        let db = Db::open_in_memory().unwrap();
        seed_failure(&db);
        let armed = db
            .start_failure_reproduction_record(prepared(2), desktop_actor())
            .unwrap();
        assert_eq!(armed.status, ReproductionStatus::Armed);
        assert_eq!(armed.consumed, 0);

        let result_trace = trace_id('1');
        let other_trace = trace_id('2');
        assert!(matches!(
            db.try_consume_replay_with_trace("tool", "lookup", None, Some(&result_trace))
                .unwrap(),
            ReplayConsume::Replay(_)
        ));
        let running = db
            .list_failure_reproduction_attempts(&failure_id())
            .unwrap()
            .remove(0);
        assert_eq!(running.status, ReproductionStatus::Running);
        assert_eq!(
            running.result_trace_id.as_deref(),
            Some(result_trace.as_str())
        );
        assert_eq!(running.consumed, 1);

        assert_eq!(
            db.try_consume_replay_with_trace("tool", "lookup", None, Some(&other_trace))
                .unwrap(),
            ReplayConsume::Passthrough
        );
        assert!(matches!(
            db.try_consume_replay_with_trace("tool", "lookup", None, Some(&result_trace))
                .unwrap(),
            ReplayConsume::Replay(_)
        ));
        let completed = db
            .list_failure_reproduction_attempts(&failure_id())
            .unwrap()
            .remove(0);
        assert_eq!(completed.status, ReproductionStatus::Completed);
        assert_eq!(completed.consumed, 2);

        let conn = db.conn.lock().unwrap();
        let links: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM failure_trace_links WHERE replay_session_id = ?1",
                params![completed.replay_session_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(links, 1);
        let events = conn
            .prepare("SELECT event_kind FROM failure_activity ORDER BY sequence")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(
            events,
            vec![
                "reproduction_armed",
                "reproduction_running",
                "reproduction_completed"
            ]
        );
        let version: i64 = conn
            .query_row(
                "SELECT version FROM failures WHERE id = ?1",
                params![failure_id().as_str()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(version, 1);
        conn.execute(
            r#"
            INSERT INTO traces (
              trace_id, service_name, started_at_ns, ended_at_ns, span_count,
              created_at, manual_failed
            ) VALUES (?1, 'result', 300, 400, 0, '2026-07-25T00:01:00.000Z', 0)
            "#,
            params![result_trace],
        )
        .unwrap();
        conn.execute(
            "UPDATE replay_sessions SET result_seen_at = '2026-07-25T00:01:00.000Z' WHERE id = ?1",
            params![completed.replay_session_id],
        )
        .unwrap();
        drop(conn);
        let available = db
            .list_failure_reproduction_attempts(&failure_id())
            .unwrap()
            .remove(0);
        assert!(available.result_trace_available);
        assert!(available.result_was_available);
        assert_eq!(available.result_trace_started_at_ns, Some(300));

        db.delete_trace(&result_trace).unwrap();
        let deleted = db
            .list_failure_reproduction_attempts(&failure_id())
            .unwrap()
            .remove(0);
        assert!(!deleted.result_trace_available);
        assert!(deleted.result_was_available);
    }

    #[test]
    fn missing_sdk_trace_id_fails_safely_and_cancel_is_durable() {
        let db = Db::open_in_memory().unwrap();
        seed_failure(&db);
        db.start_failure_reproduction_record(prepared(1), desktop_actor())
            .unwrap();
        assert_eq!(
            db.try_consume_replay("tool", "lookup", None).unwrap(),
            ReplayConsume::Passthrough
        );
        let failed = db
            .list_failure_reproduction_attempts(&failure_id())
            .unwrap()
            .remove(0);
        assert_eq!(failed.status, ReproductionStatus::Failed);
        assert_eq!(
            failed.failure_code.as_deref(),
            Some("SDK_TRACE_ID_REQUIRED")
        );

        let db = Db::open_in_memory().unwrap();
        seed_failure(&db);
        let armed = db
            .start_failure_reproduction_record(prepared(1), desktop_actor())
            .unwrap();
        let standalone_cancel = db
            .cancel_replay_session(&armed.replay_session_id)
            .unwrap_err();
        assert!(standalone_cancel.contains("cancel_failure_reproduction"));
        let cancelled = db
            .cancel_failure_reproduction_record(
                CancelFailureReproductionInput {
                    failure_id: failure_id(),
                    replay_session_id: armed.replay_session_id,
                },
                desktop_actor(),
            )
            .unwrap();
        assert_eq!(cancelled.status, ReproductionStatus::Cancelled);
    }

    #[test]
    fn active_replay_conflicts_and_terminal_attempts_do_not_transition() {
        let db = Db::open_in_memory().unwrap();
        seed_failure(&db);
        let armed = db
            .start_failure_reproduction_record(prepared(1), desktop_actor())
            .unwrap();
        let conflict = db
            .start_failure_reproduction_record(prepared(1), desktop_actor())
            .unwrap_err();
        assert_eq!(conflict.code, FailureErrorCode::ReplayAlreadyActive);
        assert_eq!(
            conflict
                .details
                .as_ref()
                .and_then(|details| details["replaySessionId"].as_str()),
            Some(armed.replay_session_id.as_str()),
        );

        let result_trace = trace_id('1');
        assert!(matches!(
            db.try_consume_replay_with_trace("tool", "lookup", None, Some(&result_trace),)
                .unwrap(),
            ReplayConsume::Replay(_)
        ));
        let terminal = db
            .cancel_failure_reproduction_record(
                CancelFailureReproductionInput {
                    failure_id: failure_id(),
                    replay_session_id: armed.replay_session_id,
                },
                desktop_actor(),
            )
            .unwrap_err();
        assert_eq!(terminal.code, FailureErrorCode::InvalidTransition);
    }

    #[test]
    fn verification_and_replay_acquisition_exclude_each_other() {
        let db = Db::open_in_memory().unwrap();
        seed_failure(&db);
        let launch = db.seed_verification_http_test();
        let conflict = db
            .start_failure_reproduction_record(prepared(1), desktop_actor())
            .unwrap_err();
        assert_eq!(conflict.code, FailureErrorCode::VerificationConflict);
        db.cancel_verification_attempt_record(
            CancelVerificationAttemptInput {
                attempt_id: launch.attempt.id,
                expected_version: launch.attempt.version,
                reason: Some("Run replay instead".into()),
            },
            desktop_actor(),
        )
        .unwrap();
        assert!(db
            .start_failure_reproduction_record(prepared(1), desktop_actor())
            .is_ok());

        let db = Db::open_in_memory().unwrap();
        seed_failure(&db);
        db.start_failure_reproduction_record(prepared(1), desktop_actor())
            .unwrap();
        let verification_failure = db.seed_branch_failure_for_control_test();
        db.put_outcome_contract_record(
            crate::verification::PutOutcomeContractInput {
                failure_id: verification_failure.clone(),
                expected_version: None,
                intended_behavior: "The real path succeeds".into(),
                contract_type: crate::verification::OutcomeContractType::HumanVerdict,
                definition_version: 1,
                definition: serde_json::json!({"instructions":"Confirm"}),
                provenance: serde_json::json!({}),
            },
            desktop_actor(),
        )
        .unwrap();
        db.put_actual_change_record(
            crate::verification::PutActualChangeInput {
                failure_id: verification_failure.clone(),
                expected_version: None,
                change_type: crate::verification::ActualChangeType::Source,
                summary: "Apply change".into(),
                details: None,
                reference: "src/agent.py".into(),
                revision_ref: None,
                digest_sha256: None,
                provenance: serde_json::json!({}),
            },
            desktop_actor(),
        )
        .unwrap();
        let conflict = db
            .arm_fix_verification_record(
                crate::verification::ArmFixVerificationInput {
                    failure_id: verification_failure,
                    expected_failure_version: 1,
                },
                desktop_actor(),
            )
            .unwrap_err();
        assert_eq!(conflict.code, FailureErrorCode::VerificationConflict);
    }

    #[test]
    fn linked_reproduction_history_survives_restart() {
        let path = std::env::temp_dir().join(format!(
            "debrix-fw16-{}.sqlite",
            generate_prefixed_id("restart")
        ));
        {
            let db = Db::open(&path).unwrap();
            seed_failure(&db);
            db.start_failure_reproduction_record(prepared(1), desktop_actor())
                .unwrap();
        }
        {
            let reopened = Db::open(&path).unwrap();
            let attempts = reopened
                .list_failure_reproduction_attempts(&failure_id())
                .unwrap();
            assert_eq!(attempts.len(), 1);
            assert_eq!(attempts[0].status, ReproductionStatus::Armed);
            let applied: i64 = reopened
                .conn
                .lock()
                .unwrap()
                .query_row(
                    "SELECT COUNT(*) FROM schema_migrations WHERE version = 9",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(applied, 1);
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn failure_and_delete_everything_remove_linked_sessions_only() {
        let db = Db::open_in_memory().unwrap();
        seed_failure(&db);
        db.start_failure_reproduction_record(prepared(1), desktop_actor())
            .unwrap();
        db.delete_failure_aggregate(DeleteFailureInput {
            failure_id: failure_id(),
            expected_version: 1,
            confirm_display_number: 1,
        })
        .unwrap();
        assert!(db.get_active_replay_session().unwrap().is_none());

        let db = Db::open_in_memory().unwrap();
        seed_failure(&db);
        db.start_failure_reproduction_record(prepared(1), desktop_actor())
            .unwrap();
        db.delete_everything().unwrap();
        let conn = db.conn.lock().unwrap();
        let sessions: i64 = conn
            .query_row("SELECT COUNT(*) FROM replay_sessions", [], |row| row.get(0))
            .unwrap();
        assert_eq!(sessions, 0);
    }

    #[test]
    fn linked_consumption_requires_a_lowercase_otel_trace_id() {
        assert!(is_trace_id("0123456789abcdef0123456789abcdef"));
        assert!(!is_trace_id("0123456789ABCDEF0123456789ABCDEF"));
        assert!(!is_trace_id("00000000000000000000000000000000"));
        assert!(!is_trace_id("short"));
    }
}
