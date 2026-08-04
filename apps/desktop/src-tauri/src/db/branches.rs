//! Durable storage for FW v2 controlled branches.

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};

use super::failures::{append_activity, db_error, ActivityAppend};
use super::Db;
use crate::branches::{
    AbandonControlClaimInput, AcknowledgeDecisionInput, ArmBranchInput, BaselineKind, BoundaryKind,
    BoundaryRole, Branch, BranchAssessment, BranchAssessmentId, BranchAttempt, BranchAttemptId,
    BranchAttemptRecord, BranchAttemptStatus, BranchAttemptSummary, BranchBoundaryRule,
    BranchDecision, BranchExecutionSnapshot, BranchFinding, BranchFindingEvidence, BranchFindingId,
    BranchGraph, BranchGraphNode, BranchId, BranchInterventionMode, BranchOccurrenceRecord,
    BranchRecoverySummary, BranchWorkspaceNode, BreakpointOccurrence, CompleteBranchAttemptInput,
    ControlClaimId, ControlClaimReservation, CreateBoundaryRuleInput, CreateBranchFindingInput,
    CreateBranchInput, DecisionId, DecisionKind, DeleteBranchFindingInput,
    DiagnosticAssessmentSource, DiagnosticAssessmentValue, DiscardExperimentSessionInput,
    ExperimentIntervention, ExperimentSession, ExperimentSessionId, ExperimentSessionList,
    ExperimentSessionStatus, GetBranchWorkspaceNodeInput, GetExperimentSessionInput,
    MatchBranchBoundaryInput, MatchedBranchBoundary, OccurrenceId, OccurrenceState, OperationKind,
    PromoteExperimentSessionInput, PromoteExperimentSessionResult, Provenance,
    RecordBranchAssessmentInput, RecoverBranchControlInput, RegisterOccurrenceInput,
    ReserveControlClaimInput, SubmitDecisionInput, TransitionBranchAttemptInput,
    UpdateBranchFindingInput, BRANCH_SNAPSHOT_SCHEMA, BRANCH_SNAPSHOT_SCHEMA_VERSION,
    CONTROL_PROTOCOL_VERSION,
};
use crate::failures::{
    generate_prefixed_id, normalize_optional, normalize_required, now_rfc3339_millis, ActorKind,
    DeleteResult, FailureId, FailureServiceError, MutationActor,
};
use crate::payloads::BlobStore;

pub(super) const MIGRATION_V10: &str = r#"
CREATE TABLE failure_branches (
  id TEXT PRIMARY KEY,
  failure_id TEXT NOT NULL REFERENCES failures(id) ON DELETE CASCADE,
  parent_branch_id TEXT REFERENCES failure_branches(id) ON DELETE CASCADE,
  depth INTEGER NOT NULL CHECK (depth >= 1),
  baseline_kind TEXT NOT NULL CHECK (baseline_kind IN ('original', 'branch_result')),
  baseline_snapshot_id TEXT NOT NULL CHECK (length(trim(baseline_snapshot_id)) > 0),
  baseline_digest TEXT NOT NULL
    CHECK (length(baseline_digest) = 64
      AND baseline_digest NOT GLOB '*[^0123456789abcdef]*'),
  title TEXT NOT NULL CHECK (length(trim(title)) BETWEEN 1 AND 200),
  hypothesis TEXT NOT NULL CHECK (length(trim(hypothesis)) BETWEEN 1 AND 50000),
  change_summary TEXT CHECK (
    change_summary IS NULL OR length(trim(change_summary)) BETWEEN 1 AND 50000
  ),
  constants_json TEXT NOT NULL CHECK (
    json_valid(constants_json) AND json_type(constants_json) = 'object'
  ),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  CHECK (
    (parent_branch_id IS NULL AND depth = 1 AND baseline_kind = 'original')
    OR
    (parent_branch_id IS NOT NULL AND depth >= 2 AND baseline_kind = 'branch_result')
  )
);
CREATE INDEX idx_failure_branches_graph
  ON failure_branches(failure_id, depth, created_at, id);
CREATE INDEX idx_failure_branches_parent
  ON failure_branches(parent_branch_id, created_at, id);

CREATE TRIGGER failure_branches_lineage_immutable
BEFORE UPDATE ON failure_branches
WHEN OLD.failure_id IS NOT NEW.failure_id
  OR OLD.parent_branch_id IS NOT NEW.parent_branch_id
  OR OLD.depth IS NOT NEW.depth
  OR OLD.baseline_kind IS NOT NEW.baseline_kind
  OR OLD.baseline_snapshot_id IS NOT NEW.baseline_snapshot_id
  OR OLD.baseline_digest IS NOT NEW.baseline_digest
BEGIN SELECT RAISE(ABORT, 'immutable branch lineage'); END;

CREATE TABLE branch_boundary_rules (
  id TEXT PRIMARY KEY,
  branch_id TEXT NOT NULL REFERENCES failure_branches(id) ON DELETE CASCADE,
  ordinal INTEGER NOT NULL CHECK (ordinal >= 0),
  role TEXT NOT NULL CHECK (role IN ('selected', 'frozen')),
  boundary_kind TEXT NOT NULL CHECK (boundary_kind IN (
    'input', 'result', 'error', 'messages', 'model_output'
  )),
  operation_kind TEXT NOT NULL CHECK (operation_kind IN ('tool', 'mcp', 'llm')),
  operation_name TEXT NOT NULL CHECK (length(trim(operation_name)) > 0),
  operation_server TEXT CHECK (
    operation_server IS NULL OR length(trim(operation_server)) > 0
  ),
  agent_scope TEXT CHECK (agent_scope IS NULL OR length(trim(agent_scope)) > 0),
  sequence_index INTEGER NOT NULL CHECK (sequence_index >= 0),
  baseline_span_id TEXT NOT NULL CHECK (length(trim(baseline_span_id)) > 0),
  baseline_event_id TEXT,
  recorded_value_json TEXT NOT NULL CHECK (json_valid(recorded_value_json)),
  descriptor_json TEXT NOT NULL CHECK (
    json_valid(descriptor_json) AND json_type(descriptor_json) = 'object'
  ),
  recorded_digest TEXT NOT NULL
    CHECK (length(recorded_digest) = 64
      AND recorded_digest NOT GLOB '*[^0123456789abcdef]*'),
  created_at TEXT NOT NULL,
  UNIQUE (branch_id, ordinal)
);
CREATE UNIQUE INDEX uq_branch_one_selected_rule
  ON branch_boundary_rules(branch_id) WHERE role = 'selected';
CREATE INDEX idx_branch_boundary_match
  ON branch_boundary_rules(
    branch_id, sequence_index, operation_kind, operation_name, operation_server
  );
CREATE TRIGGER branch_boundary_rules_no_update
BEFORE UPDATE ON branch_boundary_rules
BEGIN SELECT RAISE(ABORT, 'immutable branch boundary rule'); END;

CREATE TABLE branch_attempts (
  id TEXT PRIMARY KEY,
  branch_id TEXT NOT NULL REFERENCES failure_branches(id) ON DELETE CASCADE,
  attempt_number INTEGER NOT NULL CHECK (attempt_number >= 1),
  status TEXT NOT NULL CHECK (status IN (
    'armed', 'replaying', 'waiting', 'running_live',
    'completed', 'cancelled', 'failed'
  )),
  protocol_version INTEGER NOT NULL CHECK (protocol_version >= 1),
  prefix_cursor INTEGER NOT NULL DEFAULT 0 CHECK (prefix_cursor >= 0),
  bound_trace_id TEXT,
  heartbeat_at TEXT,
  result_trace_id TEXT,
  result_snapshot_id TEXT,
  result_snapshot_digest TEXT CHECK (
    result_snapshot_digest IS NULL OR (
      length(result_snapshot_digest) = 64
      AND result_snapshot_digest NOT GLOB '*[^0123456789abcdef]*'
    )
  ),
  failure_code TEXT,
  failure_message TEXT,
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  created_at TEXT NOT NULL,
  started_at TEXT,
  updated_at TEXT NOT NULL,
  completed_at TEXT,
  CHECK (
    (status = 'completed'
      AND result_trace_id IS NOT NULL
      AND result_snapshot_id IS NOT NULL
      AND result_snapshot_digest IS NOT NULL
      AND completed_at IS NOT NULL
      AND failure_code IS NULL
      AND failure_message IS NULL)
    OR
    (status = 'failed'
      AND failure_code IS NOT NULL
      AND completed_at IS NOT NULL
      AND result_snapshot_id IS NULL
      AND result_snapshot_digest IS NULL)
    OR
    (status = 'cancelled'
      AND completed_at IS NOT NULL
      AND result_snapshot_id IS NULL
      AND result_snapshot_digest IS NULL
      AND failure_code IS NULL
      AND failure_message IS NULL)
    OR
    (status IN ('armed', 'replaying', 'waiting', 'running_live')
      AND completed_at IS NULL
      AND result_snapshot_id IS NULL
      AND result_snapshot_digest IS NULL
      AND failure_code IS NULL
      AND failure_message IS NULL)
  ),
  UNIQUE (branch_id, attempt_number)
);
CREATE UNIQUE INDEX uq_branch_one_global_active_attempt
  ON branch_attempts((1))
  WHERE status IN ('armed', 'replaying', 'waiting', 'running_live');
CREATE INDEX idx_branch_attempts_branch
  ON branch_attempts(branch_id, attempt_number DESC);
CREATE INDEX idx_branch_attempts_status
  ON branch_attempts(status, updated_at);

CREATE TABLE branch_control_claims (
  id TEXT PRIMARY KEY,
  attempt_id TEXT NOT NULL REFERENCES branch_attempts(id) ON DELETE CASCADE,
  request_id TEXT NOT NULL,
  request_hash TEXT NOT NULL
    CHECK (length(request_hash) = 64
      AND request_hash NOT GLOB '*[^0123456789abcdef]*'),
  token_digest TEXT NOT NULL
    CHECK (length(token_digest) = 64
      AND token_digest NOT GLOB '*[^0123456789abcdef]*'),
  status TEXT NOT NULL CHECK (
    status IN ('reserved', 'acknowledged', 'consumed', 'expired')
  ),
  expires_at TEXT NOT NULL,
  acknowledged_at TEXT,
  created_at TEXT NOT NULL,
  CHECK (
    (status = 'reserved' AND acknowledged_at IS NULL)
    OR (status = 'acknowledged' AND acknowledged_at IS NOT NULL)
    OR status IN ('consumed', 'expired')
  ),
  UNIQUE (attempt_id, request_id)
);
CREATE INDEX idx_branch_control_claim_expiry
  ON branch_control_claims(status, expires_at);
CREATE UNIQUE INDEX uq_branch_one_live_claim
  ON branch_control_claims(attempt_id)
  WHERE status IN ('reserved', 'acknowledged');

CREATE TABLE branch_occurrences (
  id TEXT PRIMARY KEY,
  attempt_id TEXT NOT NULL REFERENCES branch_attempts(id) ON DELETE CASCADE,
  boundary_rule_id TEXT NOT NULL REFERENCES branch_boundary_rules(id) ON DELETE RESTRICT,
  request_id TEXT NOT NULL,
  request_hash TEXT NOT NULL
    CHECK (length(request_hash) = 64
      AND request_hash NOT GLOB '*[^0123456789abcdef]*'),
  runtime_span_id TEXT NOT NULL CHECK (length(runtime_span_id) = 16),
  parent_runtime_span_id TEXT,
  sequence_index INTEGER NOT NULL CHECK (sequence_index >= 0),
  state TEXT NOT NULL CHECK (state IN (
    'registered', 'waiting', 'decided', 'delivered',
    'cancelled', 'control_failed'
  )),
  recorded_value_json TEXT NOT NULL CHECK (json_valid(recorded_value_json)),
  current_value_json TEXT NOT NULL CHECK (json_valid(current_value_json)),
  descriptor_json TEXT NOT NULL CHECK (
    json_valid(descriptor_json) AND json_type(descriptor_json) = 'object'
  ),
  validation_errors_json TEXT NOT NULL CHECK (
    json_valid(validation_errors_json)
      AND json_type(validation_errors_json) = 'array'
  ),
  registered_at TEXT NOT NULL,
  waiting_at TEXT,
  decided_at TEXT,
  delivered_at TEXT,
  UNIQUE (attempt_id, request_id)
);
CREATE INDEX idx_branch_occurrence_attempt
  ON branch_occurrences(attempt_id, sequence_index, id);
CREATE INDEX idx_branch_occurrence_waiting
  ON branch_occurrences(state, waiting_at);

CREATE TABLE branch_decisions (
  id TEXT PRIMARY KEY,
  occurrence_id TEXT NOT NULL UNIQUE
    REFERENCES branch_occurrences(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('return', 'invoke', 'cancel')),
  provenance TEXT CHECK (
    provenance IS NULL OR provenance IN ('recorded', 'edited', 'live')
  ),
  payload_json TEXT NOT NULL CHECK (json_valid(payload_json)),
  payload_digest TEXT NOT NULL
    CHECK (length(payload_digest) = 64
      AND payload_digest NOT GLOB '*[^0123456789abcdef]*'),
  actor_kind TEXT NOT NULL CHECK (
    actor_kind IN ('desktop_user', 'ide_agent', 'system')
  ),
  actor_label TEXT NOT NULL CHECK (length(trim(actor_label)) BETWEEN 1 AND 200),
  created_at TEXT NOT NULL,
  CHECK (
    (kind = 'cancel' AND provenance IS NULL)
    OR (kind IN ('return', 'invoke') AND provenance IS NOT NULL)
  )
);
CREATE TRIGGER branch_decisions_no_update
BEFORE UPDATE ON branch_decisions
BEGIN SELECT RAISE(ABORT, 'append-only branch decision'); END;

CREATE TABLE branch_execution_snapshots (
  id TEXT PRIMARY KEY,
  failure_id TEXT NOT NULL REFERENCES failures(id) ON DELETE CASCADE,
  branch_id TEXT NOT NULL REFERENCES failure_branches(id) ON DELETE CASCADE,
  attempt_id TEXT NOT NULL UNIQUE REFERENCES branch_attempts(id) ON DELETE CASCADE,
  source_trace_id TEXT NOT NULL CHECK (length(trim(source_trace_id)) > 0),
  schema_version INTEGER NOT NULL CHECK (schema_version = 1),
  captured_at TEXT NOT NULL,
  canonical_json TEXT NOT NULL CHECK (
    json_valid(canonical_json) AND json_type(canonical_json) = 'object'
  ),
  digest_sha256 TEXT NOT NULL
    CHECK (length(digest_sha256) = 64
      AND digest_sha256 NOT GLOB '*[^0123456789abcdef]*'),
  span_count INTEGER NOT NULL CHECK (span_count >= 0),
  payload_count INTEGER NOT NULL CHECK (payload_count >= 0),
  UNIQUE (branch_id, id)
);
CREATE INDEX idx_branch_execution_snapshot_failure
  ON branch_execution_snapshots(failure_id, captured_at, id);

CREATE TABLE branch_execution_payload_pins (
  snapshot_id TEXT NOT NULL
    REFERENCES branch_execution_snapshots(id) ON DELETE CASCADE,
  sha256 TEXT NOT NULL REFERENCES payloads(sha256) ON DELETE RESTRICT,
  kind TEXT,
  service_name TEXT,
  agent_name TEXT,
  bytes INTEGER NOT NULL CHECK (bytes >= 0),
  original_bytes INTEGER CHECK (original_bytes IS NULL OR original_bytes >= 0),
  truncated INTEGER NOT NULL CHECK (truncated IN (0, 1)),
  PRIMARY KEY (snapshot_id, sha256)
);
CREATE INDEX idx_branch_execution_payload_pins_sha
  ON branch_execution_payload_pins(sha256);

CREATE TRIGGER branch_execution_snapshots_no_update
BEFORE UPDATE ON branch_execution_snapshots
BEGIN SELECT RAISE(ABORT, 'immutable branch execution snapshot'); END;
CREATE TRIGGER branch_execution_payload_pins_no_update
BEFORE UPDATE ON branch_execution_payload_pins
BEGIN SELECT RAISE(ABORT, 'immutable branch execution snapshot'); END;
CREATE TRIGGER branch_execution_snapshots_no_delete
BEFORE DELETE ON branch_execution_snapshots
WHEN debrix_failure_aggregate_delete_authorized() != 1
BEGIN SELECT RAISE(ABORT, 'immutable branch execution snapshot'); END;
CREATE TRIGGER branch_execution_payload_pins_no_delete
BEFORE DELETE ON branch_execution_payload_pins
WHEN debrix_failure_aggregate_delete_authorized() != 1
BEGIN SELECT RAISE(ABORT, 'immutable branch execution snapshot'); END;

CREATE TABLE branch_assessments (
  id TEXT PRIMARY KEY,
  branch_id TEXT NOT NULL REFERENCES failure_branches(id) ON DELETE CASCADE,
  value TEXT NOT NULL CHECK (
    value IN ('not_evaluated', 'failed', 'inconclusive', 'diagnostic_pass')
  ),
  source TEXT NOT NULL CHECK (source IN ('human', 'external_validator')),
  label TEXT NOT NULL CHECK (length(trim(label)) BETWEEN 1 AND 200),
  evidence_json TEXT NOT NULL CHECK (
    json_valid(evidence_json) AND json_type(evidence_json) = 'object'
  ),
  actor_kind TEXT NOT NULL CHECK (
    actor_kind IN ('desktop_user', 'ide_agent', 'system')
  ),
  actor_label TEXT NOT NULL CHECK (length(trim(actor_label)) BETWEEN 1 AND 200),
  created_at TEXT NOT NULL
);
CREATE INDEX idx_branch_assessments_branch
  ON branch_assessments(branch_id, created_at, id);
CREATE TRIGGER branch_assessments_no_update
BEFORE UPDATE ON branch_assessments
BEGIN SELECT RAISE(ABORT, 'append-only branch assessment'); END;

CREATE TABLE branch_findings (
  id TEXT PRIMARY KEY,
  branch_id TEXT NOT NULL REFERENCES failure_branches(id) ON DELETE CASCADE,
  body TEXT NOT NULL CHECK (length(trim(body)) BETWEEN 1 AND 50000),
  evidence_json TEXT NOT NULL CHECK (
    json_valid(evidence_json) AND json_type(evidence_json) = 'object'
  ),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  actor_kind TEXT NOT NULL CHECK (
    actor_kind IN ('desktop_user', 'ide_agent', 'system')
  ),
  actor_label TEXT NOT NULL CHECK (length(trim(actor_label)) BETWEEN 1 AND 200),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE INDEX idx_branch_findings_branch
  ON branch_findings(branch_id, created_at, id);

DROP TRIGGER failure_activity_no_update;
DROP TRIGGER failure_activity_no_delete;
DROP INDEX idx_failure_activity_parent;
ALTER TABLE failure_activity RENAME TO failure_activity_v9;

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
    'reproduction_cancelled', 'reproduction_failed',
    'branch_created', 'branch_updated',
    'branch_attempt_armed', 'branch_attempt_replaying', 'branch_attempt_waiting',
    'branch_attempt_running_live', 'branch_attempt_completed',
    'branch_attempt_cancelled', 'branch_attempt_failed',
    'branch_claim_reserved', 'branch_claim_expired',
    'branch_occurrence_registered', 'branch_occurrence_waiting',
    'branch_occurrence_decided', 'branch_occurrence_delivered',
    'branch_occurrence_cancelled', 'branch_occurrence_control_failed',
    'branch_snapshot_created', 'branch_assessment_recorded',
    'branch_finding_created', 'branch_finding_updated', 'branch_finding_deleted'
  )),
  subject_type TEXT NOT NULL CHECK (subject_type IN (
    'failure', 'note', 'hypothesis', 'experiment_plan', 'trace_link', 'reproduction',
    'branch', 'branch_attempt', 'branch_claim', 'branch_occurrence',
    'branch_decision', 'branch_snapshot', 'branch_assessment', 'branch_finding'
  )),
  subject_id TEXT NOT NULL,
  before_json TEXT CHECK (before_json IS NULL OR json_valid(before_json)),
  after_json TEXT CHECK (after_json IS NULL OR json_valid(after_json)),
  actor_kind TEXT NOT NULL CHECK (
    actor_kind IN ('desktop_user', 'ide_agent', 'system')
  ),
  actor_label TEXT NOT NULL CHECK (length(trim(actor_label)) BETWEEN 1 AND 200),
  occurred_at TEXT NOT NULL,
  CHECK (before_json IS NOT NULL OR after_json IS NOT NULL),
  UNIQUE (failure_id, sequence)
);

INSERT INTO failure_activity SELECT * FROM failure_activity_v9;
DROP TABLE failure_activity_v9;

CREATE INDEX idx_failure_activity_parent
  ON failure_activity(failure_id, sequence DESC);
CREATE TRIGGER failure_activity_no_update
BEFORE UPDATE ON failure_activity
BEGIN SELECT RAISE(ABORT, 'append-only failure activity'); END;
CREATE TRIGGER failure_activity_no_delete
BEFORE DELETE ON failure_activity
WHEN debrix_failure_aggregate_delete_authorized() != 1
BEGIN SELECT RAISE(ABORT, 'append-only failure activity'); END;
"#;

pub(super) const MIGRATION_V15: &str = r#"
DROP INDEX IF EXISTS uq_branch_one_selected_rule;
CREATE INDEX IF NOT EXISTS idx_branch_selected_rules
  ON branch_boundary_rules(branch_id, ordinal)
  WHERE role = 'selected';

ALTER TABLE failure_branches
  ADD COLUMN intervention_mode TEXT NOT NULL DEFAULT 'controlled'
  CHECK (intervention_mode IN ('controlled', 'compound'));

CREATE TABLE failure_experiment_sessions (
  id TEXT PRIMARY KEY,
  failure_id TEXT NOT NULL REFERENCES failures(id) ON DELETE CASCADE,
  branch_id TEXT NOT NULL UNIQUE
    REFERENCES failure_branches(id) ON DELETE CASCADE,
  expected_effect TEXT NOT NULL
    CHECK (length(trim(expected_effect)) BETWEEN 1 AND 50000),
  status TEXT NOT NULL DEFAULT 'draft'
    CHECK (status IN ('draft', 'promoted', 'discarded')),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  promoted_at TEXT,
  discarded_at TEXT,
  CHECK (
    (status = 'draft' AND promoted_at IS NULL AND discarded_at IS NULL)
    OR (status = 'promoted' AND promoted_at IS NOT NULL AND discarded_at IS NULL)
    OR (status = 'discarded' AND discarded_at IS NOT NULL AND promoted_at IS NULL)
  )
);
CREATE INDEX idx_failure_experiment_sessions_failure
  ON failure_experiment_sessions(failure_id, updated_at DESC, id);
CREATE INDEX idx_failure_experiment_sessions_status
  ON failure_experiment_sessions(status, updated_at DESC, id);
"#;

pub(super) const MIGRATION_V16: &str = r#"
ALTER TABLE failure_branches
  ADD COLUMN intervention_count INTEGER NOT NULL DEFAULT 1
  CHECK (intervention_count >= 1);
ALTER TABLE failure_branches
  ADD COLUMN skipped_boundary_count INTEGER NOT NULL DEFAULT 0
  CHECK (skipped_boundary_count >= 0);
"#;

fn canonical_json(value: &Value, operation: &'static str) -> Result<String, FailureServiceError> {
    serde_json::to_string(value).map_err(|_| FailureServiceError::internal(operation, false))
}

fn digest_json(value: &Value, operation: &'static str) -> Result<String, FailureServiceError> {
    let bytes =
        serde_json::to_vec(value).map_err(|_| FailureServiceError::internal(operation, false))?;
    Ok(hex::encode(Sha256::digest(bytes)))
}

fn decode_json(
    raw: String,
    component: &str,
    identifier: &str,
) -> Result<Value, FailureServiceError> {
    serde_json::from_str(&raw).map_err(|_| {
        FailureServiceError::evidence_corrupt(component, identifier, "stored JSON is invalid")
    })
}

fn validate_boundary_rules(
    rules: Vec<CreateBoundaryRuleInput>,
    allow_multiple_selected: bool,
) -> Result<Vec<CreateBoundaryRuleInput>, FailureServiceError> {
    if rules.is_empty() {
        return Err(FailureServiceError::validation(
            "boundaryRules",
            "must contain one selected boundary",
        ));
    }
    let selected_count = rules
        .iter()
        .filter(|rule| rule.role == BoundaryRole::Selected)
        .count();
    if selected_count == 0 || (!allow_multiple_selected && selected_count != 1) {
        return Err(FailureServiceError::validation(
            "boundaryRules",
            if allow_multiple_selected {
                "must contain at least one selected boundary"
            } else {
                "must contain exactly one selected boundary"
            },
        ));
    }

    rules
        .into_iter()
        .map(|mut rule| {
            rule.operation_name = normalize_required(&rule.operation_name, 200, "operationName")?;
            rule.operation_server =
                normalize_optional(rule.operation_server, 200, "operationServer")?;
            rule.agent_scope = normalize_optional(rule.agent_scope, 200, "agentScope")?;
            rule.baseline_span_id =
                normalize_required(&rule.baseline_span_id, 200, "baselineSpanId")?;
            rule.baseline_event_id =
                normalize_optional(rule.baseline_event_id, 200, "baselineEventId")?;
            if rule.sequence_index < 0 {
                return Err(FailureServiceError::validation(
                    "sequenceIndex",
                    "must be at least 0",
                ));
            }
            if !rule.descriptor.is_object() {
                return Err(FailureServiceError::validation(
                    "descriptor",
                    "must be a JSON object",
                ));
            }
            Ok(rule)
        })
        .collect()
}

fn read_boundary_rules(
    conn: &Connection,
    branch_id: &BranchId,
) -> Result<Vec<BranchBoundaryRule>, FailureServiceError> {
    let mut statement = conn
        .prepare(
            r#"
            SELECT id, ordinal, role, boundary_kind, operation_kind,
                   operation_name, operation_server, agent_scope, sequence_index,
                   baseline_span_id, baseline_event_id, recorded_value_json,
                   descriptor_json, recorded_digest
            FROM branch_boundary_rules
            WHERE branch_id = ?1
            ORDER BY ordinal, id
            "#,
        )
        .map_err(db_error("read_branch_boundary_rules"))?;
    let rows = statement
        .query_map(params![branch_id.as_str()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, Option<String>>(7)?,
                row.get::<_, i64>(8)?,
                row.get::<_, String>(9)?,
                row.get::<_, Option<String>>(10)?,
                row.get::<_, String>(11)?,
                row.get::<_, String>(12)?,
                row.get::<_, String>(13)?,
            ))
        })
        .map_err(db_error("read_branch_boundary_rules"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error("read_branch_boundary_rules"))?;

    rows.into_iter()
        .map(
            |(
                id,
                ordinal,
                role,
                boundary_kind,
                operation_kind,
                operation_name,
                operation_server,
                agent_scope,
                sequence_index,
                baseline_span_id,
                baseline_event_id,
                recorded_value_json,
                descriptor_json,
                recorded_digest,
            )| {
                Ok(BranchBoundaryRule {
                    id: id.clone(),
                    ordinal,
                    role: BoundaryRole::from_stored(&role)?,
                    boundary_kind: BoundaryKind::from_stored(&boundary_kind)?,
                    operation_kind: OperationKind::from_stored(&operation_kind)?,
                    operation_name,
                    operation_server,
                    agent_scope,
                    sequence_index,
                    baseline_span_id,
                    baseline_event_id,
                    recorded_value: decode_json(recorded_value_json, "branch_boundary_rule", &id)?,
                    descriptor: decode_json(descriptor_json, "branch_boundary_rule", &id)?,
                    recorded_digest,
                })
            },
        )
        .collect()
}

fn read_branch(
    conn: &Connection,
    branch_id: &BranchId,
) -> Result<Option<Branch>, FailureServiceError> {
    let row = conn
        .query_row(
            r#"
            SELECT failure_id, parent_branch_id, depth, baseline_kind,
                   baseline_snapshot_id, baseline_digest, title, hypothesis,
                   change_summary, constants_json, intervention_mode,
                   intervention_count, skipped_boundary_count,
                   version, created_at, updated_at
            FROM failure_branches
            WHERE id = ?1
            "#,
            params![branch_id.as_str()],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, String>(7)?,
                    row.get::<_, Option<String>>(8)?,
                    row.get::<_, String>(9)?,
                    row.get::<_, String>(10)?,
                    row.get::<_, i64>(11)?,
                    row.get::<_, i64>(12)?,
                    row.get::<_, i64>(13)?,
                    row.get::<_, String>(14)?,
                    row.get::<_, String>(15)?,
                ))
            },
        )
        .optional()
        .map_err(db_error("read_branch"))?;
    let Some((
        failure_id,
        parent_branch_id,
        depth,
        baseline_kind,
        baseline_snapshot_id,
        baseline_digest,
        title,
        hypothesis,
        change_summary,
        constants_json,
        intervention_mode,
        intervention_count,
        skipped_boundary_count,
        version,
        created_at,
        updated_at,
    )) = row
    else {
        return Ok(None);
    };
    let rules = read_boundary_rules(conn, branch_id)?;
    Ok(Some(Branch {
        id: branch_id.clone(),
        failure_id: FailureId::parse(failure_id)?,
        parent_branch_id: parent_branch_id.map(BranchId::parse).transpose()?,
        depth,
        baseline_kind: BaselineKind::from_stored(&baseline_kind)?,
        baseline_snapshot_id,
        baseline_digest,
        title,
        hypothesis,
        change_summary,
        constants: decode_json(constants_json, "branch", branch_id.as_str())?,
        intervention_mode: BranchInterventionMode::from_stored(&intervention_mode)?,
        intervention_count,
        skipped_boundary_count,
        version,
        created_at,
        updated_at,
        boundary_rules: rules,
    }))
}

fn branch_matches_create(
    branch: &Branch,
    input: &CreateBranchInput,
    baseline_kind: BaselineKind,
    baseline_snapshot_id: &str,
    baseline_digest: &str,
    rules: &[CreateBoundaryRuleInput],
) -> bool {
    branch.failure_id == input.failure_id
        && branch.parent_branch_id == input.parent_branch_id
        && branch.baseline_kind == baseline_kind
        && branch.baseline_snapshot_id == baseline_snapshot_id
        && branch.baseline_digest == baseline_digest
        && branch.title == input.title
        && branch.hypothesis == input.hypothesis
        && branch.change_summary == input.change_summary
        && branch.constants == input.constants
        && branch.boundary_rules.len() == rules.len()
        && branch
            .boundary_rules
            .iter()
            .zip(rules)
            .all(|(existing, requested)| {
                existing.role == requested.role
                    && existing.boundary_kind == requested.boundary_kind
                    && existing.operation_kind == requested.operation_kind
                    && existing.operation_name == requested.operation_name
                    && existing.operation_server == requested.operation_server
                    && existing.agent_scope == requested.agent_scope
                    && existing.sequence_index == requested.sequence_index
                    && existing.baseline_span_id == requested.baseline_span_id
                    && existing.baseline_event_id == requested.baseline_event_id
                    && existing.recorded_value == requested.recorded_value
                    && existing.descriptor == requested.descriptor
            })
}

fn read_latest_attempt(
    conn: &Connection,
    branch_id: &BranchId,
) -> Result<Option<BranchAttemptSummary>, FailureServiceError> {
    conn.query_row(
        r#"
        SELECT id, attempt_number, status, bound_trace_id, result_trace_id,
               result_snapshot_id, updated_at
        FROM branch_attempts
        WHERE branch_id = ?1
        ORDER BY attempt_number DESC
        LIMIT 1
        "#,
        params![branch_id.as_str()],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, String>(6)?,
            ))
        },
    )
    .optional()
    .map_err(db_error("read_latest_branch_attempt"))?
    .map(
        |(
            id,
            attempt_number,
            status,
            bound_trace_id,
            result_trace_id,
            result_snapshot_id,
            updated_at,
        )| {
            Ok(BranchAttemptSummary {
                id: BranchAttemptId::parse(id)?,
                attempt_number,
                status: BranchAttemptStatus::from_stored(&status)?,
                bound_trace_id,
                result_trace_id,
                result_snapshot_id,
                updated_at,
            })
        },
    )
    .transpose()
}

fn read_latest_selected_occurrence(
    conn: &Connection,
    branch_id: &BranchId,
) -> Result<Option<(BreakpointOccurrence, Option<BranchDecision>)>, FailureServiceError> {
    let occurrence_id = conn
        .query_row(
            r#"
            SELECT occurrence.id
            FROM branch_occurrences occurrence
            JOIN branch_attempts attempt ON attempt.id = occurrence.attempt_id
            JOIN branch_boundary_rules rule ON rule.id = occurrence.boundary_rule_id
            WHERE attempt.id = (
              SELECT latest.id
              FROM branch_attempts latest
              WHERE latest.branch_id = ?1
              ORDER BY latest.attempt_number DESC, latest.id DESC
              LIMIT 1
            )
              AND rule.role = 'selected'
            ORDER BY occurrence.registered_at DESC, occurrence.id DESC
            LIMIT 1
            "#,
            params![branch_id.as_str()],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(db_error("read_latest_selected_branch_occurrence"))?;
    let Some(occurrence_id) = occurrence_id else {
        return Ok(None);
    };
    let occurrence_id = OccurrenceId::parse(occurrence_id)?;
    let occurrence = read_occurrence(conn, &occurrence_id)?.ok_or_else(|| {
        FailureServiceError::internal("read_latest_selected_branch_occurrence", false)
    })?;
    let decision = read_decision(conn, &occurrence_id)?;
    Ok(Some((occurrence, decision)))
}

fn read_branch_attempt_records(
    conn: &Connection,
    branch_id: &BranchId,
) -> Result<Vec<BranchAttemptRecord>, FailureServiceError> {
    let attempt_ids = {
        let mut statement = conn
            .prepare(
                r#"
                SELECT id
                FROM branch_attempts
                WHERE branch_id = ?1
                ORDER BY attempt_number DESC, id DESC
                "#,
            )
            .map_err(db_error("list_branch_workspace_attempts"))?;
        let rows = statement
            .query_map(params![branch_id.as_str()], |row| row.get::<_, String>(0))
            .map_err(db_error("list_branch_workspace_attempts"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error("list_branch_workspace_attempts"))?;
        rows
    };
    attempt_ids
        .into_iter()
        .map(|attempt_id| {
            let attempt_id = BranchAttemptId::parse(attempt_id)?;
            let attempt = read_attempt(conn, &attempt_id)?
                .map(|value| value.0)
                .ok_or_else(|| {
                    FailureServiceError::internal("read_branch_workspace_attempt", false)
                })?;
            let occurrence_ids = {
                let mut statement = conn
                    .prepare(
                        r#"
                        SELECT id
                        FROM branch_occurrences
                        WHERE attempt_id = ?1
                        ORDER BY registered_at, id
                        "#,
                    )
                    .map_err(db_error("list_branch_workspace_occurrences"))?;
                let rows = statement
                    .query_map(params![attempt_id.as_str()], |row| row.get::<_, String>(0))
                    .map_err(db_error("list_branch_workspace_occurrences"))?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(db_error("list_branch_workspace_occurrences"))?;
                rows
            };
            let occurrences = occurrence_ids
                .into_iter()
                .map(|occurrence_id| {
                    let occurrence_id = OccurrenceId::parse(occurrence_id)?;
                    let occurrence = read_occurrence(conn, &occurrence_id)?.ok_or_else(|| {
                        FailureServiceError::internal("read_branch_workspace_occurrence", false)
                    })?;
                    let decision = read_decision(conn, &occurrence_id)?;
                    Ok(BranchOccurrenceRecord {
                        occurrence,
                        decision,
                    })
                })
                .collect::<Result<Vec<_>, FailureServiceError>>()?;
            Ok(BranchAttemptRecord {
                attempt,
                occurrences,
            })
        })
        .collect()
}

fn read_attempt(
    conn: &Connection,
    attempt_id: &BranchAttemptId,
) -> Result<Option<(BranchAttempt, FailureId)>, FailureServiceError> {
    conn.query_row(
        r#"
        SELECT attempt.branch_id, attempt.attempt_number, attempt.status,
               attempt.protocol_version, attempt.prefix_cursor,
               attempt.bound_trace_id, attempt.heartbeat_at,
               attempt.result_trace_id, attempt.result_snapshot_id,
               attempt.result_snapshot_digest, attempt.failure_code,
               attempt.failure_message, attempt.version, attempt.created_at,
               attempt.started_at, attempt.updated_at, attempt.completed_at,
               branch.failure_id
        FROM branch_attempts attempt
        JOIN failure_branches branch ON branch.id = attempt.branch_id
        WHERE attempt.id = ?1
        "#,
        params![attempt_id.as_str()],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, Option<String>>(7)?,
                row.get::<_, Option<String>>(8)?,
                row.get::<_, Option<String>>(9)?,
                row.get::<_, Option<String>>(10)?,
                row.get::<_, Option<String>>(11)?,
                row.get::<_, i64>(12)?,
                row.get::<_, String>(13)?,
                row.get::<_, Option<String>>(14)?,
                row.get::<_, String>(15)?,
                row.get::<_, Option<String>>(16)?,
                row.get::<_, String>(17)?,
            ))
        },
    )
    .optional()
    .map_err(db_error("read_branch_attempt"))?
    .map(
        |(
            branch_id,
            attempt_number,
            status,
            protocol_version,
            prefix_cursor,
            bound_trace_id,
            heartbeat_at,
            result_trace_id,
            result_snapshot_id,
            result_snapshot_digest,
            failure_code,
            failure_message,
            version,
            created_at,
            started_at,
            updated_at,
            completed_at,
            failure_id,
        )| {
            Ok((
                BranchAttempt {
                    id: attempt_id.clone(),
                    branch_id: BranchId::parse(branch_id)?,
                    attempt_number,
                    status: BranchAttemptStatus::from_stored(&status)?,
                    protocol_version,
                    prefix_cursor,
                    bound_trace_id,
                    heartbeat_at,
                    result_trace_id,
                    result_snapshot_id,
                    result_snapshot_digest,
                    failure_code,
                    failure_message,
                    version,
                    created_at,
                    started_at,
                    updated_at,
                    completed_at,
                },
                FailureId::parse(failure_id)?,
            ))
        },
    )
    .transpose()
}

fn lowercase_trace_id(value: &str) -> bool {
    value.len() == 32
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn lowercase_span_id(value: &str) -> bool {
    value.len() == 16
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn sha256_text(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))
}

fn value_kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn validate_return_envelope(
    occurrence: &BreakpointOccurrence,
    provenance: Option<Provenance>,
    payload: &Value,
) -> Vec<String> {
    let mut errors = Vec::new();
    let Some(recorded) = occurrence.recorded_value.as_object() else {
        return vec!["recorded boundary envelope is corrupt".into()];
    };
    let Some(candidate) = payload.as_object() else {
        return vec!["value must be a result/error envelope object".into()];
    };
    let recorded_kind = recorded.get("kind").and_then(Value::as_str);
    let candidate_kind = candidate.get("kind").and_then(Value::as_str);
    if !matches!(candidate_kind, Some("result" | "error")) {
        errors.push("kind must be result or error".into());
    }
    if candidate_kind != recorded_kind {
        errors.push("kind must match the recorded boundary kind".into());
    }
    match candidate_kind {
        Some("result") => {
            if candidate.keys().any(|key| key != "kind" && key != "value") {
                errors.push("result envelope may contain only kind and value".into());
            }
            let Some(value) = candidate.get("value") else {
                errors.push("result envelope requires value".into());
                return errors;
            };
            if let Some(expected) = occurrence
                .descriptor
                .get("jsonKind")
                .and_then(Value::as_str)
            {
                if value_kind(value) != expected {
                    errors.push(format!("result value must remain JSON {expected}"));
                }
            }
        }
        Some("error") => {
            if candidate.keys().any(|key| key != "kind" && key != "error") {
                errors.push("error envelope may contain only kind and error".into());
            }
            let error = candidate.get("error").and_then(Value::as_object);
            match error {
                Some(error) => {
                    if error.keys().any(|key| key != "kind" && key != "message") {
                        errors.push("error value may contain only kind and message".into());
                    }
                    if error
                        .get("kind")
                        .and_then(Value::as_str)
                        .is_none_or(|value| value.trim().is_empty())
                    {
                        errors.push("error.kind must be a non-empty string".into());
                    }
                    if !matches!(
                        error.get("message"),
                        None | Some(Value::Null) | Some(Value::String(_))
                    ) {
                        errors.push("error.message must be a string or null".into());
                    }
                }
                None => errors.push("error envelope requires an error object".into()),
            }
        }
        _ => {}
    }
    if provenance == Some(Provenance::Recorded) && payload != &occurrence.recorded_value {
        errors.push("Recorded must use the exact baseline envelope".into());
    }
    errors
}

fn validate_input_value(
    occurrence: &BreakpointOccurrence,
    provenance: Option<Provenance>,
    payload: &Value,
) -> Vec<String> {
    let Some(candidate) = payload.as_object() else {
        return vec!["input value must be a JSON object".into()];
    };
    let Some(recorded) = occurrence.recorded_value.as_object() else {
        return vec!["recorded input value is corrupt".into()];
    };
    if provenance == Some(Provenance::Recorded) && payload != &occurrence.recorded_value {
        return vec!["Recorded must use the exact baseline input".into()];
    }

    let parameters = occurrence
        .descriptor
        .get("parameters")
        .and_then(Value::as_array);
    let expected = parameters
        .map(|parameters| {
            parameters
                .iter()
                .filter(|parameter| {
                    parameter.get("editable").and_then(Value::as_bool) == Some(true)
                })
                .filter_map(|parameter| {
                    parameter
                        .get("name")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                })
                .collect::<Vec<_>>()
        })
        .filter(|parameters| !parameters.is_empty())
        .unwrap_or_else(|| recorded.keys().cloned().collect());
    let mut actual = candidate.keys().cloned().collect::<Vec<_>>();
    actual.sort();
    let mut expected_sorted = expected.clone();
    expected_sorted.sort();
    let mut errors = Vec::new();
    if actual != expected_sorted {
        errors.push("input keys must exactly match editable parameters".into());
    }

    for name in expected {
        let Some(value) = candidate.get(&name) else {
            continue;
        };
        let declared_kind = parameters
            .and_then(|parameters| {
                parameters.iter().find(|parameter| {
                    parameter.get("name").and_then(Value::as_str) == Some(name.as_str())
                })
            })
            .and_then(|parameter| parameter.get("jsonKind"))
            .and_then(Value::as_str)
            .or_else(|| recorded.get(&name).map(value_kind));
        if let Some(expected_kind) = declared_kind {
            if value_kind(value) != expected_kind {
                errors.push(format!(
                    "input parameter {name} must remain JSON {expected_kind}"
                ));
            }
        }
    }
    if let Some(schema) = occurrence.descriptor.get("jsonSchema") {
        validate_schema_value(payload, schema, "input", &mut errors);
    }
    errors
}

fn validate_recorded_shape(
    recorded: &Value,
    candidate: &Value,
    path: &str,
    errors: &mut Vec<String>,
) {
    let expected_kind = value_kind(recorded);
    if value_kind(candidate) != expected_kind {
        errors.push(format!("{path} must remain JSON {expected_kind}"));
        return;
    }
    match (recorded, candidate) {
        (Value::Object(recorded), Value::Object(candidate)) => {
            let recorded_keys = recorded.keys().collect::<HashSet<_>>();
            let candidate_keys = candidate.keys().collect::<HashSet<_>>();
            if recorded_keys != candidate_keys {
                errors.push(format!("{path} keys must exactly match recorded"));
                return;
            }
            for (key, value) in recorded {
                validate_recorded_shape(value, &candidate[key], &format!("{path}.{key}"), errors);
            }
        }
        (Value::Array(recorded), Value::Array(candidate)) => {
            if recorded.len() != candidate.len() {
                errors.push(format!("{path} entry count must exactly match recorded"));
                return;
            }
            for (index, (before, after)) in recorded.iter().zip(candidate).enumerate() {
                validate_recorded_shape(before, after, &format!("{path}[{index}]"), errors);
            }
        }
        _ => {}
    }
}

fn validate_messages_value(
    occurrence: &BreakpointOccurrence,
    provenance: Option<Provenance>,
    payload: &Value,
) -> Vec<String> {
    if provenance == Some(Provenance::Recorded) && payload != &occurrence.recorded_value {
        return vec!["Recorded must use the exact baseline messages".into()];
    }
    let Some(recorded) = occurrence
        .recorded_value
        .get("messages")
        .and_then(Value::as_array)
    else {
        return vec!["recorded message boundary is corrupt".into()];
    };
    let Some(candidate) = payload.get("messages").and_then(Value::as_array) else {
        return vec!["message input must contain a messages array".into()];
    };
    let mut errors = Vec::new();
    validate_recorded_shape(
        &occurrence.recorded_value,
        payload,
        "messages input",
        &mut errors,
    );
    if recorded.len() == candidate.len() {
        for (index, (before, after)) in recorded.iter().zip(candidate).enumerate() {
            let before_role = before.get("role").and_then(Value::as_str);
            let after_role = after.get("role").and_then(Value::as_str);
            if before_role != after_role {
                errors.push(format!(
                    "messages[{index}].role must remain {}",
                    before_role.unwrap_or("recorded")
                ));
            }
        }
    }
    errors
}

fn validate_model_output_value(
    occurrence: &BreakpointOccurrence,
    provenance: Option<Provenance>,
    payload: &Value,
) -> Vec<String> {
    let mut errors = validate_return_envelope(occurrence, provenance, payload);
    let Some(recorded) = occurrence.recorded_value.get("value") else {
        errors.push("recorded model output is corrupt".into());
        return errors;
    };
    let Some(candidate) = payload.get("value") else {
        return errors;
    };
    validate_recorded_shape(recorded, candidate, "model output", &mut errors);
    if !candidate.get("content").is_some_and(Value::is_string) {
        errors.push("model output.content must remain a string".into());
    }
    errors
}

fn validate_schema_value(value: &Value, schema: &Value, path: &str, errors: &mut Vec<String>) {
    let Some(schema) = schema.as_object() else {
        errors.push(format!("{path} schema must be an object"));
        return;
    };
    if schema.keys().any(|key| {
        !matches!(
            key.as_str(),
            "type" | "properties" | "required" | "additionalProperties" | "items" | "enum"
        )
    }) {
        errors.push(format!("{path} schema contains unsupported fields"));
        return;
    }
    if let Some(expected) = schema.get("type").and_then(Value::as_str) {
        let matches = match expected {
            "null" => value.is_null(),
            "boolean" => value.is_boolean(),
            "number" => value.is_number(),
            "integer" => value.as_i64().is_some() || value.as_u64().is_some(),
            "string" => value.is_string(),
            "array" => value.is_array(),
            "object" => value.is_object(),
            _ => {
                errors.push(format!("{path} schema type is unsupported"));
                false
            }
        };
        if !matches {
            errors.push(format!("{path} must be JSON Schema {expected}"));
            return;
        }
    }
    if let Some(values) = schema.get("enum") {
        let Some(values) = values.as_array().filter(|values| !values.is_empty()) else {
            errors.push(format!("{path} schema enum must be a non-empty array"));
            return;
        };
        if !values.contains(value) {
            errors.push(format!("{path} must match the captured enum"));
        }
    }
    if let Some(object) = value.as_object() {
        let properties = schema
            .get("properties")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        if let Some(required) = schema.get("required") {
            let Some(required) = required.as_array() else {
                errors.push(format!("{path} schema required must be a string array"));
                return;
            };
            for name in required {
                let Some(name) = name.as_str() else {
                    errors.push(format!("{path} schema required must be a string array"));
                    continue;
                };
                if !object.contains_key(name) {
                    errors.push(format!("{path}.{name} is required"));
                }
            }
        }
        match schema.get("additionalProperties") {
            Some(Value::Bool(false)) => {
                for name in object.keys() {
                    if !properties.contains_key(name) {
                        errors.push(format!("{path}.{name} is not allowed by the schema"));
                    }
                }
            }
            Some(Value::Bool(true)) | None => {}
            Some(_) => errors.push(format!(
                "{path} schema additionalProperties must be a boolean"
            )),
        }
        for (name, property_schema) in properties {
            if let Some(property_value) = object.get(&name) {
                validate_schema_value(
                    property_value,
                    &property_schema,
                    &format!("{path}.{name}"),
                    errors,
                );
            }
        }
    }
    if let (Some(items), Some(array)) = (schema.get("items"), value.as_array()) {
        for (index, item) in array.iter().enumerate() {
            validate_schema_value(item, items, &format!("{path}[{index}]"), errors);
        }
    }
}

fn read_occurrence(
    conn: &Connection,
    occurrence_id: &OccurrenceId,
) -> Result<Option<BreakpointOccurrence>, FailureServiceError> {
    conn.query_row(
        r#"
        SELECT attempt_id, boundary_rule_id, request_id, request_hash,
               runtime_span_id, parent_runtime_span_id, sequence_index, state,
               recorded_value_json, current_value_json, descriptor_json,
               validation_errors_json, registered_at, waiting_at, decided_at,
               delivered_at
        FROM branch_occurrences
        WHERE id = ?1
        "#,
        params![occurrence_id.as_str()],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, i64>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, String>(8)?,
                row.get::<_, String>(9)?,
                row.get::<_, String>(10)?,
                row.get::<_, String>(11)?,
                row.get::<_, String>(12)?,
                row.get::<_, Option<String>>(13)?,
                row.get::<_, Option<String>>(14)?,
                row.get::<_, Option<String>>(15)?,
            ))
        },
    )
    .optional()
    .map_err(db_error("read_branch_occurrence"))?
    .map(
        |(
            attempt_id,
            boundary_rule_id,
            request_id,
            request_hash,
            runtime_span_id,
            parent_runtime_span_id,
            sequence_index,
            state,
            recorded_value_json,
            current_value_json,
            descriptor_json,
            validation_errors_json,
            registered_at,
            waiting_at,
            decided_at,
            delivered_at,
        )| {
            let validation_errors = decode_json(
                validation_errors_json,
                "branch_occurrence",
                occurrence_id.as_str(),
            )?;
            let validation_errors: Vec<String> = serde_json::from_value(validation_errors)
                .map_err(|_| {
                    FailureServiceError::evidence_corrupt(
                        "branch_occurrence",
                        occurrence_id.as_str(),
                        "stored validation errors are invalid",
                    )
                })?;
            Ok(BreakpointOccurrence {
                id: occurrence_id.clone(),
                attempt_id: BranchAttemptId::parse(attempt_id)?,
                boundary_rule_id,
                request_id,
                request_hash,
                runtime_span_id,
                parent_runtime_span_id,
                sequence_index,
                state: OccurrenceState::from_stored(&state)?,
                recorded_value: decode_json(
                    recorded_value_json,
                    "branch_occurrence",
                    occurrence_id.as_str(),
                )?,
                current_value: decode_json(
                    current_value_json,
                    "branch_occurrence",
                    occurrence_id.as_str(),
                )?,
                descriptor: decode_json(
                    descriptor_json,
                    "branch_occurrence",
                    occurrence_id.as_str(),
                )?,
                validation_errors,
                registered_at,
                waiting_at,
                decided_at,
                delivered_at,
            })
        },
    )
    .transpose()
}

fn actor_from_stored(kind: &str, label: String) -> Result<MutationActor, FailureServiceError> {
    let kind = match kind {
        "desktop_user" => ActorKind::DesktopUser,
        "ide_agent" => ActorKind::IdeAgent,
        "system" => ActorKind::System,
        _ => {
            return Err(FailureServiceError::evidence_corrupt(
                "branch_decision",
                kind,
                "invalid stored actor kind",
            ))
        }
    };
    Ok(MutationActor { kind, label })
}

fn read_assessment(
    conn: &Connection,
    assessment_id: &BranchAssessmentId,
) -> Result<Option<BranchAssessment>, FailureServiceError> {
    conn.query_row(
        r#"
        SELECT branch_id, value, source, label, evidence_json,
               actor_kind, actor_label, created_at
        FROM branch_assessments
        WHERE id = ?1
        "#,
        params![assessment_id.as_str()],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, String>(7)?,
            ))
        },
    )
    .optional()
    .map_err(db_error("read_branch_assessment"))?
    .map(
        |(branch_id, value, source, label, evidence_json, actor_kind, actor_label, created_at)| {
            let evidence = decode_json(evidence_json, "branch_assessment", assessment_id.as_str())?;
            Ok(BranchAssessment {
                id: assessment_id.clone(),
                branch_id: BranchId::parse(branch_id)?,
                value: DiagnosticAssessmentValue::from_stored(&value)?,
                source: DiagnosticAssessmentSource::from_stored(&source)?,
                label,
                evidence: serde_json::from_value(evidence).map_err(|_| {
                    FailureServiceError::evidence_corrupt(
                        "branch_assessment",
                        assessment_id.as_str(),
                        "stored evidence has an invalid shape",
                    )
                })?,
                actor: actor_from_stored(&actor_kind, actor_label)?,
                created_at,
            })
        },
    )
    .transpose()
}

fn read_assessments(
    conn: &Connection,
    branch_id: &BranchId,
) -> Result<Vec<BranchAssessment>, FailureServiceError> {
    let mut statement = conn
        .prepare(
            r#"
            SELECT id
            FROM branch_assessments
            WHERE branch_id = ?1
            ORDER BY created_at DESC, id DESC
            "#,
        )
        .map_err(db_error("list_branch_assessments"))?;
    let ids = statement
        .query_map(params![branch_id.as_str()], |row| row.get::<_, String>(0))
        .map_err(db_error("list_branch_assessments"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error("list_branch_assessments"))?;
    drop(statement);
    ids.into_iter()
        .map(|id| {
            let id = BranchAssessmentId::parse(id)?;
            read_assessment(conn, &id)?.ok_or_else(|| {
                FailureServiceError::internal("read_listed_branch_assessment", false)
            })
        })
        .collect()
}

struct GraphDiagnostics {
    latest_assessments: HashMap<String, BranchAssessment>,
    finding_counts: HashMap<String, i64>,
}

fn read_graph_diagnostics(
    conn: &Connection,
    failure_id: &FailureId,
) -> Result<GraphDiagnostics, FailureServiceError> {
    let mut assessment_statement = conn
        .prepare(
            r#"
            SELECT assessment.id, assessment.branch_id, assessment.value,
                   assessment.source, assessment.label, assessment.evidence_json,
                   assessment.actor_kind, assessment.actor_label, assessment.created_at
            FROM branch_assessments assessment
            JOIN failure_branches branch ON branch.id = assessment.branch_id
            WHERE branch.failure_id = ?1
            ORDER BY assessment.branch_id, assessment.created_at DESC, assessment.id DESC
            "#,
        )
        .map_err(db_error("read_branch_graph_assessments"))?;
    let rows = assessment_statement
        .query_map(params![failure_id.as_str()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, String>(8)?,
            ))
        })
        .map_err(db_error("read_branch_graph_assessments"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error("read_branch_graph_assessments"))?;
    drop(assessment_statement);
    let mut assessments = HashMap::new();
    for (id, branch_id, value, source, label, evidence_json, actor_kind, actor_label, created_at) in
        rows
    {
        if assessments.contains_key(&branch_id) {
            continue;
        }
        let assessment_id = BranchAssessmentId::parse(id)?;
        let evidence = decode_json(evidence_json, "branch_assessment", assessment_id.as_str())?;
        assessments.insert(
            branch_id.clone(),
            BranchAssessment {
                id: assessment_id,
                branch_id: BranchId::parse(branch_id)?,
                value: DiagnosticAssessmentValue::from_stored(&value)?,
                source: DiagnosticAssessmentSource::from_stored(&source)?,
                label,
                evidence: serde_json::from_value(evidence).map_err(|_| {
                    FailureServiceError::evidence_corrupt(
                        "branch_assessment",
                        "graph_projection",
                        "stored evidence has an invalid shape",
                    )
                })?,
                actor: actor_from_stored(&actor_kind, actor_label)?,
                created_at,
            },
        );
    }
    let mut finding_statement = conn
        .prepare(
            r#"
            SELECT finding.branch_id, COUNT(*)
            FROM branch_findings finding
            JOIN failure_branches branch ON branch.id = finding.branch_id
            WHERE branch.failure_id = ?1
            GROUP BY finding.branch_id
            "#,
        )
        .map_err(db_error("read_branch_graph_findings"))?;
    let finding_counts = finding_statement
        .query_map(params![failure_id.as_str()], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })
        .map_err(db_error("read_branch_graph_findings"))?
        .collect::<Result<HashMap<_, _>, _>>()
        .map_err(db_error("read_branch_graph_findings"))?;
    Ok(GraphDiagnostics {
        latest_assessments: assessments,
        finding_counts,
    })
}

fn read_latest_attempt_record(
    conn: &Connection,
    branch_id: &BranchId,
) -> Result<Option<BranchAttempt>, FailureServiceError> {
    let attempt_id = conn
        .query_row(
            r#"
            SELECT id
            FROM branch_attempts
            WHERE branch_id = ?1
            ORDER BY attempt_number DESC
            LIMIT 1
            "#,
            params![branch_id.as_str()],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(db_error("read_latest_experiment_attempt"))?;
    attempt_id
        .map(BranchAttemptId::parse)
        .transpose()?
        .map(|attempt_id| {
            read_attempt(conn, &attempt_id)?
                .map(|value| value.0)
                .ok_or_else(|| {
                    FailureServiceError::internal("read_latest_experiment_attempt", false)
                })
        })
        .transpose()
}

fn experiment_status(
    stored_status: &str,
    latest_attempt: Option<&BranchAttempt>,
) -> Result<ExperimentSessionStatus, FailureServiceError> {
    match stored_status {
        "promoted" => return Ok(ExperimentSessionStatus::Promoted),
        "discarded" => return Ok(ExperimentSessionStatus::Discarded),
        "draft" => {}
        _ => {
            return Err(FailureServiceError::evidence_corrupt(
                "experiment_session",
                stored_status,
                "invalid stored experiment status",
            ))
        }
    }
    Ok(match latest_attempt.map(|attempt| attempt.status) {
        None => ExperimentSessionStatus::Draft,
        Some(BranchAttemptStatus::Armed) => ExperimentSessionStatus::Armed,
        Some(BranchAttemptStatus::Replaying) => ExperimentSessionStatus::Replaying,
        Some(BranchAttemptStatus::Waiting) => ExperimentSessionStatus::Paused,
        Some(BranchAttemptStatus::RunningLive) => ExperimentSessionStatus::RunningLive,
        Some(BranchAttemptStatus::Completed) => ExperimentSessionStatus::Completed,
        Some(BranchAttemptStatus::Cancelled) => ExperimentSessionStatus::Cancelled,
        Some(BranchAttemptStatus::Failed) => ExperimentSessionStatus::Failed,
    })
}

fn read_experiment_session_row(
    conn: &Connection,
    session_id: &ExperimentSessionId,
    expected_failure_id: Option<&FailureId>,
) -> Result<Option<ExperimentSession>, FailureServiceError> {
    let row = conn
        .query_row(
            r#"
            SELECT failure_id, branch_id, expected_effect, status, version,
                   created_at, updated_at, promoted_at, discarded_at
            FROM failure_experiment_sessions
            WHERE id = ?1
            "#,
            params![session_id.as_str()],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, Option<String>>(7)?,
                    row.get::<_, Option<String>>(8)?,
                ))
            },
        )
        .optional()
        .map_err(db_error("read_experiment_session"))?;
    let Some((
        failure_id,
        branch_id,
        expected_effect,
        stored_status,
        version,
        created_at,
        updated_at,
        promoted_at,
        discarded_at,
    )) = row
    else {
        return Ok(None);
    };
    let failure_id = FailureId::parse(failure_id)?;
    if expected_failure_id.is_some_and(|expected| expected != &failure_id) {
        return Ok(None);
    }
    let branch_id = BranchId::parse(branch_id)?;
    let branch = read_branch(conn, &branch_id)?
        .ok_or_else(|| FailureServiceError::branch_not_found(branch_id.as_str()))?;
    let latest_attempt = read_latest_attempt_record(conn, &branch_id)?;
    let selected_rules = branch
        .boundary_rules
        .iter()
        .filter(|rule| rule.role == BoundaryRole::Selected)
        .cloned()
        .collect::<Vec<_>>();
    let selected_breakpoint_count = selected_rules.len() as i64;
    let mut interventions = Vec::with_capacity(selected_rules.len());
    let mut skipped_boundary_rule_ids = Vec::new();
    let mut edited_breakpoint_count = 0;
    for rule in &selected_rules {
        let occurrence_id = latest_attempt
            .as_ref()
            .map(|attempt| {
                conn.query_row(
                    r#"
                    SELECT id
                    FROM branch_occurrences
                    WHERE attempt_id = ?1 AND boundary_rule_id = ?2
                    ORDER BY registered_at DESC, id DESC
                    LIMIT 1
                    "#,
                    params![attempt.id.as_str(), rule.id],
                    |row| row.get::<_, String>(0),
                )
                .optional()
                .map_err(db_error("read_experiment_intervention_occurrence"))
            })
            .transpose()?
            .flatten();
        let decision = occurrence_id
            .map(OccurrenceId::parse)
            .transpose()?
            .map(|occurrence_id| read_decision(conn, &occurrence_id))
            .transpose()?
            .flatten();
        let changed = decision
            .as_ref()
            .is_some_and(|decision| decision.provenance == Some(Provenance::Edited));
        if changed {
            edited_breakpoint_count += 1;
        }
        if latest_attempt
            .as_ref()
            .is_some_and(|attempt| attempt.status == BranchAttemptStatus::Completed)
            && decision.is_none()
        {
            skipped_boundary_rule_ids.push(rule.id.clone());
        }
        interventions.push(ExperimentIntervention {
            boundary_rule_id: rule.id.clone(),
            boundary_kind: rule.boundary_kind,
            operation_kind: rule.operation_kind,
            operation_name: rule.operation_name.clone(),
            sequence_index: rule.sequence_index,
            decision_kind: decision.as_ref().map(|decision| decision.kind),
            provenance: decision.as_ref().and_then(|decision| decision.provenance),
            changed,
        });
    }
    let status = experiment_status(&stored_status, latest_attempt.as_ref())?;
    Ok(Some(ExperimentSession {
        id: session_id.clone(),
        failure_id,
        branch,
        expected_effect,
        status,
        latest_attempt,
        interventions,
        selected_breakpoint_count,
        edited_breakpoint_count,
        skipped_boundary_rule_ids,
        version,
        created_at,
        updated_at,
        promoted_at,
        discarded_at,
    }))
}

fn read_finding(
    conn: &Connection,
    finding_id: &BranchFindingId,
) -> Result<Option<BranchFinding>, FailureServiceError> {
    conn.query_row(
        r#"
        SELECT branch_id, body, evidence_json, version,
               actor_kind, actor_label, created_at, updated_at
        FROM branch_findings
        WHERE id = ?1
        "#,
        params![finding_id.as_str()],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, String>(7)?,
            ))
        },
    )
    .optional()
    .map_err(db_error("read_branch_finding"))?
    .map(
        |(
            branch_id,
            body,
            evidence_json,
            version,
            actor_kind,
            actor_label,
            created_at,
            updated_at,
        )| {
            let evidence = decode_json(evidence_json, "branch_finding", finding_id.as_str())?;
            Ok(BranchFinding {
                id: finding_id.clone(),
                branch_id: BranchId::parse(branch_id)?,
                body,
                evidence: serde_json::from_value(evidence).map_err(|_| {
                    FailureServiceError::evidence_corrupt(
                        "branch_finding",
                        finding_id.as_str(),
                        "stored evidence has an invalid shape",
                    )
                })?,
                version,
                actor: actor_from_stored(&actor_kind, actor_label)?,
                created_at,
                updated_at,
            })
        },
    )
    .transpose()
}

fn read_findings(
    conn: &Connection,
    branch_id: &BranchId,
) -> Result<Vec<BranchFinding>, FailureServiceError> {
    let mut statement = conn
        .prepare(
            r#"
            SELECT id
            FROM branch_findings
            WHERE branch_id = ?1
            ORDER BY updated_at DESC, id DESC
            "#,
        )
        .map_err(db_error("list_branch_findings"))?;
    let ids = statement
        .query_map(params![branch_id.as_str()], |row| row.get::<_, String>(0))
        .map_err(db_error("list_branch_findings"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error("list_branch_findings"))?;
    drop(statement);
    ids.into_iter()
        .map(|id| {
            let id = BranchFindingId::parse(id)?;
            read_finding(conn, &id)?
                .ok_or_else(|| FailureServiceError::internal("read_listed_branch_finding", false))
        })
        .collect()
}

fn validate_digest_field(value: &str, field: &str) -> Result<(), FailureServiceError> {
    if value.len() != 64
        || value
            .bytes()
            .any(|byte| !byte.is_ascii_digit() && !(b'a'..=b'f').contains(&byte))
    {
        return Err(FailureServiceError::validation(
            field,
            "must be a lowercase SHA-256 digest",
        ));
    }
    Ok(())
}

fn validate_completed_result_evidence(
    conn: &Connection,
    branch_id: &BranchId,
    attempt_id: Option<&BranchAttemptId>,
    result_snapshot_id: &str,
) -> Result<(), FailureServiceError> {
    let result = conn
        .query_row(
            r#"
            SELECT attempt.id, attempt.status
            FROM branch_attempts attempt
            JOIN branch_execution_snapshots snapshot
              ON snapshot.attempt_id = attempt.id
             AND snapshot.branch_id = attempt.branch_id
            WHERE attempt.branch_id = ?1 AND snapshot.id = ?2
            "#,
            params![branch_id.as_str(), result_snapshot_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(db_error("validate_branch_result_evidence"))?;
    let Some((stored_attempt_id, status)) = result else {
        return Err(FailureServiceError::validation(
            "evidence.resultSnapshotId",
            "must identify a result snapshot owned by this branch",
        ));
    };
    if status != BranchAttemptStatus::Completed.as_str() {
        return Err(FailureServiceError::validation(
            "evidence.resultSnapshotId",
            "must belong to a completed branch attempt",
        ));
    }
    if attempt_id.is_some_and(|attempt_id| attempt_id.as_str() != stored_attempt_id) {
        return Err(FailureServiceError::validation(
            "evidence.attemptId",
            "must own the referenced result snapshot",
        ));
    }
    Ok(())
}

fn snapshot_has_span(
    conn: &Connection,
    snapshot_id: &str,
    span_id: &str,
) -> Result<bool, FailureServiceError> {
    let original: bool = conn
        .query_row(
            r#"
            SELECT EXISTS(
              SELECT 1 FROM failure_evidence_spans
              WHERE snapshot_id = ?1 AND span_id = ?2
            )
            "#,
            params![snapshot_id, span_id],
            |row| row.get(0),
        )
        .map_err(db_error("validate_original_evidence_span"))?;
    if original {
        return Ok(true);
    }
    let snapshot = read_execution_snapshot(conn, snapshot_id)?;
    Ok(snapshot.is_some_and(|snapshot| {
        snapshot
            .canonical
            .get("spans")
            .and_then(Value::as_array)
            .is_some_and(|spans| {
                spans
                    .iter()
                    .any(|span| span.get("spanId").and_then(Value::as_str) == Some(span_id))
            })
    }))
}

fn validate_finding_evidence(
    conn: &Connection,
    branch: &Branch,
    evidence: &BranchFindingEvidence,
) -> Result<(), FailureServiceError> {
    if evidence.schema_version != 1 {
        return Err(FailureServiceError::validation(
            "evidence.schemaVersion",
            "must be 1",
        ));
    }
    validate_digest_field(&evidence.comparison_digest, "evidence.comparisonDigest")?;
    validate_completed_result_evidence(conn, &branch.id, None, &evidence.result_snapshot_id)?;
    let original_snapshot_id: String = conn
        .query_row(
            "SELECT id FROM failure_evidence_snapshots WHERE failure_id = ?1",
            params![branch.failure_id.as_str()],
            |row| row.get(0),
        )
        .map_err(db_error("read_finding_original_snapshot"))?;
    if evidence.baseline_snapshot_id != branch.baseline_snapshot_id
        && evidence.baseline_snapshot_id != original_snapshot_id
    {
        return Err(FailureServiceError::validation(
            "evidence.baselineSnapshotId",
            "must identify this branch's parent or original baseline",
        ));
    }
    if let Some(assessment_id) = evidence.assessment_id.as_ref() {
        let assessment_branch: Option<String> = conn
            .query_row(
                "SELECT branch_id FROM branch_assessments WHERE id = ?1",
                params![assessment_id.as_str()],
                |row| row.get(0),
            )
            .optional()
            .map_err(db_error("validate_finding_assessment"))?;
        if assessment_branch.as_deref() != Some(branch.id.as_str()) {
            return Err(FailureServiceError::validation(
                "evidence.assessmentId",
                "must identify an assessment owned by this branch",
            ));
        }
    }
    if let Some(boundary_rule_id) = evidence.boundary_rule_id.as_ref() {
        let owned: bool = conn
            .query_row(
                r#"
                SELECT EXISTS(
                  SELECT 1 FROM branch_boundary_rules
                  WHERE id = ?1 AND branch_id = ?2
                )
                "#,
                params![boundary_rule_id, branch.id.as_str()],
                |row| row.get(0),
            )
            .map_err(db_error("validate_finding_boundary"))?;
        if !owned {
            return Err(FailureServiceError::validation(
                "evidence.boundaryRuleId",
                "must identify a boundary owned by this branch",
            ));
        }
    }
    if let Some(span_id) = evidence.baseline_span_id.as_ref() {
        if !snapshot_has_span(conn, &evidence.baseline_snapshot_id, span_id)? {
            return Err(FailureServiceError::validation(
                "evidence.baselineSpanId",
                "must identify a span in the referenced baseline",
            ));
        }
    }
    if let Some(span_id) = evidence.result_span_id.as_ref() {
        if !snapshot_has_span(conn, &evidence.result_snapshot_id, span_id)? {
            return Err(FailureServiceError::validation(
                "evidence.resultSpanId",
                "must identify a span in the referenced result",
            ));
        }
    }
    Ok(())
}

fn read_decision(
    conn: &Connection,
    occurrence_id: &OccurrenceId,
) -> Result<Option<BranchDecision>, FailureServiceError> {
    conn.query_row(
        r#"
        SELECT id, kind, provenance, payload_json, payload_digest,
               actor_kind, actor_label, created_at
        FROM branch_decisions
        WHERE occurrence_id = ?1
        "#,
        params![occurrence_id.as_str()],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, String>(7)?,
            ))
        },
    )
    .optional()
    .map_err(db_error("read_branch_decision"))?
    .map(
        |(
            id,
            kind,
            provenance,
            payload_json,
            payload_digest,
            actor_kind,
            actor_label,
            created_at,
        )| {
            Ok(BranchDecision {
                id: DecisionId::parse(id)?,
                occurrence_id: occurrence_id.clone(),
                kind: DecisionKind::from_stored(&kind)?,
                provenance: provenance
                    .as_deref()
                    .map(Provenance::from_stored)
                    .transpose()?,
                payload: decode_json(payload_json, "branch_decision", occurrence_id.as_str())?,
                payload_digest,
                actor: actor_from_stored(&actor_kind, actor_label)?,
                created_at,
            })
        },
    )
    .transpose()
}

#[derive(Debug)]
pub(super) struct CapturedTracePayload {
    pub(super) sha256: String,
    pub(super) kind: Option<String>,
    pub(super) service_name: Option<String>,
    pub(super) agent_name: Option<String>,
    pub(super) bytes: i64,
    pub(super) original_bytes: Option<i64>,
    pub(super) truncated: bool,
}

pub(super) fn capture_trace_evidence(
    conn: &Connection,
    blobs: &BlobStore,
    trace_id: &str,
    attempt_id: &str,
) -> Result<(Value, Vec<CapturedTracePayload>), FailureServiceError> {
    let trace = conn
        .query_row(
            r#"
            SELECT service_name, started_at_ns, ended_at_ns, span_count,
                   manual_failed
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
        .map_err(db_error("read_branch_result_trace"))?
        .ok_or_else(|| {
            FailureServiceError::result_snapshot_failed(attempt_id, "result trace does not exist")
        })?;

    let mut span_statement = conn
        .prepare(
            r#"
            SELECT span_id, parent_span_id, name, kind, debrix_kind, status_code,
                   status_message, start_time_unix_nano, end_time_unix_nano,
                   service_name
            FROM spans
            WHERE trace_id = ?1
            ORDER BY start_time_unix_nano, span_id
            "#,
        )
        .map_err(db_error("read_branch_result_spans"))?;
    let span_rows = span_statement
        .query_map(params![trace_id], |row| {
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
        .map_err(db_error("read_branch_result_spans"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error("read_branch_result_spans"))?;
    drop(span_statement);
    if span_rows.is_empty() {
        return Err(FailureServiceError::result_snapshot_failed(
            attempt_id,
            "result trace has no captured spans",
        ));
    }

    let mut spans = Vec::with_capacity(span_rows.len());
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
    ) in span_rows
    {
        let mut attribute_statement = conn
            .prepare("SELECT key, value FROM attributes WHERE span_id = ?1 ORDER BY id")
            .map_err(db_error("read_branch_result_attributes"))?;
        let attributes = attribute_statement
            .query_map(params![span_id], |row| {
                Ok(serde_json::json!({
                    "key": row.get::<_, String>(0)?,
                    "value": row.get::<_, String>(1)?,
                }))
            })
            .map_err(db_error("read_branch_result_attributes"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error("read_branch_result_attributes"))?;
        drop(attribute_statement);
        let mut event_statement = conn
            .prepare(
                r#"
                SELECT name, time_unix_nano, attributes_json
                FROM events WHERE span_id = ?1 ORDER BY id
                "#,
            )
            .map_err(db_error("read_branch_result_events"))?;
        let event_rows = event_statement
            .query_map(params![span_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, Option<String>>(2)?,
                ))
            })
            .map_err(db_error("read_branch_result_events"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error("read_branch_result_events"))?;
        drop(event_statement);
        let events = event_rows
            .into_iter()
            .map(|(name, time_unix_nano, attributes_json)| {
                let attributes = attributes_json
                    .map(|raw| decode_json(raw, "branch_result_event", &span_id))
                    .transpose()?;
                Ok(serde_json::json!({
                    "name": name,
                    "timeUnixNano": time_unix_nano,
                    "attributes": attributes,
                }))
            })
            .collect::<Result<Vec<Value>, FailureServiceError>>()?;
        spans.push(serde_json::json!({
            "spanId": span_id,
            "parentSpanId": parent_span_id,
            "name": name,
            "kind": kind,
            "debrixKind": debrix_kind,
            "statusCode": status_code,
            "statusMessage": status_message,
            "startTimeUnixNano": start_time_unix_nano,
            "endTimeUnixNano": end_time_unix_nano,
            "serviceName": service_name,
            "attributes": attributes,
            "events": events,
        }));
    }

    let mut payload_statement = conn
        .prepare(
            r#"
            SELECT payload.sha256, reference.kind, reference.service_name,
                   reference.agent_name, payload.bytes, payload.original_bytes,
                   payload.truncated
            FROM payload_refs reference
            JOIN payloads payload ON payload.sha256 = reference.sha256
            WHERE reference.trace_id = ?1
            ORDER BY payload.sha256
            "#,
        )
        .map_err(db_error("read_branch_result_payloads"))?;
    let payloads = payload_statement
        .query_map(params![trace_id], |row| {
            Ok(CapturedTracePayload {
                sha256: row.get(0)?,
                kind: row.get(1)?,
                service_name: row.get(2)?,
                agent_name: row.get(3)?,
                bytes: row.get(4)?,
                original_bytes: row.get(5)?,
                truncated: row.get::<_, i64>(6)? != 0,
            })
        })
        .map_err(db_error("read_branch_result_payloads"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error("read_branch_result_payloads"))?;
    drop(payload_statement);
    for payload in &payloads {
        let body = blobs.read_uncompressed(&payload.sha256).map_err(|_| {
            FailureServiceError::result_snapshot_failed(
                attempt_id,
                "a referenced result payload could not be read",
            )
        })?;
        if body.len() as i64 != payload.bytes {
            return Err(FailureServiceError::result_snapshot_failed(
                attempt_id,
                "a referenced result payload failed its size check",
            ));
        }
    }
    let payload_values = payloads
        .iter()
        .map(|payload| {
            serde_json::json!({
                "sha256": payload.sha256,
                "kind": payload.kind,
                "serviceName": payload.service_name,
                "agentName": payload.agent_name,
                "bytes": payload.bytes,
                "originalBytes": payload.original_bytes,
                "truncated": payload.truncated,
            })
        })
        .collect::<Vec<_>>();
    let canonical = serde_json::json!({
        "schema": BRANCH_SNAPSHOT_SCHEMA,
        "schemaVersion": BRANCH_SNAPSHOT_SCHEMA_VERSION,
        "trace": {
            "traceId": trace_id,
            "serviceName": trace.0,
            "startedAtNs": trace.1,
            "endedAtNs": trace.2,
            "reportedSpanCount": trace.3,
            "manualFailed": trace.4,
        },
        "spans": spans,
        "payloads": payload_values,
    });
    Ok((canonical, payloads))
}

fn read_execution_snapshot(
    conn: &Connection,
    snapshot_id: &str,
) -> Result<Option<BranchExecutionSnapshot>, FailureServiceError> {
    let row = conn
        .query_row(
            r#"
            SELECT failure_id, branch_id, attempt_id, source_trace_id,
                   schema_version, captured_at, canonical_json, digest_sha256,
                   span_count, payload_count
            FROM branch_execution_snapshots
            WHERE id = ?1
            "#,
            params![snapshot_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, String>(7)?,
                    row.get::<_, i64>(8)?,
                    row.get::<_, i64>(9)?,
                ))
            },
        )
        .optional()
        .map_err(db_error("read_branch_execution_snapshot"))?;
    let Some((
        failure_id,
        branch_id,
        attempt_id,
        source_trace_id,
        schema_version,
        captured_at,
        canonical_json,
        digest_sha256,
        span_count,
        payload_count,
    )) = row
    else {
        return Ok(None);
    };
    let canonical = decode_json(canonical_json, "branch_execution_snapshot", snapshot_id)?;
    let computed = digest_json(&canonical, "verify_branch_execution_snapshot")?;
    if computed != digest_sha256 {
        return Err(FailureServiceError::evidence_corrupt(
            "branch_execution_snapshot",
            snapshot_id,
            "stored snapshot digest does not match its canonical evidence",
        ));
    }
    let canonical_span_count = canonical
        .get("spans")
        .and_then(Value::as_array)
        .map(|values| values.len() as i64);
    let canonical_payload_count = canonical
        .get("payloads")
        .and_then(Value::as_array)
        .map(|values| values.len() as i64);
    let pinned_payloads = {
        let mut statement = conn
            .prepare(
                r#"
                SELECT sha256, kind, service_name, agent_name, bytes,
                       original_bytes, truncated
                FROM branch_execution_payload_pins
                WHERE snapshot_id = ?1
                ORDER BY sha256
                "#,
            )
            .map_err(db_error("validate_branch_execution_snapshot"))?;
        let rows = statement
            .query_map(params![snapshot_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, Option<i64>>(5)?,
                    row.get::<_, i64>(6)? != 0,
                ))
            })
            .map_err(db_error("validate_branch_execution_snapshot"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error("validate_branch_execution_snapshot"))?;
        rows
    };
    let canonical_payloads = canonical.get("payloads").and_then(Value::as_array);
    let pins_match_canonical = canonical_payloads.is_some_and(|values| {
        values.len() == pinned_payloads.len()
            && values.iter().zip(&pinned_payloads).all(
                |(
                    value,
                    (sha, kind, service_name, agent_name, bytes, original_bytes, truncated),
                )| {
                    value.get("sha256").and_then(Value::as_str) == Some(sha.as_str())
                        && value.get("kind").and_then(Value::as_str) == kind.as_deref()
                        && value.get("serviceName").and_then(Value::as_str)
                            == service_name.as_deref()
                        && value.get("agentName").and_then(Value::as_str) == agent_name.as_deref()
                        && value.get("bytes").and_then(Value::as_i64) == Some(*bytes)
                        && value.get("originalBytes").and_then(Value::as_i64) == *original_bytes
                        && value.get("truncated").and_then(Value::as_bool) == Some(*truncated)
                },
            )
    });
    if schema_version != BRANCH_SNAPSHOT_SCHEMA_VERSION
        || canonical.get("schema").and_then(Value::as_str) != Some(BRANCH_SNAPSHOT_SCHEMA)
        || canonical_span_count != Some(span_count)
        || canonical_payload_count != Some(payload_count)
        || pinned_payloads.len() as i64 != payload_count
        || !pins_match_canonical
    {
        return Err(FailureServiceError::evidence_corrupt(
            "branch_execution_snapshot",
            snapshot_id,
            "stored snapshot counts, pins, or schema are inconsistent",
        ));
    }
    Ok(Some(BranchExecutionSnapshot {
        id: snapshot_id.to_owned(),
        failure_id: FailureId::parse(failure_id)?,
        branch_id: BranchId::parse(branch_id)?,
        attempt_id: BranchAttemptId::parse(attempt_id)?,
        source_trace_id,
        schema_version,
        captured_at,
        canonical,
        digest_sha256,
        span_count,
        payload_count,
    }))
}

struct ExperimentSessionCreate {
    id: ExperimentSessionId,
    expected_effect: String,
}

impl Db {
    pub fn create_branch_record(
        &self,
        input: CreateBranchInput,
        actor: MutationActor,
    ) -> Result<Branch, FailureServiceError> {
        self.create_branch_record_internal(input, actor, None)
    }

    pub fn create_experiment_session_record(
        &self,
        input: CreateBranchInput,
        session_id: ExperimentSessionId,
        expected_effect: String,
        actor: MutationActor,
    ) -> Result<ExperimentSession, FailureServiceError> {
        let expected_effect = normalize_required(&expected_effect, 50_000, "expectedEffect")?;
        let failure_id = input.failure_id.clone();
        self.create_branch_record_internal(
            input,
            actor,
            Some(ExperimentSessionCreate {
                id: session_id.clone(),
                expected_effect,
            }),
        )?;
        self.read_experiment_session(GetExperimentSessionInput {
            failure_id,
            session_id,
        })?
        .ok_or_else(|| FailureServiceError::internal("read_created_experiment_session", false))
    }

    fn create_branch_record_internal(
        &self,
        mut input: CreateBranchInput,
        actor: MutationActor,
        session: Option<ExperimentSessionCreate>,
    ) -> Result<Branch, FailureServiceError> {
        let actor = actor.validate()?;
        let analytics_session_id = session.as_ref().map(|value| value.id.as_str().to_string());
        input.title = normalize_required(&input.title, 200, "title")?;
        input.hypothesis = normalize_required(&input.hypothesis, 50_000, "hypothesis")?;
        input.change_summary = normalize_optional(input.change_summary, 50_000, "changeSummary")?;
        if input.constants.is_null() {
            input.constants = serde_json::json!({});
        }
        if !input.constants.is_object() {
            return Err(FailureServiceError::validation(
                "constants",
                "must be a JSON object",
            ));
        }
        let rules =
            validate_boundary_rules(std::mem::take(&mut input.boundary_rules), session.is_some())?;

        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_create_branch"))?;

        let (parent_branch_id, depth, baseline_kind, snapshot_id, digest) = if let Some(parent_id) =
            input.parent_branch_id.as_ref()
        {
            let parent = tx
                .query_row(
                    "SELECT failure_id, depth FROM failure_branches WHERE id = ?1",
                    params![parent_id.as_str()],
                    |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
                )
                .optional()
                .map_err(db_error("read_branch_parent"))?
                .ok_or_else(|| {
                    FailureServiceError::invalid_parent(
                        Some(parent_id.as_str()),
                        "parent branch does not exist",
                    )
                })?;
            if parent.0 != input.failure_id.as_str() {
                return Err(FailureServiceError::invalid_parent(
                    Some(parent_id.as_str()),
                    "parent branch belongs to another Failure",
                ));
            }
            let snapshot = tx
                .query_row(
                    r#"
                        SELECT snapshot.id, snapshot.digest_sha256
                        FROM branch_attempts attempt
                        JOIN branch_execution_snapshots snapshot
                          ON snapshot.attempt_id = attempt.id
                         AND snapshot.id = attempt.result_snapshot_id
                         AND snapshot.digest_sha256 = attempt.result_snapshot_digest
                        WHERE attempt.branch_id = ?1
                          AND attempt.status = 'completed'
                          AND snapshot.branch_id = ?1
                          AND snapshot.failure_id = ?2
                        ORDER BY attempt.attempt_number DESC
                        LIMIT 1
                        "#,
                    params![parent_id.as_str(), input.failure_id.as_str()],
                    |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
                )
                .optional()
                .map_err(db_error("read_parent_branch_snapshot"))?
                .ok_or_else(|| FailureServiceError::parent_not_complete(parent_id.as_str()))?;
            let parent_snapshot = read_execution_snapshot(&tx, &snapshot.0)?
                .ok_or_else(|| FailureServiceError::parent_not_complete(parent_id.as_str()))?;
            if parent_snapshot.failure_id != input.failure_id
                || parent_snapshot.branch_id != *parent_id
                || parent_snapshot.digest_sha256 != snapshot.1
            {
                return Err(FailureServiceError::invalid_parent(
                    Some(parent_id.as_str()),
                    "parent result snapshot failed its integrity check",
                ));
            }
            (
                Some(parent_id.clone()),
                parent.1 + 1,
                BaselineKind::BranchResult,
                parent_snapshot.id,
                parent_snapshot.digest_sha256,
            )
        } else {
            let snapshot = tx
                .query_row(
                    r#"
                        SELECT id, digest_sha256
                        FROM failure_evidence_snapshots
                        WHERE failure_id = ?1
                        "#,
                    params![input.failure_id.as_str()],
                    |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
                )
                .optional()
                .map_err(db_error("read_branch_original_snapshot"))?
                .ok_or_else(|| FailureServiceError::failure_not_found(&input.failure_id, None))?;
            (None, 1, BaselineKind::Original, snapshot.0, snapshot.1)
        };

        let existing_ids = if session.is_none() {
            let mut statement = tx
                .prepare(
                    r#"
                    SELECT id
                    FROM failure_branches
                    WHERE failure_id = ?1
                      AND (
                        parent_branch_id = ?2
                        OR (parent_branch_id IS NULL AND ?2 IS NULL)
                      )
                    ORDER BY created_at, id
                    "#,
                )
                .map_err(db_error("find_duplicate_branch"))?;
            let ids = statement
                .query_map(
                    params![
                        input.failure_id.as_str(),
                        input.parent_branch_id.as_ref().map(BranchId::as_str),
                    ],
                    |row| row.get::<_, String>(0),
                )
                .map_err(db_error("find_duplicate_branch"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(db_error("find_duplicate_branch"))?;
            ids
        } else {
            Vec::new()
        };
        for existing_id in existing_ids {
            let existing_id = BranchId::parse(existing_id)?;
            let existing = read_branch(&tx, &existing_id)?
                .ok_or_else(|| FailureServiceError::internal("read_duplicate_branch", false))?;
            if branch_matches_create(
                &existing,
                &input,
                baseline_kind,
                &snapshot_id,
                &digest,
                &rules,
            ) {
                return Ok(existing);
            }
        }

        let now = now_rfc3339_millis();
        let branch_id = BranchId::parse(generate_prefixed_id("branch"))?;
        tx.execute(
            r#"
            INSERT INTO failure_branches (
              id, failure_id, parent_branch_id, depth, baseline_kind,
              baseline_snapshot_id, baseline_digest, title, hypothesis,
              change_summary, constants_json, version, created_at, updated_at
            ) VALUES (
              ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 1, ?12, ?12
            )
            "#,
            params![
                branch_id.as_str(),
                input.failure_id.as_str(),
                parent_branch_id.as_ref().map(BranchId::as_str),
                depth,
                baseline_kind.as_str(),
                snapshot_id,
                digest,
                input.title,
                input.hypothesis,
                input.change_summary,
                canonical_json(&input.constants, "serialize_branch_constants")?,
                now,
            ],
        )
        .map_err(db_error("insert_branch"))?;

        for (ordinal, rule) in rules.into_iter().enumerate() {
            let rule_id = generate_prefixed_id("boundary_rule");
            let recorded_digest = digest_json(&rule.recorded_value, "digest_boundary_value")?;
            tx.execute(
                r#"
                INSERT INTO branch_boundary_rules (
                  id, branch_id, ordinal, role, boundary_kind, operation_kind,
                  operation_name, operation_server, agent_scope, sequence_index,
                  baseline_span_id, baseline_event_id, recorded_value_json,
                  descriptor_json, recorded_digest, created_at
                ) VALUES (
                  ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10,
                  ?11, ?12, ?13, ?14, ?15, ?16
                )
                "#,
                params![
                    rule_id,
                    branch_id.as_str(),
                    ordinal as i64,
                    rule.role.as_str(),
                    rule.boundary_kind.as_str(),
                    rule.operation_kind.as_str(),
                    rule.operation_name,
                    rule.operation_server,
                    rule.agent_scope,
                    rule.sequence_index,
                    rule.baseline_span_id,
                    rule.baseline_event_id,
                    canonical_json(&rule.recorded_value, "serialize_boundary_value")?,
                    canonical_json(&rule.descriptor, "serialize_boundary_descriptor")?,
                    recorded_digest,
                    now,
                ],
            )
            .map_err(db_error("insert_branch_boundary_rule"))?;
        }

        if let Some(session) = session {
            tx.execute(
                r#"
                INSERT INTO failure_experiment_sessions (
                  id, failure_id, branch_id, expected_effect, status,
                  version, created_at, updated_at
                ) VALUES (?1, ?2, ?3, ?4, 'draft', 1, ?5, ?5)
                "#,
                params![
                    session.id.as_str(),
                    input.failure_id.as_str(),
                    branch_id.as_str(),
                    session.expected_effect,
                    now,
                ],
            )
            .map_err(db_error("insert_experiment_session"))?;
        }

        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, input.failure_id.as_str()],
        )
        .map_err(db_error("touch_branch_failure"))?;
        let branch = read_branch(&tx, &branch_id)?
            .ok_or_else(|| FailureServiceError::internal("read_created_branch", false))?;
        let after = serde_json::to_value(&branch)
            .map_err(|_| FailureServiceError::internal("serialize_branch", false))?;
        append_activity(
            &tx,
            &input.failure_id,
            ActivityAppend {
                event_kind: "branch_created",
                subject_type: "branch",
                subject_id: branch_id.as_str(),
                before: None,
                after: Some(&after),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        if let Some(session_id) = analytics_session_id {
            let mut analytics_event = super::analytics::AnalyticsEvent::new(
                super::analytics::AnalyticsEventName::ExperimentCreated,
                session_id,
            );
            analytics_event.failure_id = Some(input.failure_id.as_str().to_string());
            analytics_event.actor_channel = Some(match actor.kind {
                ActorKind::DesktopUser => "desktop",
                ActorKind::IdeAgent => "mcp",
                ActorKind::System => "system",
            });
            self.enqueue_analytics_tx(&tx, &analytics_event)
                .map_err(db_error("enqueue_experiment_created_analytics"))?;
        }
        tx.commit().map_err(db_error("commit_create_branch"))?;
        Ok(branch)
    }

    pub fn read_branch_graph(
        &self,
        failure_id: &FailureId,
    ) -> Result<BranchGraph, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        let original = conn
            .query_row(
                "SELECT id, digest_sha256 FROM failure_evidence_snapshots WHERE failure_id = ?1",
                params![failure_id.as_str()],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()
            .map_err(db_error("read_branch_graph_root"))?
            .ok_or_else(|| FailureServiceError::failure_not_found(failure_id, None))?;
        let mut statement = conn
            .prepare(
                r#"
                SELECT id
                FROM failure_branches AS branch
                WHERE branch.failure_id = ?1
                  AND NOT EXISTS (
                    SELECT 1
                    FROM failure_experiment_sessions AS session
                    WHERE session.branch_id = branch.id
                      AND session.status != 'promoted'
                  )
                ORDER BY branch.depth, branch.created_at, branch.id
                "#,
            )
            .map_err(db_error("list_branch_graph"))?;
        let ids = statement
            .query_map(params![failure_id.as_str()], |row| row.get::<_, String>(0))
            .map_err(db_error("list_branch_graph"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error("list_branch_graph"))?;
        drop(statement);

        let mut diagnostics = read_graph_diagnostics(&conn, failure_id)?;
        let mut nodes = Vec::with_capacity(ids.len());
        for id in ids {
            let branch_id = BranchId::parse(id)?;
            let branch = read_branch(&conn, &branch_id)?
                .ok_or_else(|| FailureServiceError::branch_not_found(branch_id.as_str()))?;
            let latest_selected = read_latest_selected_occurrence(&conn, &branch_id)?;
            nodes.push(BranchGraphNode {
                compare_to_parent_snapshot_id: branch.baseline_snapshot_id.clone(),
                compare_to_original_snapshot_id: original.0.clone(),
                latest_attempt: read_latest_attempt(&conn, &branch_id)?,
                latest_provenance: latest_selected
                    .as_ref()
                    .and_then(|value| value.1.as_ref())
                    .and_then(|decision| decision.provenance),
                latest_occurrence_state: latest_selected.map(|value| value.0.state),
                latest_assessment: diagnostics.latest_assessments.remove(branch_id.as_str()),
                finding_count: diagnostics
                    .finding_counts
                    .get(branch_id.as_str())
                    .copied()
                    .unwrap_or_default(),
                branch,
            });
        }
        Ok(BranchGraph {
            failure_id: failure_id.clone(),
            original_snapshot_id: original.0,
            original_snapshot_digest: original.1,
            nodes,
        })
    }

    pub fn read_branch_by_id(
        &self,
        branch_id: &BranchId,
    ) -> Result<Option<Branch>, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        read_branch(&conn, branch_id)
    }

    pub fn read_experiment_session(
        &self,
        input: GetExperimentSessionInput,
    ) -> Result<Option<ExperimentSession>, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        read_experiment_session_row(&conn, &input.session_id, Some(&input.failure_id))
    }

    pub fn read_experiment_session_by_id(
        &self,
        session_id: &ExperimentSessionId,
    ) -> Result<Option<ExperimentSession>, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        read_experiment_session_row(&conn, session_id, None)
    }

    pub fn list_experiment_sessions(
        &self,
        failure_id: &FailureId,
    ) -> Result<ExperimentSessionList, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        let failure_exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM failures WHERE id = ?1)",
                params![failure_id.as_str()],
                |row| row.get(0),
            )
            .map_err(db_error("read_experiment_failure"))?;
        if !failure_exists {
            return Err(FailureServiceError::failure_not_found(failure_id, None));
        }
        let ids = {
            let mut statement = conn
                .prepare(
                    r#"
                    SELECT id
                    FROM failure_experiment_sessions
                    WHERE failure_id = ?1
                    ORDER BY updated_at DESC, id DESC
                    "#,
                )
                .map_err(db_error("list_experiment_sessions"))?;
            let ids = statement
                .query_map(params![failure_id.as_str()], |row| row.get::<_, String>(0))
                .map_err(db_error("list_experiment_sessions"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(db_error("list_experiment_sessions"))?;
            ids
        };
        let sessions = ids
            .into_iter()
            .map(ExperimentSessionId::parse)
            .map(|session_id| {
                let session_id = session_id?;
                read_experiment_session_row(&conn, &session_id, Some(failure_id))?.ok_or_else(
                    || FailureServiceError::internal("read_listed_experiment_session", false),
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(ExperimentSessionList {
            failure_id: failure_id.clone(),
            sessions,
        })
    }

    pub fn promote_experiment_session_record(
        &self,
        mut input: PromoteExperimentSessionInput,
        actor: MutationActor,
    ) -> Result<PromoteExperimentSessionResult, FailureServiceError> {
        if input.expected_version < 1 {
            return Err(FailureServiceError::validation(
                "expectedVersion",
                "must be at least 1",
            ));
        }
        input.title = normalize_optional(input.title, 200, "title")?;
        let actor = actor.validate()?;
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_promote_experiment_session"))?;
        let before =
            read_experiment_session_row(&tx, &input.session_id, None)?.ok_or_else(|| {
                FailureServiceError::validation(
                    "sessionId",
                    "does not identify an experiment session",
                )
            })?;
        if before.status == ExperimentSessionStatus::Promoted {
            return Ok(PromoteExperimentSessionResult {
                branch: before.branch.clone(),
                session: before,
            });
        }
        if before.status != ExperimentSessionStatus::Completed {
            return Err(FailureServiceError::validation(
                "sessionId",
                "must identify a completed experiment session",
            ));
        }
        if before.version != input.expected_version {
            return Err(FailureServiceError::version_conflict(
                "experiment_session",
                input.session_id.as_str(),
                input.expected_version,
                before.version,
            ));
        }
        if before.edited_breakpoint_count == 0 {
            return Err(FailureServiceError::validation(
                "sessionId",
                "must contain at least one edited breakpoint before a branch can be created",
            ));
        }
        let intervention_mode = if before.edited_breakpoint_count == 1 {
            BranchInterventionMode::Controlled
        } else {
            BranchInterventionMode::Compound
        };
        let changed = before
            .interventions
            .iter()
            .filter(|intervention| intervention.changed)
            .map(|intervention| {
                format!(
                    "{} {}",
                    intervention.operation_name,
                    intervention.boundary_kind.as_str().replace('_', " ")
                )
            })
            .collect::<Vec<_>>();
        let change_summary = if intervention_mode == BranchInterventionMode::Controlled {
            format!("Changed {}", changed.join(", "))
        } else {
            format!(
                "Combined result from {} ordered interventions: {}",
                changed.len(),
                changed.join(", ")
            )
        };
        let title = input.title.unwrap_or_else(|| before.branch.title.clone());
        let now = now_rfc3339_millis();
        tx.execute(
            r#"
            UPDATE failure_branches
            SET title = ?1, change_summary = ?2, intervention_mode = ?3,
                intervention_count = ?4, skipped_boundary_count = ?5,
                version = version + 1, updated_at = ?6
            WHERE id = ?7
            "#,
            params![
                title,
                change_summary,
                intervention_mode.as_str(),
                before.edited_breakpoint_count,
                before.skipped_boundary_rule_ids.len() as i64,
                now,
                before.branch.id.as_str(),
            ],
        )
        .map_err(db_error("promote_experiment_branch"))?;
        let changed = tx
            .execute(
                r#"
                UPDATE failure_experiment_sessions
                SET status = 'promoted', version = version + 1,
                    promoted_at = ?1, updated_at = ?1
                WHERE id = ?2 AND status = 'draft' AND version = ?3
                "#,
                params![now, input.session_id.as_str(), input.expected_version],
            )
            .map_err(db_error("promote_experiment_session"))?;
        if changed != 1 {
            return Err(FailureServiceError::version_conflict(
                "experiment_session",
                input.session_id.as_str(),
                input.expected_version,
                before.version,
            ));
        }
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, before.failure_id.as_str()],
        )
        .map_err(db_error("touch_promoted_experiment_failure"))?;
        let branch = read_branch(&tx, &before.branch.id)?
            .ok_or_else(|| FailureServiceError::internal("read_promoted_branch", false))?;
        let before_json = serde_json::to_value(&before.branch)
            .map_err(|_| FailureServiceError::internal("serialize_branch", false))?;
        let after_json = serde_json::to_value(&branch)
            .map_err(|_| FailureServiceError::internal("serialize_branch", false))?;
        append_activity(
            &tx,
            &before.failure_id,
            ActivityAppend {
                event_kind: "branch_updated",
                subject_type: "branch",
                subject_id: branch.id.as_str(),
                before: Some(&before_json),
                after: Some(&after_json),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        tx.commit()
            .map_err(db_error("commit_promote_experiment_session"))?;
        drop(conn);
        let session = self
            .read_experiment_session(GetExperimentSessionInput {
                failure_id: before.failure_id,
                session_id: input.session_id,
            })?
            .ok_or_else(|| FailureServiceError::internal("read_promoted_session", false))?;
        Ok(PromoteExperimentSessionResult { session, branch })
    }

    pub fn discard_experiment_session_record(
        &self,
        input: DiscardExperimentSessionInput,
        actor: MutationActor,
    ) -> Result<ExperimentSession, FailureServiceError> {
        if input.expected_version < 1 {
            return Err(FailureServiceError::validation(
                "expectedVersion",
                "must be at least 1",
            ));
        }
        let _actor = actor.validate()?;
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_discard_experiment_session"))?;
        let before =
            read_experiment_session_row(&tx, &input.session_id, None)?.ok_or_else(|| {
                FailureServiceError::validation(
                    "sessionId",
                    "does not identify an experiment session",
                )
            })?;
        if before.status == ExperimentSessionStatus::Discarded {
            return Ok(before);
        }
        if before.status == ExperimentSessionStatus::Promoted {
            return Err(FailureServiceError::validation(
                "sessionId",
                "a promoted experiment session cannot be discarded",
            ));
        }
        if matches!(
            before.status,
            ExperimentSessionStatus::Armed
                | ExperimentSessionStatus::Replaying
                | ExperimentSessionStatus::Paused
                | ExperimentSessionStatus::RunningLive
        ) {
            return Err(FailureServiceError::validation(
                "sessionId",
                "cancel the active experiment run before discarding it",
            ));
        }
        if before.version != input.expected_version {
            return Err(FailureServiceError::version_conflict(
                "experiment_session",
                input.session_id.as_str(),
                input.expected_version,
                before.version,
            ));
        }
        let now = now_rfc3339_millis();
        let changed = tx
            .execute(
                r#"
                UPDATE failure_experiment_sessions
                SET status = 'discarded', version = version + 1,
                    discarded_at = ?1, updated_at = ?1
                WHERE id = ?2 AND status = 'draft' AND version = ?3
                "#,
                params![now, input.session_id.as_str(), input.expected_version],
            )
            .map_err(db_error("discard_experiment_session"))?;
        if changed != 1 {
            return Err(FailureServiceError::version_conflict(
                "experiment_session",
                input.session_id.as_str(),
                input.expected_version,
                before.version,
            ));
        }
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, before.failure_id.as_str()],
        )
        .map_err(db_error("touch_discarded_experiment_failure"))?;
        tx.commit()
            .map_err(db_error("commit_discard_experiment_session"))?;
        drop(conn);
        self.read_experiment_session(GetExperimentSessionInput {
            failure_id: before.failure_id,
            session_id: input.session_id,
        })?
        .ok_or_else(|| FailureServiceError::internal("read_discarded_session", false))
    }

    pub fn read_branch_finding_by_id(
        &self,
        finding_id: &BranchFindingId,
    ) -> Result<Option<BranchFinding>, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        read_finding(&conn, finding_id)
    }

    pub fn read_branch_workspace_node(
        &self,
        input: GetBranchWorkspaceNodeInput,
    ) -> Result<BranchWorkspaceNode, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        let branch = read_branch(&conn, &input.branch_id)?
            .filter(|branch| branch.failure_id == input.failure_id)
            .ok_or_else(|| FailureServiceError::branch_not_found(input.branch_id.as_str()))?;
        let attempts = read_branch_attempt_records(&conn, &input.branch_id)?;
        let assessments = read_assessments(&conn, &input.branch_id)?;
        let findings = read_findings(&conn, &input.branch_id)?;
        Ok(BranchWorkspaceNode {
            branch,
            attempts,
            assessments,
            findings,
        })
    }

    pub fn record_branch_assessment(
        &self,
        mut input: RecordBranchAssessmentInput,
        actor: MutationActor,
    ) -> Result<BranchAssessment, FailureServiceError> {
        let actor = actor.validate()?;
        input.label = normalize_required(&input.label, 200, "label")?;
        if input.evidence.schema_version != 1 {
            return Err(FailureServiceError::validation(
                "evidence.schemaVersion",
                "must be 1",
            ));
        }
        input.evidence.result_snapshot_id = normalize_required(
            &input.evidence.result_snapshot_id,
            200,
            "evidence.resultSnapshotId",
        )?;
        validate_digest_field(
            &input.evidence.comparison_digest,
            "evidence.comparisonDigest",
        )?;
        match (input.source, input.evidence.external_validator.as_mut()) {
            (DiagnosticAssessmentSource::Human, None) => {}
            (DiagnosticAssessmentSource::Human, Some(_)) => {
                return Err(FailureServiceError::validation(
                    "evidence.externalValidator",
                    "must be omitted for a human assessment",
                ))
            }
            (DiagnosticAssessmentSource::ExternalValidator, None) => {
                return Err(FailureServiceError::validation(
                    "evidence.externalValidator",
                    "is required for an external validator assessment",
                ))
            }
            (DiagnosticAssessmentSource::ExternalValidator, Some(validator)) => {
                validator.name =
                    normalize_required(&validator.name, 200, "evidence.externalValidator.name")?;
                validator.record_id = normalize_required(
                    &validator.record_id,
                    500,
                    "evidence.externalValidator.recordId",
                )?;
                validator.reference = normalize_optional(
                    validator.reference.take(),
                    2_000,
                    "evidence.externalValidator.reference",
                )?;
            }
        }
        let evidence_value = serde_json::to_value(&input.evidence)
            .map_err(|_| FailureServiceError::internal("serialize_branch_assessment", false))?;
        let evidence_json = canonical_json(&evidence_value, "serialize_branch_assessment")?;
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_record_branch_assessment"))?;
        let branch = read_branch(&tx, &input.branch_id)?
            .ok_or_else(|| FailureServiceError::branch_not_found(input.branch_id.as_str()))?;
        validate_completed_result_evidence(
            &tx,
            &input.branch_id,
            Some(&input.evidence.attempt_id),
            &input.evidence.result_snapshot_id,
        )?;
        let duplicate_id: Option<String> = tx
            .query_row(
                r#"
                SELECT id
                FROM branch_assessments
                WHERE branch_id = ?1 AND value = ?2 AND source = ?3
                  AND label = ?4 AND evidence_json = ?5
                  AND actor_kind = ?6 AND actor_label = ?7
                ORDER BY created_at DESC, id DESC
                LIMIT 1
                "#,
                params![
                    input.branch_id.as_str(),
                    input.value.as_str(),
                    input.source.as_str(),
                    input.label,
                    evidence_json,
                    actor.kind.as_str(),
                    actor.label,
                ],
                |row| row.get(0),
            )
            .optional()
            .map_err(db_error("deduplicate_branch_assessment"))?;
        if let Some(duplicate_id) = duplicate_id {
            return read_assessment(&tx, &BranchAssessmentId::parse(duplicate_id)?)?.ok_or_else(
                || FailureServiceError::internal("read_duplicate_branch_assessment", false),
            );
        }
        let assessment_id = BranchAssessmentId::parse(generate_prefixed_id("branch_assessment"))?;
        let now = now_rfc3339_millis();
        tx.execute(
            r#"
            INSERT INTO branch_assessments (
              id, branch_id, value, source, label, evidence_json,
              actor_kind, actor_label, created_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
            "#,
            params![
                assessment_id.as_str(),
                input.branch_id.as_str(),
                input.value.as_str(),
                input.source.as_str(),
                input.label,
                evidence_json,
                actor.kind.as_str(),
                actor.label,
                now,
            ],
        )
        .map_err(db_error("insert_branch_assessment"))?;
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, branch.failure_id.as_str()],
        )
        .map_err(db_error("touch_branch_assessment"))?;
        let assessment = read_assessment(&tx, &assessment_id)?.ok_or_else(|| {
            FailureServiceError::internal("read_created_branch_assessment", false)
        })?;
        let after = serde_json::to_value(&assessment)
            .map_err(|_| FailureServiceError::internal("serialize_branch_assessment", false))?;
        append_activity(
            &tx,
            &branch.failure_id,
            ActivityAppend {
                event_kind: "branch_assessment_recorded",
                subject_type: "branch_assessment",
                subject_id: assessment_id.as_str(),
                before: None,
                after: Some(&after),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        tx.commit()
            .map_err(db_error("commit_record_branch_assessment"))?;
        Ok(assessment)
    }

    pub fn create_branch_finding(
        &self,
        mut input: CreateBranchFindingInput,
        actor: MutationActor,
    ) -> Result<BranchFinding, FailureServiceError> {
        let actor = actor.validate()?;
        input.body = normalize_required(&input.body, 50_000, "body")?;
        validate_digest_field(
            &input.evidence.comparison_digest,
            "evidence.comparisonDigest",
        )?;
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_create_branch_finding"))?;
        let branch = read_branch(&tx, &input.branch_id)?
            .ok_or_else(|| FailureServiceError::branch_not_found(input.branch_id.as_str()))?;
        validate_finding_evidence(&tx, &branch, &input.evidence)?;
        let evidence = serde_json::to_value(&input.evidence)
            .map_err(|_| FailureServiceError::internal("serialize_branch_finding", false))?;
        let evidence_json = canonical_json(&evidence, "serialize_branch_finding")?;
        let duplicate_id = tx
            .query_row(
                r#"
                SELECT id
                FROM branch_findings
                WHERE branch_id = ?1 AND body = ?2 AND evidence_json = ?3
                  AND actor_kind = ?4 AND actor_label = ?5
                ORDER BY created_at DESC, id DESC
                LIMIT 1
                "#,
                params![
                    input.branch_id.as_str(),
                    input.body,
                    evidence_json,
                    actor.kind.as_str(),
                    actor.label,
                ],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(db_error("deduplicate_branch_finding"))?;
        if let Some(duplicate_id) = duplicate_id {
            return read_finding(&tx, &BranchFindingId::parse(duplicate_id)?)?.ok_or_else(|| {
                FailureServiceError::internal("read_duplicate_branch_finding", false)
            });
        }
        let finding_id = BranchFindingId::parse(generate_prefixed_id("branch_finding"))?;
        let now = now_rfc3339_millis();
        tx.execute(
            r#"
            INSERT INTO branch_findings (
              id, branch_id, body, evidence_json, version,
              actor_kind, actor_label, created_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6, ?7, ?7)
            "#,
            params![
                finding_id.as_str(),
                input.branch_id.as_str(),
                input.body,
                evidence_json,
                actor.kind.as_str(),
                actor.label,
                now,
            ],
        )
        .map_err(db_error("insert_branch_finding"))?;
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, branch.failure_id.as_str()],
        )
        .map_err(db_error("touch_branch_finding"))?;
        let finding = read_finding(&tx, &finding_id)?
            .ok_or_else(|| FailureServiceError::internal("read_created_branch_finding", false))?;
        let after = serde_json::to_value(&finding)
            .map_err(|_| FailureServiceError::internal("serialize_branch_finding", false))?;
        append_activity(
            &tx,
            &branch.failure_id,
            ActivityAppend {
                event_kind: "branch_finding_created",
                subject_type: "branch_finding",
                subject_id: finding_id.as_str(),
                before: None,
                after: Some(&after),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        tx.commit()
            .map_err(db_error("commit_create_branch_finding"))?;
        Ok(finding)
    }

    pub fn update_branch_finding(
        &self,
        mut input: UpdateBranchFindingInput,
        actor: MutationActor,
    ) -> Result<BranchFinding, FailureServiceError> {
        if input.expected_version < 1 {
            return Err(FailureServiceError::validation(
                "expectedVersion",
                "must be at least 1",
            ));
        }
        let actor = actor.validate()?;
        input.body = normalize_required(&input.body, 50_000, "body")?;
        validate_digest_field(
            &input.evidence.comparison_digest,
            "evidence.comparisonDigest",
        )?;
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_update_branch_finding"))?;
        let branch = read_branch(&tx, &input.branch_id)?
            .ok_or_else(|| FailureServiceError::branch_not_found(input.branch_id.as_str()))?;
        let before = read_finding(&tx, &input.finding_id)?
            .filter(|finding| finding.branch_id == input.branch_id)
            .ok_or_else(|| FailureServiceError::branch_not_found(input.branch_id.as_str()))?;
        validate_finding_evidence(&tx, &branch, &input.evidence)?;
        if before.version != input.expected_version {
            if before.body == input.body && before.evidence == input.evidence {
                return Ok(before);
            }
            return Err(FailureServiceError::version_conflict(
                "branch_finding",
                input.finding_id.as_str(),
                input.expected_version,
                before.version,
            ));
        }
        let evidence = serde_json::to_value(&input.evidence)
            .map_err(|_| FailureServiceError::internal("serialize_branch_finding", false))?;
        let now = now_rfc3339_millis();
        tx.execute(
            r#"
            UPDATE branch_findings
            SET body = ?1, evidence_json = ?2, version = version + 1,
                actor_kind = ?3, actor_label = ?4, updated_at = ?5
            WHERE id = ?6 AND branch_id = ?7 AND version = ?8
            "#,
            params![
                input.body,
                canonical_json(&evidence, "serialize_branch_finding")?,
                actor.kind.as_str(),
                actor.label,
                now,
                input.finding_id.as_str(),
                input.branch_id.as_str(),
                input.expected_version,
            ],
        )
        .map_err(db_error("update_branch_finding"))?;
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, branch.failure_id.as_str()],
        )
        .map_err(db_error("touch_branch_finding"))?;
        let finding = read_finding(&tx, &input.finding_id)?
            .ok_or_else(|| FailureServiceError::internal("read_updated_branch_finding", false))?;
        let before_json = serde_json::to_value(&before)
            .map_err(|_| FailureServiceError::internal("serialize_branch_finding", false))?;
        let after_json = serde_json::to_value(&finding)
            .map_err(|_| FailureServiceError::internal("serialize_branch_finding", false))?;
        append_activity(
            &tx,
            &branch.failure_id,
            ActivityAppend {
                event_kind: "branch_finding_updated",
                subject_type: "branch_finding",
                subject_id: input.finding_id.as_str(),
                before: Some(&before_json),
                after: Some(&after_json),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        tx.commit()
            .map_err(db_error("commit_update_branch_finding"))?;
        Ok(finding)
    }

    pub fn delete_branch_finding(
        &self,
        input: DeleteBranchFindingInput,
        actor: MutationActor,
    ) -> Result<DeleteResult, FailureServiceError> {
        if input.expected_version < 1 {
            return Err(FailureServiceError::validation(
                "expectedVersion",
                "must be at least 1",
            ));
        }
        let actor = actor.validate()?;
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_delete_branch_finding"))?;
        let branch = read_branch(&tx, &input.branch_id)?
            .ok_or_else(|| FailureServiceError::branch_not_found(input.branch_id.as_str()))?;
        let before = match read_finding(&tx, &input.finding_id)? {
            Some(finding) if finding.branch_id == input.branch_id => finding,
            Some(_) => {
                return Err(FailureServiceError::branch_not_found(
                    input.branch_id.as_str(),
                ))
            }
            None => return Ok(DeleteResult { deleted: false }),
        };
        if before.version != input.expected_version {
            return Err(FailureServiceError::version_conflict(
                "branch_finding",
                input.finding_id.as_str(),
                input.expected_version,
                before.version,
            ));
        }
        tx.execute(
            "DELETE FROM branch_findings WHERE id = ?1 AND branch_id = ?2 AND version = ?3",
            params![
                input.finding_id.as_str(),
                input.branch_id.as_str(),
                input.expected_version
            ],
        )
        .map_err(db_error("delete_branch_finding"))?;
        let now = now_rfc3339_millis();
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, branch.failure_id.as_str()],
        )
        .map_err(db_error("touch_branch_finding"))?;
        let before_json = serde_json::to_value(&before)
            .map_err(|_| FailureServiceError::internal("serialize_branch_finding", false))?;
        append_activity(
            &tx,
            &branch.failure_id,
            ActivityAppend {
                event_kind: "branch_finding_deleted",
                subject_type: "branch_finding",
                subject_id: input.finding_id.as_str(),
                before: Some(&before_json),
                after: None,
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        tx.commit()
            .map_err(db_error("commit_delete_branch_finding"))?;
        Ok(DeleteResult { deleted: true })
    }

    pub fn arm_branch_record(
        &self,
        input: ArmBranchInput,
        actor: MutationActor,
    ) -> Result<BranchAttempt, FailureServiceError> {
        let actor = actor.validate()?;
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_arm_branch"))?;
        let failure_id = tx
            .query_row(
                "SELECT failure_id FROM failure_branches WHERE id = ?1",
                params![input.branch_id.as_str()],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(db_error("read_arm_branch"))?
            .ok_or_else(|| FailureServiceError::branch_not_found(input.branch_id.as_str()))
            .and_then(FailureId::parse)?;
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
            .map_err(db_error("read_active_verification_for_branch"))?
        {
            return Err(FailureServiceError::verification_conflict(
                &active_id,
                "verification_active",
            ));
        }
        if let Some((replay_id, replay_failure_id, source_trace_id)) = tx
            .query_row(
                r#"
                SELECT id, failure_id, source_trace_id
                FROM replay_sessions
                WHERE status IN ('armed', 'running')
                LIMIT 1
                "#,
                [],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                },
            )
            .optional()
            .map_err(db_error("read_active_replay_for_branch"))?
        {
            return Err(FailureServiceError::replay_already_active(
                &replay_id,
                replay_failure_id.as_deref(),
                &source_trace_id,
            ));
        }
        if let Some((attempt_id, branch_id)) = tx
            .query_row(
                r#"
                SELECT id, branch_id
                FROM branch_attempts
                WHERE status IN ('armed', 'replaying', 'waiting', 'running_live')
                LIMIT 1
                "#,
                [],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()
            .map_err(db_error("read_active_branch_attempt"))?
        {
            if branch_id == input.branch_id.as_str() {
                return read_attempt(&tx, &BranchAttemptId::parse(attempt_id)?)?
                    .map(|value| value.0)
                    .ok_or_else(|| FailureServiceError::internal("read_active_branch", false));
            }
            return Err(FailureServiceError::branch_already_active(
                &attempt_id,
                &branch_id,
            ));
        }
        let attempt_number: i64 = tx
            .query_row(
                r#"
                SELECT COALESCE(MAX(attempt_number), 0) + 1
                FROM branch_attempts WHERE branch_id = ?1
                "#,
                params![input.branch_id.as_str()],
                |row| row.get(0),
            )
            .map_err(db_error("allocate_branch_attempt"))?;
        let id = BranchAttemptId::parse(generate_prefixed_id("branch_attempt"))?;
        let now = now_rfc3339_millis();
        tx.execute(
            r#"
            INSERT INTO branch_attempts (
              id, branch_id, attempt_number, status, protocol_version,
              version, created_at, updated_at
            ) VALUES (?1, ?2, ?3, 'armed', ?4, 1, ?5, ?5)
            "#,
            params![
                id.as_str(),
                input.branch_id.as_str(),
                attempt_number,
                CONTROL_PROTOCOL_VERSION,
                now,
            ],
        )
        .map_err(db_error("insert_branch_attempt"))?;
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, failure_id.as_str()],
        )
        .map_err(db_error("touch_arm_branch_failure"))?;
        let attempt = read_attempt(&tx, &id)?
            .map(|value| value.0)
            .ok_or_else(|| FailureServiceError::internal("read_armed_branch", false))?;
        let after = serde_json::to_value(&attempt)
            .map_err(|_| FailureServiceError::internal("serialize_branch_attempt", false))?;
        append_activity(
            &tx,
            &failure_id,
            ActivityAppend {
                event_kind: "branch_attempt_armed",
                subject_type: "branch_attempt",
                subject_id: id.as_str(),
                before: None,
                after: Some(&after),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        let is_experiment: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM failure_experiment_sessions WHERE branch_id = ?1)",
                params![input.branch_id.as_str()],
                |row| row.get(0),
            )
            .map_err(db_error("read_arm_experiment_analytics"))?;
        if is_experiment {
            let mut analytics_event = super::analytics::AnalyticsEvent::new(
                super::analytics::AnalyticsEventName::ExperimentRunStarted,
                id.as_str(),
            );
            analytics_event.failure_id = Some(failure_id.as_str().to_string());
            analytics_event.attempt_ordinal = Some(attempt_number as u32);
            analytics_event.actor_channel = Some(match actor.kind {
                ActorKind::DesktopUser => "desktop",
                ActorKind::IdeAgent => "mcp",
                ActorKind::System => "system",
            });
            self.enqueue_analytics_tx(&tx, &analytics_event)
                .map_err(db_error("enqueue_experiment_started_analytics"))?;
        }
        tx.commit().map_err(db_error("commit_arm_branch"))?;
        Ok(attempt)
    }

    pub fn read_branch_attempt(
        &self,
        attempt_id: &BranchAttemptId,
    ) -> Result<Option<BranchAttempt>, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        Ok(read_attempt(&conn, attempt_id)?.map(|value| value.0))
    }

    pub fn transition_branch_attempt_record(
        &self,
        mut input: TransitionBranchAttemptInput,
        actor: MutationActor,
    ) -> Result<BranchAttempt, FailureServiceError> {
        let actor = actor.validate()?;
        if input.expected_version < 1 {
            return Err(FailureServiceError::validation(
                "expectedVersion",
                "must be at least 1",
            ));
        }
        if input.next_status == BranchAttemptStatus::Completed {
            return Err(FailureServiceError::branch_invalid_transition(
                "active",
                "completed_without_snapshot",
            ));
        }
        if input.next_status == BranchAttemptStatus::Replaying {
            let trace_id = input.bound_trace_id.as_deref().ok_or_else(|| {
                FailureServiceError::validation("boundTraceId", "is required when replay begins")
            })?;
            if !lowercase_trace_id(trace_id) {
                return Err(FailureServiceError::validation(
                    "boundTraceId",
                    "must be 32 lowercase hexadecimal characters",
                ));
            }
        } else if input.bound_trace_id.is_some() {
            return Err(FailureServiceError::validation(
                "boundTraceId",
                "may only be supplied when replay begins",
            ));
        }
        if input.next_status == BranchAttemptStatus::Failed {
            input.failure_code = Some(normalize_required(
                input.failure_code.as_deref().unwrap_or_default(),
                120,
                "failureCode",
            )?);
            input.failure_message = Some(normalize_required(
                input.failure_message.as_deref().unwrap_or_default(),
                1000,
                "failureMessage",
            )?);
        } else if input.failure_code.is_some() || input.failure_message.is_some() {
            return Err(FailureServiceError::validation(
                "failureCode",
                "failure details are allowed only for failed attempts",
            ));
        }

        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_transition_branch_attempt"))?;
        let (before, failure_id) = read_attempt(&tx, &input.attempt_id)?.ok_or_else(|| {
            FailureServiceError::control_conflict(
                "branch_attempt",
                input.attempt_id.as_str(),
                "attempt does not exist",
            )
        })?;
        if before.version != input.expected_version {
            return Err(FailureServiceError::version_conflict(
                "branch_attempt",
                input.attempt_id.as_str(),
                input.expected_version,
                before.version,
            ));
        }
        if !before.status.can_transition_to(input.next_status) {
            return Err(FailureServiceError::branch_invalid_transition(
                before.status.as_str(),
                input.next_status.as_str(),
            ));
        }
        if matches!(
            input.next_status,
            BranchAttemptStatus::Waiting | BranchAttemptStatus::RunningLive
        ) && before.bound_trace_id.is_none()
        {
            return Err(FailureServiceError::control_conflict(
                "branch_attempt",
                input.attempt_id.as_str(),
                "attempt has no bound trace",
            ));
        }

        let now = now_rfc3339_millis();
        let terminal = input.next_status.is_terminal();
        let changed = tx
            .execute(
                r#"
                UPDATE branch_attempts
                SET status = ?1,
                    bound_trace_id = COALESCE(?2, bound_trace_id),
                    heartbeat_at = CASE WHEN ?3 = 1 THEN ?4 ELSE heartbeat_at END,
                    started_at = CASE
                      WHEN ?1 = 'replaying' THEN COALESCE(started_at, ?4)
                      ELSE started_at
                    END,
                    failure_code = ?5,
                    failure_message = ?6,
                    completed_at = CASE WHEN ?7 = 1 THEN ?4 ELSE NULL END,
                    version = version + 1,
                    updated_at = ?4
                WHERE id = ?8 AND version = ?9
                "#,
                params![
                    input.next_status.as_str(),
                    input.bound_trace_id,
                    i64::from(input.next_status.is_active()),
                    now,
                    input.failure_code,
                    input.failure_message,
                    i64::from(terminal),
                    input.attempt_id.as_str(),
                    input.expected_version,
                ],
            )
            .map_err(db_error("transition_branch_attempt"))?;
        if changed != 1 {
            return Err(FailureServiceError::version_conflict(
                "branch_attempt",
                input.attempt_id.as_str(),
                input.expected_version,
                before.version,
            ));
        }
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, failure_id.as_str()],
        )
        .map_err(db_error("touch_transition_branch_failure"))?;
        let after = read_attempt(&tx, &input.attempt_id)?
            .map(|value| value.0)
            .ok_or_else(|| {
                FailureServiceError::internal("read_transitioned_branch_attempt", false)
            })?;
        let before_json = serde_json::to_value(&before)
            .map_err(|_| FailureServiceError::internal("serialize_branch_attempt", false))?;
        let after_json = serde_json::to_value(&after)
            .map_err(|_| FailureServiceError::internal("serialize_branch_attempt", false))?;
        let event_kind = match input.next_status {
            BranchAttemptStatus::Replaying => "branch_attempt_replaying",
            BranchAttemptStatus::Waiting => "branch_attempt_waiting",
            BranchAttemptStatus::RunningLive => "branch_attempt_running_live",
            BranchAttemptStatus::Cancelled => "branch_attempt_cancelled",
            BranchAttemptStatus::Failed => "branch_attempt_failed",
            BranchAttemptStatus::Armed | BranchAttemptStatus::Completed => {
                return Err(FailureServiceError::internal(
                    "map_branch_attempt_event",
                    false,
                ));
            }
        };
        append_activity(
            &tx,
            &failure_id,
            ActivityAppend {
                event_kind,
                subject_type: "branch_attempt",
                subject_id: input.attempt_id.as_str(),
                before: Some(&before_json),
                after: Some(&after_json),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        if terminal {
            let is_experiment: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM failure_experiment_sessions WHERE branch_id = ?1)",
                    params![before.branch_id.as_str()],
                    |row| row.get(0),
                )
                .map_err(db_error("read_terminal_experiment_analytics"))?;
            if is_experiment {
                let mut analytics_event = super::analytics::AnalyticsEvent::new(
                    super::analytics::AnalyticsEventName::ExperimentRunCompleted,
                    input.attempt_id.as_str(),
                );
                analytics_event.failure_id = Some(failure_id.as_str().to_string());
                analytics_event.attempt_ordinal = Some(before.attempt_number as u32);
                analytics_event.outcome = Some(match input.next_status {
                    BranchAttemptStatus::Cancelled => "cancelled",
                    BranchAttemptStatus::Failed => "failed",
                    _ => "failed",
                });
                analytics_event.duration_bucket = Some(super::analytics::duration_bucket_between(
                    &before.created_at,
                    &now,
                ));
                analytics_event.actor_channel = Some(match actor.kind {
                    ActorKind::DesktopUser => "desktop",
                    ActorKind::IdeAgent => "mcp",
                    ActorKind::System => "system",
                });
                self.enqueue_analytics_tx(&tx, &analytics_event)
                    .map_err(db_error("enqueue_terminal_experiment_analytics"))?;
            }
        }
        tx.commit()
            .map_err(db_error("commit_transition_branch_attempt"))?;
        Ok(after)
    }

    pub fn match_active_branch_boundary(
        &self,
        input: MatchBranchBoundaryInput,
        actor: MutationActor,
    ) -> Result<Option<MatchedBranchBoundary>, FailureServiceError> {
        let actor = actor.validate()?;
        if !lowercase_trace_id(&input.trace_id) {
            return Err(FailureServiceError::validation(
                "traceId",
                "must be 32 lowercase hexadecimal characters",
            ));
        }
        if input.sequence_index < 0 {
            return Err(FailureServiceError::validation(
                "sequenceIndex",
                "must be at least 0",
            ));
        }
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_match_branch_boundary"))?;
        let Some(attempt_id) = tx
            .query_row(
                r#"
                SELECT id
                FROM branch_attempts
                WHERE status IN ('armed', 'replaying', 'waiting', 'running_live')
                LIMIT 1
                "#,
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(db_error("read_active_branch_boundary_attempt"))?
        else {
            return Ok(None);
        };
        let attempt_id = BranchAttemptId::parse(attempt_id)?;
        let (attempt, failure_id) = read_attempt(&tx, &attempt_id)?.ok_or_else(|| {
            FailureServiceError::internal("read_active_branch_boundary_attempt", false)
        })?;
        if attempt.status == BranchAttemptStatus::Waiting {
            return Ok(None);
        }
        if attempt
            .bound_trace_id
            .as_deref()
            .is_some_and(|bound| bound != input.trace_id)
        {
            return Ok(None);
        }
        let guided_session: bool = tx
            .query_row(
                r#"
                SELECT EXISTS(
                  SELECT 1
                  FROM failure_experiment_sessions
                  WHERE branch_id = ?1 AND status != 'discarded'
                )
                "#,
                params![attempt.branch_id.as_str()],
                |row| row.get(0),
            )
            .map_err(db_error("read_guided_experiment_attempt"))?;
        let rules = read_boundary_rules(&tx, &attempt.branch_id)?;
        let mut attempt = attempt;
        let rule = loop {
            let Some(rule) = rules
                .iter()
                .find(|rule| rule.ordinal == attempt.prefix_cursor)
                .cloned()
            else {
                if guided_session
                    && attempt.bound_trace_id.as_deref() == Some(input.trace_id.as_str())
                {
                    let now = now_rfc3339_millis();
                    tx.execute(
                        r#"
                        UPDATE branch_attempts
                        SET status = 'running_live', heartbeat_at = ?1,
                            version = version + 1, updated_at = ?1
                        WHERE id = ?2 AND status = 'replaying'
                        "#,
                        params![now, attempt.id.as_str()],
                    )
                    .map_err(db_error("finish_guided_breakpoint_cursor"))?;
                    tx.commit()
                        .map_err(db_error("commit_guided_breakpoint_cursor"))?;
                    return Ok(None);
                }
                return Err(FailureServiceError::evidence_corrupt(
                    "branch_attempt",
                    attempt.id.as_str(),
                    "the durable boundary cursor has no corresponding rule",
                ));
            };
            let matches = rule.sequence_index == input.sequence_index
                && rule.operation_kind == input.operation_kind
                && rule.operation_name == input.operation_name
                && rule.operation_server == input.operation_server
                && rule.agent_scope == input.agent_scope;
            if matches {
                break rule;
            }
            if attempt.bound_trace_id.as_deref() != Some(input.trace_id.as_str()) {
                return Ok(None);
            }
            if !guided_session
                || rule.role == BoundaryRole::Frozen
                || input.sequence_index < rule.sequence_index
            {
                break rule;
            }

            let now = now_rfc3339_millis();
            let changed = tx
                .execute(
                    r#"
                    UPDATE branch_attempts
                    SET prefix_cursor = prefix_cursor + 1, heartbeat_at = ?1,
                        version = version + 1, updated_at = ?1
                    WHERE id = ?2
                      AND status IN ('replaying', 'running_live')
                      AND prefix_cursor = ?3
                    "#,
                    params![now, attempt.id.as_str(), attempt.prefix_cursor],
                )
                .map_err(db_error("skip_guided_breakpoint"))?;
            if changed != 1 {
                return Err(FailureServiceError::control_conflict(
                    "branch_attempt",
                    attempt.id.as_str(),
                    "breakpoint cursor changed while skipping an unreachable boundary",
                ));
            }
            attempt.prefix_cursor += 1;
            attempt.version += 1;
            attempt.updated_at = now.clone();
            attempt.heartbeat_at = Some(now);
        };
        let matches = rule.sequence_index == input.sequence_index
            && rule.operation_kind == input.operation_kind
            && rule.operation_name == input.operation_name
            && rule.operation_server == input.operation_server
            && rule.agent_scope == input.agent_scope;
        if matches {
            tx.commit()
                .map_err(db_error("commit_match_branch_boundary"))?;
            return Ok(Some(MatchedBranchBoundary { attempt, rule }));
        }
        if guided_session
            && rule.role == BoundaryRole::Selected
            && input.sequence_index < rule.sequence_index
        {
            tx.commit()
                .map_err(db_error("commit_skip_guided_boundary"))?;
            return Ok(None);
        }

        let expected = serde_json::json!({
            "sequenceIndex": rule.sequence_index,
            "operationKind": rule.operation_kind,
            "operationName": rule.operation_name,
            "operationServer": rule.operation_server,
            "agentScope": rule.agent_scope,
        });
        let actual = serde_json::json!({
            "sequenceIndex": input.sequence_index,
            "operationKind": input.operation_kind,
            "operationName": input.operation_name,
            "operationServer": input.operation_server,
            "agentScope": input.agent_scope,
        });
        let now = now_rfc3339_millis();
        let message = "bound execution did not match the next frozen boundary";
        tx.execute(
            r#"
            UPDATE branch_attempts
            SET status = 'failed', failure_code = 'execution_mismatch',
                failure_message = ?1, heartbeat_at = ?2, completed_at = ?2,
                version = version + 1, updated_at = ?2
            WHERE id = ?3 AND status IN ('armed', 'replaying', 'running_live')
            "#,
            params![message, now, attempt.id.as_str()],
        )
        .map_err(db_error("fail_mismatched_branch_attempt"))?;
        let after = read_attempt(&tx, &attempt.id)?
            .map(|value| value.0)
            .ok_or_else(|| FailureServiceError::internal("read_failed_branch_attempt", false))?;
        let before_json = serde_json::to_value(&attempt)
            .map_err(|_| FailureServiceError::internal("serialize_branch_attempt", false))?;
        let after_json = serde_json::to_value(&after)
            .map_err(|_| FailureServiceError::internal("serialize_branch_attempt", false))?;
        append_activity(
            &tx,
            &failure_id,
            ActivityAppend {
                event_kind: "branch_attempt_failed",
                subject_type: "branch_attempt",
                subject_id: attempt.id.as_str(),
                before: Some(&before_json),
                after: Some(&after_json),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        tx.commit()
            .map_err(db_error("commit_mismatched_branch_attempt"))?;
        Err(FailureServiceError::execution_mismatch(
            attempt.id.as_str(),
            expected,
            actual,
        ))
    }

    pub fn is_running_live_branch_trace(
        &self,
        trace_id: &str,
    ) -> Result<bool, FailureServiceError> {
        if !lowercase_trace_id(trace_id) {
            return Ok(false);
        }
        let conn = self.conn.lock().expect("db lock");
        conn.query_row(
            r#"
            SELECT EXISTS(
              SELECT 1 FROM branch_attempts
              WHERE status = 'running_live' AND bound_trace_id = ?1
            )
            "#,
            params![trace_id],
            |row| row.get::<_, bool>(0),
        )
        .map_err(db_error("read_running_live_branch_trace"))
    }

    pub fn read_ready_branch_attempts(&self) -> Result<Vec<BranchAttempt>, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        let ids = {
            let mut statement = conn
                .prepare(
                    r#"
                    SELECT attempt.id
                    FROM branch_attempts attempt
                    WHERE (
                        attempt.status = 'running_live'
                        OR (
                          attempt.status = 'replaying'
                          AND EXISTS (
                            SELECT 1
                            FROM failure_experiment_sessions session
                            WHERE session.branch_id = attempt.branch_id
                              AND session.status = 'draft'
                          )
                        )
                      )
                      AND attempt.bound_trace_id IS NOT NULL
                      AND EXISTS (
                        SELECT 1
                        FROM spans root
                        WHERE root.trace_id = attempt.bound_trace_id
                          AND (root.parent_span_id IS NULL OR root.parent_span_id = '')
                          AND root.end_time_unix_nano >= root.start_time_unix_nano
                      )
                    ORDER BY attempt.updated_at, attempt.id
                    "#,
                )
                .map_err(db_error("list_ready_branch_attempts"))?;
            let rows = statement
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(db_error("list_ready_branch_attempts"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(db_error("list_ready_branch_attempts"))?;
            rows
        };
        ids.into_iter()
            .map(BranchAttemptId::parse)
            .map(|attempt_id| {
                let attempt_id = attempt_id?;
                read_attempt(&conn, &attempt_id)?
                    .map(|value| value.0)
                    .ok_or_else(|| {
                        FailureServiceError::internal("read_ready_branch_attempt", false)
                    })
            })
            .collect()
    }

    pub fn reserve_control_claim(
        &self,
        mut input: ReserveControlClaimInput,
        actor: MutationActor,
    ) -> Result<ControlClaimReservation, FailureServiceError> {
        let actor = actor.validate()?;
        input.request_id = normalize_required(&input.request_id, 200, "requestId")?;
        let expires_at = chrono::DateTime::parse_from_rfc3339(&input.expires_at).map_err(|_| {
            FailureServiceError::validation("expiresAt", "must be an RFC 3339 timestamp")
        })?;
        if expires_at <= chrono::Utc::now() {
            return Err(FailureServiceError::validation(
                "expiresAt",
                "must be in the future",
            ));
        }
        let request_hash = digest_json(&input.canonical_request, "digest_control_request")?;
        let claim_token = format!("claim_token_{}", generate_prefixed_id("capability"));
        let token_digest = sha256_text(&claim_token);
        let claim_id = ControlClaimId::parse(generate_prefixed_id("claim"))?;

        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_reserve_control_claim"))?;
        let (attempt, failure_id) = read_attempt(&tx, &input.attempt_id)?.ok_or_else(|| {
            FailureServiceError::control_conflict(
                "branch_attempt",
                input.attempt_id.as_str(),
                "attempt does not exist",
            )
        })?;
        if !matches!(
            attempt.status,
            BranchAttemptStatus::Armed
                | BranchAttemptStatus::Replaying
                | BranchAttemptStatus::RunningLive
        ) {
            return Err(FailureServiceError::control_conflict(
                "branch_attempt",
                input.attempt_id.as_str(),
                "only an armed or replaying attempt can reserve a claim",
            ));
        }
        if let Some((existing_id, existing_request)) = tx
            .query_row(
                r#"
                SELECT id, request_id
                FROM branch_control_claims
                WHERE attempt_id = ?1
                  AND status IN ('reserved', 'acknowledged')
                LIMIT 1
                "#,
                params![input.attempt_id.as_str()],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()
            .map_err(db_error("read_live_control_claim"))?
        {
            return Err(FailureServiceError::control_conflict(
                "branch_claim",
                &existing_id,
                &format!("attempt already has a claim for request {existing_request}"),
            ));
        }
        let now = now_rfc3339_millis();
        tx.execute(
            r#"
            INSERT INTO branch_control_claims (
              id, attempt_id, request_id, request_hash, token_digest,
              status, expires_at, created_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, 'reserved', ?6, ?7)
            "#,
            params![
                claim_id.as_str(),
                input.attempt_id.as_str(),
                input.request_id,
                request_hash,
                token_digest,
                input.expires_at,
                now,
            ],
        )
        .map_err(db_error("insert_control_claim"))?;
        let after = serde_json::json!({
            "id": claim_id.as_str(),
            "attemptId": input.attempt_id.as_str(),
            "requestId": input.request_id,
            "requestHash": request_hash,
            "expiresAt": input.expires_at,
            "status": "reserved",
        });
        append_activity(
            &tx,
            &failure_id,
            ActivityAppend {
                event_kind: "branch_claim_reserved",
                subject_type: "branch_claim",
                subject_id: claim_id.as_str(),
                before: None,
                after: Some(&after),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        tx.commit()
            .map_err(db_error("commit_reserve_control_claim"))?;
        Ok(ControlClaimReservation {
            id: claim_id,
            attempt_id: input.attempt_id,
            request_id: input.request_id,
            request_hash,
            claim_token,
            expires_at: input.expires_at,
        })
    }

    pub fn register_control_occurrence(
        &self,
        mut input: RegisterOccurrenceInput,
        actor: MutationActor,
    ) -> Result<BreakpointOccurrence, FailureServiceError> {
        let actor = actor.validate()?;
        input.claim_token = normalize_required(&input.claim_token, 300, "claimToken")?;
        input.boundary_rule_id =
            normalize_required(&input.boundary_rule_id, 200, "boundaryRuleId")?;
        input.request_id = normalize_required(&input.request_id, 200, "requestId")?;
        if !lowercase_trace_id(&input.trace_id) {
            return Err(FailureServiceError::validation(
                "traceId",
                "must be 32 lowercase hexadecimal characters",
            ));
        }
        if !lowercase_span_id(&input.runtime_span_id)
            || input
                .parent_runtime_span_id
                .as_deref()
                .is_some_and(|value| !lowercase_span_id(value))
        {
            return Err(FailureServiceError::validation(
                "runtimeSpanId",
                "runtime span IDs must be 16 lowercase hexadecimal characters",
            ));
        }
        if input.sequence_index < 0 {
            return Err(FailureServiceError::validation(
                "sequenceIndex",
                "must be at least 0",
            ));
        }
        let request_hash = digest_json(&input.canonical_request, "digest_control_request")?;

        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_register_control_occurrence"))?;
        if let Some(existing_id) = tx
            .query_row(
                r#"
                SELECT id FROM branch_occurrences
                WHERE attempt_id = ?1 AND request_id = ?2
                "#,
                params![input.attempt_id.as_str(), input.request_id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(db_error("find_existing_control_occurrence"))?
        {
            let existing_id = OccurrenceId::parse(existing_id)?;
            let existing = read_occurrence(&tx, &existing_id)?.ok_or_else(|| {
                FailureServiceError::internal("read_existing_control_occurrence", false)
            })?;
            let authorized: i64 = tx
                .query_row(
                    r#"
                    SELECT COUNT(*)
                    FROM branch_control_claims
                    WHERE id = ?1
                      AND attempt_id = ?2
                      AND request_id = ?3
                      AND token_digest = ?4
                      AND status IN ('acknowledged', 'consumed')
                    "#,
                    params![
                        input.claim_id.as_str(),
                        input.attempt_id.as_str(),
                        input.request_id,
                        sha256_text(&input.claim_token),
                    ],
                    |row| row.get(0),
                )
                .map_err(db_error("authorize_control_reattachment"))?;
            if authorized != 1 {
                return Err(FailureServiceError::control_conflict(
                    "branch_claim",
                    input.claim_id.as_str(),
                    "claim capability is invalid for reattachment",
                ));
            }
            if existing.request_hash == request_hash {
                return Ok(existing);
            }
            return Err(FailureServiceError::control_conflict(
                "branch_occurrence",
                existing.id.as_str(),
                "request ID was reused with a different canonical payload",
            ));
        }

        let claim = tx
            .query_row(
                r#"
                SELECT attempt_id, request_id, request_hash, token_digest,
                       status, expires_at
                FROM branch_control_claims
                WHERE id = ?1
                "#,
                params![input.claim_id.as_str()],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                    ))
                },
            )
            .optional()
            .map_err(db_error("read_control_claim"))?
            .ok_or_else(|| {
                FailureServiceError::control_conflict(
                    "branch_claim",
                    input.claim_id.as_str(),
                    "claim does not exist",
                )
            })?;
        if claim.0 != input.attempt_id.as_str()
            || claim.1 != input.request_id
            || claim.2 != request_hash
        {
            return Err(FailureServiceError::control_conflict(
                "branch_claim",
                input.claim_id.as_str(),
                "claim identity does not match the request",
            ));
        }
        if claim.3 != sha256_text(&input.claim_token) {
            return Err(FailureServiceError::control_conflict(
                "branch_claim",
                input.claim_id.as_str(),
                "claim capability is invalid",
            ));
        }
        if claim.4 != "reserved" {
            return Err(FailureServiceError::control_conflict(
                "branch_claim",
                input.claim_id.as_str(),
                "claim is not reservable",
            ));
        }
        let expires_at = chrono::DateTime::parse_from_rfc3339(&claim.5).map_err(|_| {
            FailureServiceError::evidence_corrupt(
                "branch_claim",
                input.claim_id.as_str(),
                "stored expiry is invalid",
            )
        })?;
        if expires_at <= chrono::Utc::now() {
            return Err(FailureServiceError::control_conflict(
                "branch_claim",
                input.claim_id.as_str(),
                "claim expired before acknowledgement",
            ));
        }
        let (attempt, failure_id) = read_attempt(&tx, &input.attempt_id)?.ok_or_else(|| {
            FailureServiceError::control_conflict(
                "branch_attempt",
                input.attempt_id.as_str(),
                "attempt does not exist",
            )
        })?;
        if !matches!(
            attempt.status,
            BranchAttemptStatus::Armed
                | BranchAttemptStatus::Replaying
                | BranchAttemptStatus::RunningLive
        ) {
            return Err(FailureServiceError::control_conflict(
                "branch_attempt",
                input.attempt_id.as_str(),
                "attempt is not ready to acknowledge a boundary",
            ));
        }
        if attempt
            .bound_trace_id
            .as_deref()
            .is_some_and(|bound| bound != input.trace_id)
        {
            return Err(FailureServiceError::control_conflict(
                "branch_attempt",
                input.attempt_id.as_str(),
                "claim trace does not match the bound execution",
            ));
        }
        let rule = tx
            .query_row(
                r#"
                SELECT rule.branch_id, rule.ordinal, rule.role,
                       rule.sequence_index, rule.recorded_value_json,
                       rule.descriptor_json, rule.boundary_kind
                FROM branch_boundary_rules rule
                JOIN branch_attempts attempt ON attempt.branch_id = rule.branch_id
                WHERE rule.id = ?1 AND attempt.id = ?2
                "#,
                params![input.boundary_rule_id, input.attempt_id.as_str()],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, i64>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, String>(6)?,
                    ))
                },
            )
            .optional()
            .map_err(db_error("read_control_boundary_rule"))?
            .ok_or_else(|| {
                FailureServiceError::control_conflict(
                    "branch_boundary_rule",
                    &input.boundary_rule_id,
                    "rule does not belong to the attempt",
                )
            })?;
        if !matches!(rule.2.as_str(), "frozen" | "selected")
            || rule.1 != attempt.prefix_cursor
            || rule.3 != input.sequence_index
        {
            return Err(FailureServiceError::control_conflict(
                "branch_boundary_rule",
                &input.boundary_rule_id,
                "runtime occurrence does not match the next controlled boundary",
            ));
        }

        let boundary_kind = BoundaryKind::from_stored(&rule.6)?;
        let current_value = if attempt.status != BranchAttemptStatus::RunningLive
            && matches!(
                boundary_kind,
                BoundaryKind::Result | BoundaryKind::Error | BoundaryKind::ModelOutput
            ) {
            decode_json(
                rule.4.clone(),
                "branch_boundary_rule",
                &input.boundary_rule_id,
            )?
        } else {
            input.current_value.clone()
        };
        let now = now_rfc3339_millis();
        let occurrence_id = OccurrenceId::parse(generate_prefixed_id("occurrence"))?;
        tx.execute(
            r#"
            INSERT INTO branch_occurrences (
              id, attempt_id, boundary_rule_id, request_id, request_hash,
              runtime_span_id, parent_runtime_span_id, sequence_index, state,
              recorded_value_json, current_value_json, descriptor_json,
              validation_errors_json, registered_at, waiting_at
            ) VALUES (
              ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'waiting',
              ?9, ?10, ?11, '[]', ?12, ?12
            )
            "#,
            params![
                occurrence_id.as_str(),
                input.attempt_id.as_str(),
                input.boundary_rule_id,
                input.request_id,
                request_hash,
                input.runtime_span_id,
                input.parent_runtime_span_id,
                input.sequence_index,
                rule.4,
                canonical_json(&current_value, "serialize_control_current_value")?,
                rule.5,
                now,
            ],
        )
        .map_err(db_error("insert_control_occurrence"))?;
        tx.execute(
            r#"
            UPDATE branch_control_claims
            SET status = 'acknowledged', acknowledged_at = ?1
            WHERE id = ?2 AND status = 'reserved'
            "#,
            params![now, input.claim_id.as_str()],
        )
        .map_err(db_error("acknowledge_control_claim"))?;
        tx.execute(
            r#"
            UPDATE branch_attempts
            SET status = 'waiting', bound_trace_id = ?1, heartbeat_at = ?2,
                started_at = COALESCE(started_at, ?2),
                version = version + 1, updated_at = ?2
            WHERE id = ?3 AND status IN ('armed', 'replaying', 'running_live')
            "#,
            params![input.trace_id, now, input.attempt_id.as_str()],
        )
        .map_err(db_error("bind_control_attempt"))?;
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, failure_id.as_str()],
        )
        .map_err(db_error("touch_control_occurrence_failure"))?;
        let occurrence = read_occurrence(&tx, &occurrence_id)?.ok_or_else(|| {
            FailureServiceError::internal("read_registered_control_occurrence", false)
        })?;
        let occurrence_json = serde_json::to_value(&occurrence)
            .map_err(|_| FailureServiceError::internal("serialize_control_occurrence", false))?;
        append_activity(
            &tx,
            &failure_id,
            ActivityAppend {
                event_kind: "branch_occurrence_waiting",
                subject_type: "branch_occurrence",
                subject_id: occurrence_id.as_str(),
                before: None,
                after: Some(&occurrence_json),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        let attempt_after = read_attempt(&tx, &input.attempt_id)?
            .map(|value| value.0)
            .ok_or_else(|| FailureServiceError::internal("read_waiting_control_attempt", false))?;
        let attempt_after_json = serde_json::to_value(&attempt_after)
            .map_err(|_| FailureServiceError::internal("serialize_branch_attempt", false))?;
        let attempt_before_json = serde_json::to_value(&attempt)
            .map_err(|_| FailureServiceError::internal("serialize_branch_attempt", false))?;
        append_activity(
            &tx,
            &failure_id,
            ActivityAppend {
                event_kind: "branch_attempt_waiting",
                subject_type: "branch_attempt",
                subject_id: input.attempt_id.as_str(),
                before: Some(&attempt_before_json),
                after: Some(&attempt_after_json),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        tx.commit()
            .map_err(db_error("commit_register_control_occurrence"))?;
        Ok(occurrence)
    }

    pub fn abandon_control_claim(
        &self,
        mut input: AbandonControlClaimInput,
        actor: MutationActor,
    ) -> Result<BranchAttempt, FailureServiceError> {
        let actor = actor.validate()?;
        input.claim_token = normalize_required(&input.claim_token, 300, "claimToken")?;
        input.request_id = normalize_required(&input.request_id, 200, "requestId")?;
        input.reason = normalize_required(&input.reason, 200, "reason")?;

        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_abandon_control_claim"))?;
        let claim = tx
            .query_row(
                r#"
                SELECT attempt_id, request_id, token_digest, status
                FROM branch_control_claims
                WHERE id = ?1
                "#,
                params![input.claim_id.as_str()],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                    ))
                },
            )
            .optional()
            .map_err(db_error("read_abandoned_control_claim"))?
            .ok_or_else(|| {
                FailureServiceError::control_conflict(
                    "branch_claim",
                    input.claim_id.as_str(),
                    "claim does not exist",
                )
            })?;
        if claim.0 != input.attempt_id.as_str() || claim.1 != input.request_id {
            return Err(FailureServiceError::control_conflict(
                "branch_claim",
                input.claim_id.as_str(),
                "claim identity does not match the request",
            ));
        }
        if claim.2 != sha256_text(&input.claim_token) {
            return Err(FailureServiceError::control_conflict(
                "branch_claim",
                input.claim_id.as_str(),
                "claim capability is invalid",
            ));
        }
        let (before, failure_id) = read_attempt(&tx, &input.attempt_id)?.ok_or_else(|| {
            FailureServiceError::control_conflict(
                "branch_attempt",
                input.attempt_id.as_str(),
                "attempt does not exist",
            )
        })?;
        if claim.3 == "expired"
            && before.status == BranchAttemptStatus::Failed
            && before.failure_code.as_deref() == Some("control_lost")
        {
            return Ok(before);
        }
        if !matches!(claim.3.as_str(), "reserved" | "acknowledged" | "consumed") {
            return Err(FailureServiceError::control_conflict(
                "branch_claim",
                input.claim_id.as_str(),
                "claim is not active",
            ));
        }
        if !before.status.is_active() {
            return Err(FailureServiceError::control_conflict(
                "branch_attempt",
                input.attempt_id.as_str(),
                "attempt is already terminal",
            ));
        }

        let now = now_rfc3339_millis();
        tx.execute(
            "UPDATE branch_control_claims SET status = 'expired' WHERE id = ?1",
            params![input.claim_id.as_str()],
        )
        .map_err(db_error("expire_abandoned_control_claim"))?;
        let claim_after = serde_json::json!({
            "id": input.claim_id.as_str(),
            "attemptId": input.attempt_id.as_str(),
            "requestId": input.request_id,
            "status": "expired",
            "reason": input.reason,
        });
        append_activity(
            &tx,
            &failure_id,
            ActivityAppend {
                event_kind: "branch_claim_expired",
                subject_type: "branch_claim",
                subject_id: input.claim_id.as_str(),
                before: None,
                after: Some(&claim_after),
                actor: &actor,
                occurred_at: &now,
            },
        )?;

        let occurrence_ids = {
            let mut statement = tx
                .prepare(
                    r#"
                    SELECT id
                    FROM branch_occurrences
                    WHERE attempt_id = ?1
                      AND request_id = ?2
                      AND state IN ('registered', 'waiting', 'decided')
                    ORDER BY registered_at, id
                    "#,
                )
                .map_err(db_error("list_abandoned_control_occurrences"))?;
            let rows = statement
                .query_map(
                    params![input.attempt_id.as_str(), input.request_id],
                    |row| row.get::<_, String>(0),
                )
                .map_err(db_error("list_abandoned_control_occurrences"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(db_error("list_abandoned_control_occurrences"))?;
            rows
        };
        tx.execute(
            r#"
            UPDATE branch_occurrences
            SET state = 'control_failed', decided_at = COALESCE(decided_at, ?1)
            WHERE attempt_id = ?2
              AND request_id = ?3
              AND state IN ('registered', 'waiting', 'decided')
            "#,
            params![now, input.attempt_id.as_str(), input.request_id],
        )
        .map_err(db_error("fail_abandoned_control_occurrences"))?;
        for occurrence_id in occurrence_ids {
            let occurrence_id = OccurrenceId::parse(occurrence_id)?;
            let occurrence = read_occurrence(&tx, &occurrence_id)?.ok_or_else(|| {
                FailureServiceError::internal("read_abandoned_control_occurrence", false)
            })?;
            let after = serde_json::to_value(&occurrence).map_err(|_| {
                FailureServiceError::internal("serialize_control_occurrence", false)
            })?;
            append_activity(
                &tx,
                &failure_id,
                ActivityAppend {
                    event_kind: "branch_occurrence_control_failed",
                    subject_type: "branch_occurrence",
                    subject_id: occurrence_id.as_str(),
                    before: None,
                    after: Some(&after),
                    actor: &actor,
                    occurred_at: &now,
                },
            )?;
        }

        let failure_message = format!(
            "Managed control was abandoned before completion: {}.",
            input.reason
        );
        tx.execute(
            r#"
            UPDATE branch_attempts
            SET status = 'failed', failure_code = 'control_lost',
                failure_message = ?1, heartbeat_at = ?2, completed_at = ?2,
                version = version + 1, updated_at = ?2
            WHERE id = ?3
            "#,
            params![failure_message, now, input.attempt_id.as_str()],
        )
        .map_err(db_error("fail_abandoned_control_attempt"))?;
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, failure_id.as_str()],
        )
        .map_err(db_error("touch_abandoned_control_failure"))?;
        let after = read_attempt(&tx, &input.attempt_id)?
            .map(|value| value.0)
            .ok_or_else(|| {
                FailureServiceError::internal("read_abandoned_control_attempt", false)
            })?;
        let before_json = serde_json::to_value(&before)
            .map_err(|_| FailureServiceError::internal("serialize_branch_attempt", false))?;
        let after_json = serde_json::to_value(&after)
            .map_err(|_| FailureServiceError::internal("serialize_branch_attempt", false))?;
        append_activity(
            &tx,
            &failure_id,
            ActivityAppend {
                event_kind: "branch_attempt_failed",
                subject_type: "branch_attempt",
                subject_id: input.attempt_id.as_str(),
                before: Some(&before_json),
                after: Some(&after_json),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        tx.commit()
            .map_err(db_error("commit_abandon_control_claim"))?;
        Ok(after)
    }

    pub fn read_control_occurrence(
        &self,
        occurrence_id: &OccurrenceId,
    ) -> Result<Option<BreakpointOccurrence>, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        read_occurrence(&conn, occurrence_id)
    }

    pub fn read_control_occurrence_for_request(
        &self,
        attempt_id: &BranchAttemptId,
        request_id: &str,
    ) -> Result<Option<BreakpointOccurrence>, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        let occurrence_id = conn
            .query_row(
                r#"
                SELECT id
                FROM branch_occurrences
                WHERE attempt_id = ?1 AND request_id = ?2
                "#,
                params![attempt_id.as_str(), request_id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(db_error("read_control_occurrence_for_request"))?;
        occurrence_id
            .map(OccurrenceId::parse)
            .transpose()?
            .map(|occurrence_id| read_occurrence(&conn, &occurrence_id))
            .transpose()
            .map(Option::flatten)
    }

    pub fn read_latest_control_occurrence(
        &self,
        attempt_id: &BranchAttemptId,
    ) -> Result<Option<BreakpointOccurrence>, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        let occurrence_id = conn
            .query_row(
                r#"
                SELECT id
                FROM branch_occurrences
                WHERE attempt_id = ?1
                ORDER BY registered_at DESC, id DESC
                LIMIT 1
                "#,
                params![attempt_id.as_str()],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(db_error("read_latest_control_occurrence"))?;
        occurrence_id
            .map(OccurrenceId::parse)
            .transpose()?
            .map(|occurrence_id| read_occurrence(&conn, &occurrence_id))
            .transpose()
            .map(Option::flatten)
    }

    pub fn read_branch_boundary_rule(
        &self,
        boundary_rule_id: &str,
    ) -> Result<Option<BranchBoundaryRule>, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        let branch_id = conn
            .query_row(
                "SELECT branch_id FROM branch_boundary_rules WHERE id = ?1",
                params![boundary_rule_id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(db_error("read_branch_boundary_rule"))?;
        let Some(branch_id) = branch_id else {
            return Ok(None);
        };
        let branch_id = BranchId::parse(branch_id)?;
        Ok(read_boundary_rules(&conn, &branch_id)?
            .into_iter()
            .find(|rule| rule.id == boundary_rule_id))
    }

    pub fn read_branch_decision(
        &self,
        occurrence_id: &OccurrenceId,
    ) -> Result<Option<BranchDecision>, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        read_decision(&conn, occurrence_id)
    }

    pub fn submit_branch_decision(
        &self,
        input: SubmitDecisionInput,
        actor: MutationActor,
    ) -> Result<BranchDecision, FailureServiceError> {
        let actor = actor.validate()?;
        match (input.kind, input.provenance) {
            (DecisionKind::Cancel, None) => {}
            (
                DecisionKind::Return | DecisionKind::Invoke,
                Some(Provenance::Recorded | Provenance::Edited | Provenance::Live),
            ) => {}
            (DecisionKind::Cancel, Some(_)) => {
                return Err(FailureServiceError::validation(
                    "provenance",
                    "must be omitted for cancellation",
                ))
            }
            _ => {
                return Err(FailureServiceError::validation(
                    "provenance",
                    "return and invoke require recorded, edited, or live provenance",
                ))
            }
        }
        let payload_digest = digest_json(&input.payload, "digest_branch_decision")?;
        let payload_json = canonical_json(&input.payload, "serialize_branch_decision")?;

        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_submit_branch_decision"))?;
        if let Some(existing) = read_decision(&tx, &input.occurrence_id)? {
            if existing.kind == input.kind
                && existing.provenance == input.provenance
                && existing.payload_digest == payload_digest
            {
                return Ok(existing);
            }
            return Err(FailureServiceError::control_conflict(
                "branch_decision",
                existing.id.as_str(),
                "the occurrence already has a different decision",
            ));
        }
        let occurrence = read_occurrence(&tx, &input.occurrence_id)?.ok_or_else(|| {
            FailureServiceError::control_conflict(
                "branch_occurrence",
                input.occurrence_id.as_str(),
                "occurrence does not exist",
            )
        })?;
        if occurrence.state != OccurrenceState::Waiting {
            return Err(FailureServiceError::control_conflict(
                "branch_occurrence",
                input.occurrence_id.as_str(),
                "occurrence is not waiting",
            ));
        }
        let (attempt, failure_id) =
            read_attempt(&tx, &occurrence.attempt_id)?.ok_or_else(|| {
                FailureServiceError::control_conflict(
                    "branch_attempt",
                    occurrence.attempt_id.as_str(),
                    "attempt does not exist",
                )
            })?;
        let has_prior_edit: bool = tx
            .query_row(
                r#"
                SELECT EXISTS(
                  SELECT 1
                  FROM branch_occurrences prior_occurrence
                  JOIN branch_decisions prior_decision
                    ON prior_decision.occurrence_id = prior_occurrence.id
                  WHERE prior_occurrence.attempt_id = ?1
                    AND prior_decision.provenance = 'edited'
                    AND prior_occurrence.id != ?2
                )
                "#,
                params![attempt.id.as_str(), occurrence.id.as_str()],
                |row| row.get(0),
            )
            .map_err(db_error("read_prior_edited_branch_decision"))?;
        if has_prior_edit && input.provenance == Some(Provenance::Recorded) {
            return Err(FailureServiceError::validation(
                "provenance",
                "recorded values are not allowed after the first edit; continue with the live value",
            ));
        }
        if !has_prior_edit && input.provenance == Some(Provenance::Live) {
            return Err(FailureServiceError::validation(
                "provenance",
                "live continuation is available only after an earlier edited decision",
            ));
        }
        if input.provenance == Some(Provenance::Live) && input.payload != occurrence.current_value {
            return Err(FailureServiceError::validation(
                "value",
                "Live must use the exact value observed from the running agent",
            ));
        }
        if attempt.status != BranchAttemptStatus::Waiting {
            return Err(FailureServiceError::control_conflict(
                "branch_attempt",
                occurrence.attempt_id.as_str(),
                "attempt is not waiting",
            ));
        }
        let boundary_kind = tx
            .query_row(
                "SELECT boundary_kind FROM branch_boundary_rules WHERE id = ?1",
                params![occurrence.boundary_rule_id],
                |row| row.get::<_, String>(0),
            )
            .map_err(db_error("read_decision_boundary_kind"))
            .and_then(|value| BoundaryKind::from_stored(&value))?;
        if input.kind != DecisionKind::Cancel {
            let validation_errors = match (boundary_kind, input.kind) {
                (BoundaryKind::Input, DecisionKind::Invoke) => {
                    validate_input_value(&occurrence, input.provenance, &input.payload)
                }
                (BoundaryKind::Messages, DecisionKind::Invoke) => {
                    validate_messages_value(&occurrence, input.provenance, &input.payload)
                }
                (BoundaryKind::Result | BoundaryKind::Error, DecisionKind::Return) => {
                    validate_return_envelope(&occurrence, input.provenance, &input.payload)
                }
                (BoundaryKind::ModelOutput, DecisionKind::Return) => {
                    validate_model_output_value(&occurrence, input.provenance, &input.payload)
                }
                (BoundaryKind::Input, _) => {
                    vec!["input boundaries require an invoke decision".into()]
                }
                (BoundaryKind::Messages, _) => {
                    vec!["message boundaries require an invoke decision".into()]
                }
                (BoundaryKind::Result | BoundaryKind::Error, _) => {
                    vec!["result and error boundaries require a return decision".into()]
                }
                (BoundaryKind::ModelOutput, _) => {
                    vec!["model-output boundaries require a return decision".into()]
                }
            };
            if !validation_errors.is_empty() {
                tx.execute(
                    r#"
                    UPDATE branch_occurrences
                    SET validation_errors_json = ?1
                    WHERE id = ?2 AND state = 'waiting'
                    "#,
                    params![
                        canonical_json(
                            &serde_json::json!(validation_errors),
                            "serialize_branch_validation_errors",
                        )?,
                        occurrence.id.as_str(),
                    ],
                )
                .map_err(db_error("record_branch_validation_errors"))?;
                tx.commit()
                    .map_err(db_error("commit_branch_validation_errors"))?;
                return Err(FailureServiceError::invalid_edit(
                    occurrence.id.as_str(),
                    validation_errors,
                ));
            }
            if !occurrence.validation_errors.is_empty() {
                tx.execute(
                    "UPDATE branch_occurrences SET validation_errors_json = '[]' WHERE id = ?1",
                    params![occurrence.id.as_str()],
                )
                .map_err(db_error("clear_branch_validation_errors"))?;
            }
        }
        let decision_id = DecisionId::parse(generate_prefixed_id("decision"))?;
        let now = now_rfc3339_millis();
        tx.execute(
            r#"
            INSERT INTO branch_decisions (
              id, occurrence_id, kind, provenance, payload_json,
              payload_digest, actor_kind, actor_label, created_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
            "#,
            params![
                decision_id.as_str(),
                input.occurrence_id.as_str(),
                input.kind.as_str(),
                input.provenance.map(Provenance::as_str),
                payload_json,
                payload_digest,
                actor.kind.as_str(),
                actor.label,
                now,
            ],
        )
        .map_err(db_error("insert_branch_decision"))?;
        let occurrence_state = if input.kind == DecisionKind::Cancel {
            OccurrenceState::Cancelled
        } else {
            OccurrenceState::Decided
        };
        tx.execute(
            r#"
            UPDATE branch_occurrences
            SET state = ?1, decided_at = ?2
            WHERE id = ?3 AND state = 'waiting'
            "#,
            params![occurrence_state.as_str(), now, input.occurrence_id.as_str()],
        )
        .map_err(db_error("decide_branch_occurrence"))?;
        if input.kind == DecisionKind::Cancel {
            tx.execute(
                r#"
                UPDATE branch_attempts
                SET status = 'cancelled', completed_at = ?1,
                    heartbeat_at = ?1, version = version + 1, updated_at = ?1
                WHERE id = ?2 AND status = 'waiting'
                "#,
                params![now, occurrence.attempt_id.as_str()],
            )
            .map_err(db_error("cancel_decided_branch_attempt"))?;
        }
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, failure_id.as_str()],
        )
        .map_err(db_error("touch_branch_decision_failure"))?;
        let decision = read_decision(&tx, &input.occurrence_id)?.ok_or_else(|| {
            FailureServiceError::internal("read_submitted_branch_decision", false)
        })?;
        let decision_json = serde_json::to_value(&decision)
            .map_err(|_| FailureServiceError::internal("serialize_branch_decision", false))?;
        append_activity(
            &tx,
            &failure_id,
            ActivityAppend {
                event_kind: if input.kind == DecisionKind::Cancel {
                    "branch_occurrence_cancelled"
                } else {
                    "branch_occurrence_decided"
                },
                subject_type: "branch_decision",
                subject_id: decision_id.as_str(),
                before: None,
                after: Some(&decision_json),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        if input.kind == DecisionKind::Cancel {
            let after_attempt = read_attempt(&tx, &occurrence.attempt_id)?
                .map(|value| value.0)
                .ok_or_else(|| {
                    FailureServiceError::internal("read_cancelled_branch_attempt", false)
                })?;
            let before_json = serde_json::to_value(&attempt)
                .map_err(|_| FailureServiceError::internal("serialize_branch_attempt", false))?;
            let after_json = serde_json::to_value(&after_attempt)
                .map_err(|_| FailureServiceError::internal("serialize_branch_attempt", false))?;
            append_activity(
                &tx,
                &failure_id,
                ActivityAppend {
                    event_kind: "branch_attempt_cancelled",
                    subject_type: "branch_attempt",
                    subject_id: occurrence.attempt_id.as_str(),
                    before: Some(&before_json),
                    after: Some(&after_json),
                    actor: &actor,
                    occurred_at: &now,
                },
            )?;
        }
        tx.commit()
            .map_err(db_error("commit_submit_branch_decision"))?;
        Ok(decision)
    }

    pub fn acknowledge_branch_decision(
        &self,
        input: AcknowledgeDecisionInput,
        actor: MutationActor,
    ) -> Result<BreakpointOccurrence, FailureServiceError> {
        let actor = actor.validate()?;
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_acknowledge_branch_decision"))?;
        let decision = read_decision(&tx, &input.occurrence_id)?.ok_or_else(|| {
            FailureServiceError::control_conflict(
                "branch_occurrence",
                input.occurrence_id.as_str(),
                "occurrence has no decision",
            )
        })?;
        if decision.id != input.decision_id {
            return Err(FailureServiceError::control_conflict(
                "branch_decision",
                input.decision_id.as_str(),
                "decision does not belong to the occurrence",
            ));
        }
        let before = read_occurrence(&tx, &input.occurrence_id)?.ok_or_else(|| {
            FailureServiceError::control_conflict(
                "branch_occurrence",
                input.occurrence_id.as_str(),
                "occurrence does not exist",
            )
        })?;
        if before.delivered_at.is_some() {
            return Ok(before);
        }
        let (attempt_before, failure_id) =
            read_attempt(&tx, &before.attempt_id)?.ok_or_else(|| {
                FailureServiceError::control_conflict(
                    "branch_attempt",
                    before.attempt_id.as_str(),
                    "attempt does not exist",
                )
            })?;
        let (boundary_role, boundary_ordinal) = tx
            .query_row(
                r#"
                SELECT role, ordinal
                FROM branch_boundary_rules
                WHERE id = ?1
                "#,
                params![before.boundary_rule_id],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
            )
            .optional()
            .map_err(db_error("read_delivered_boundary_role"))?
            .ok_or_else(|| {
                FailureServiceError::evidence_corrupt(
                    "branch_boundary_rule",
                    &before.boundary_rule_id,
                    "occurrence boundary rule is missing",
                )
            })?;
        let now = now_rfc3339_millis();
        if decision.kind == DecisionKind::Cancel {
            if before.state != OccurrenceState::Cancelled
                || attempt_before.status != BranchAttemptStatus::Cancelled
            {
                return Err(FailureServiceError::control_conflict(
                    "branch_occurrence",
                    before.id.as_str(),
                    "cancel decision state is inconsistent",
                ));
            }
            tx.execute(
                "UPDATE branch_occurrences SET delivered_at = ?1 WHERE id = ?2",
                params![now, before.id.as_str()],
            )
            .map_err(db_error("acknowledge_cancel_delivery"))?;
        } else {
            if before.state != OccurrenceState::Decided
                || attempt_before.status != BranchAttemptStatus::Waiting
            {
                return Err(FailureServiceError::control_conflict(
                    "branch_occurrence",
                    before.id.as_str(),
                    "decision is not awaiting delivery",
                ));
            }
            tx.execute(
                r#"
                UPDATE branch_occurrences
                SET state = 'delivered', delivered_at = ?1
                WHERE id = ?2 AND state = 'decided'
                "#,
                params![now, before.id.as_str()],
            )
            .map_err(db_error("acknowledge_branch_delivery"))?;
            let has_later_rule: bool = tx
                .query_row(
                    r#"
                    SELECT EXISTS(
                      SELECT 1
                      FROM branch_boundary_rules
                      WHERE branch_id = ?1 AND ordinal > ?2
                    )
                    "#,
                    params![attempt_before.branch_id.as_str(), boundary_ordinal],
                    |row| row.get(0),
                )
                .map_err(db_error("read_later_branch_boundary"))?;
            let execution_has_diverged: bool = tx
                .query_row(
                    r#"
                    SELECT EXISTS(
                      SELECT 1
                      FROM branch_occurrences occurrence
                      JOIN branch_decisions prior_decision
                        ON prior_decision.occurrence_id = occurrence.id
                      WHERE occurrence.attempt_id = ?1
                        AND prior_decision.provenance = 'edited'
                    )
                    "#,
                    params![attempt_before.id.as_str()],
                    |row| row.get(0),
                )
                .map_err(db_error("read_delivered_attempt_divergence"))?;
            let next_status = if has_later_rule && execution_has_diverged {
                "running_live"
            } else if boundary_role == "frozen" || (boundary_role == "selected" && has_later_rule) {
                "replaying"
            } else if boundary_role == "selected" {
                "running_live"
            } else {
                return Err(FailureServiceError::evidence_corrupt(
                    "branch_boundary_rule",
                    &before.boundary_rule_id,
                    "stored boundary role is invalid",
                ));
            };
            let changed = tx
                .execute(
                    r#"
                UPDATE branch_attempts
                SET status = ?1, prefix_cursor = ?2, heartbeat_at = ?3,
                    version = version + 1, updated_at = ?3
                WHERE id = ?4 AND status = 'waiting' AND prefix_cursor = ?5
                "#,
                    params![
                        next_status,
                        boundary_ordinal + 1,
                        now,
                        before.attempt_id.as_str(),
                        boundary_ordinal,
                    ],
                )
                .map_err(db_error("advance_delivered_branch_boundary"))?;
            if changed != 1 {
                return Err(FailureServiceError::control_conflict(
                    "branch_attempt",
                    before.attempt_id.as_str(),
                    "boundary delivery did not match the durable prefix cursor",
                ));
            }
        }
        tx.execute(
            r#"
            UPDATE branch_control_claims
            SET status = 'consumed'
            WHERE attempt_id = ?1 AND request_id = ?2
              AND status = 'acknowledged'
            "#,
            params![before.attempt_id.as_str(), before.request_id],
        )
        .map_err(db_error("consume_delivered_branch_claim"))?;
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, failure_id.as_str()],
        )
        .map_err(db_error("touch_branch_delivery_failure"))?;
        let after = read_occurrence(&tx, &input.occurrence_id)?.ok_or_else(|| {
            FailureServiceError::internal("read_delivered_branch_occurrence", false)
        })?;
        let before_json = serde_json::to_value(&before)
            .map_err(|_| FailureServiceError::internal("serialize_control_occurrence", false))?;
        let after_json = serde_json::to_value(&after)
            .map_err(|_| FailureServiceError::internal("serialize_control_occurrence", false))?;
        append_activity(
            &tx,
            &failure_id,
            ActivityAppend {
                event_kind: "branch_occurrence_delivered",
                subject_type: "branch_occurrence",
                subject_id: before.id.as_str(),
                before: Some(&before_json),
                after: Some(&after_json),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        if decision.kind != DecisionKind::Cancel {
            let attempt_after = read_attempt(&tx, &before.attempt_id)?
                .map(|value| value.0)
                .ok_or_else(|| {
                    FailureServiceError::internal("read_running_live_branch_attempt", false)
                })?;
            let attempt_before_json = serde_json::to_value(&attempt_before)
                .map_err(|_| FailureServiceError::internal("serialize_branch_attempt", false))?;
            let attempt_after_json = serde_json::to_value(&attempt_after)
                .map_err(|_| FailureServiceError::internal("serialize_branch_attempt", false))?;
            append_activity(
                &tx,
                &failure_id,
                ActivityAppend {
                    event_kind: if attempt_after.status == BranchAttemptStatus::Replaying {
                        "branch_attempt_replaying"
                    } else {
                        "branch_attempt_running_live"
                    },
                    subject_type: "branch_attempt",
                    subject_id: before.attempt_id.as_str(),
                    before: Some(&attempt_before_json),
                    after: Some(&attempt_after_json),
                    actor: &actor,
                    occurred_at: &now,
                },
            )?;
        }
        tx.commit()
            .map_err(db_error("commit_acknowledge_branch_decision"))?;
        Ok(after)
    }

    pub fn complete_branch_attempt(
        &self,
        blobs: &BlobStore,
        input: CompleteBranchAttemptInput,
        actor: MutationActor,
    ) -> Result<BranchExecutionSnapshot, FailureServiceError> {
        let actor = actor.validate()?;
        if input.expected_version < 1 {
            return Err(FailureServiceError::validation(
                "expectedVersion",
                "must be at least 1",
            ));
        }
        if !lowercase_trace_id(&input.result_trace_id) {
            return Err(FailureServiceError::validation(
                "resultTraceId",
                "must be 32 lowercase hexadecimal characters",
            ));
        }

        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_complete_branch_attempt"))?;
        let (before, failure_id) = read_attempt(&tx, &input.attempt_id)?.ok_or_else(|| {
            FailureServiceError::control_conflict(
                "branch_attempt",
                input.attempt_id.as_str(),
                "attempt does not exist",
            )
        })?;
        if before.version != input.expected_version {
            return Err(FailureServiceError::version_conflict(
                "branch_attempt",
                input.attempt_id.as_str(),
                input.expected_version,
                before.version,
            ));
        }
        let guided_session: bool = tx
            .query_row(
                r#"
                SELECT EXISTS(
                  SELECT 1
                  FROM failure_experiment_sessions
                  WHERE branch_id = ?1 AND status = 'draft'
                )
                "#,
                params![before.branch_id.as_str()],
                |row| row.get(0),
            )
            .map_err(db_error("read_complete_experiment_session"))?;
        let is_experiment: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM failure_experiment_sessions WHERE branch_id = ?1)",
                params![before.branch_id.as_str()],
                |row| row.get(0),
            )
            .map_err(db_error("read_complete_experiment_analytics"))?;
        if before.status != BranchAttemptStatus::RunningLive
            && !(guided_session && before.status == BranchAttemptStatus::Replaying)
        {
            return Err(FailureServiceError::branch_invalid_transition(
                before.status.as_str(),
                BranchAttemptStatus::Completed.as_str(),
            ));
        }
        let (canonical, payloads) = capture_trace_evidence(
            &tx,
            blobs,
            &input.result_trace_id,
            input.attempt_id.as_str(),
        )?;
        let span_count = canonical["spans"]
            .as_array()
            .map(|spans| spans.len() as i64)
            .unwrap_or_default();
        let payload_count = payloads.len() as i64;
        let digest_sha256 = digest_json(&canonical, "digest_branch_execution_snapshot")?;
        let canonical_json = canonical_json(&canonical, "serialize_branch_execution_snapshot")?;
        let snapshot_id = generate_prefixed_id("branch_snapshot");
        let now = now_rfc3339_millis();
        tx.execute(
            r#"
            INSERT INTO branch_execution_snapshots (
              id, failure_id, branch_id, attempt_id, source_trace_id,
              schema_version, captured_at, canonical_json, digest_sha256,
              span_count, payload_count
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
            "#,
            params![
                snapshot_id,
                failure_id.as_str(),
                before.branch_id.as_str(),
                input.attempt_id.as_str(),
                input.result_trace_id,
                BRANCH_SNAPSHOT_SCHEMA_VERSION,
                now,
                canonical_json,
                digest_sha256,
                span_count,
                payload_count,
            ],
        )
        .map_err(db_error("insert_branch_execution_snapshot"))?;
        for payload in &payloads {
            tx.execute(
                r#"
                INSERT INTO branch_execution_payload_pins (
                  snapshot_id, sha256, kind, service_name, agent_name,
                  bytes, original_bytes, truncated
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
                    i64::from(payload.truncated),
                ],
            )
            .map_err(db_error("insert_branch_execution_payload_pin"))?;
        }
        let changed = if guided_session {
            tx.execute(
                r#"
                UPDATE branch_attempts
                SET status = 'completed', result_trace_id = ?1,
                    result_snapshot_id = ?2, result_snapshot_digest = ?3,
                    heartbeat_at = ?4, completed_at = ?4,
                    version = version + 1, updated_at = ?4
                WHERE id = ?5 AND version = ?6
                  AND status IN ('running_live', 'replaying')
                "#,
                params![
                    input.result_trace_id,
                    snapshot_id,
                    digest_sha256,
                    now,
                    input.attempt_id.as_str(),
                    input.expected_version,
                ],
            )
            .map_err(db_error("complete_experiment_attempt"))?
        } else {
            tx.execute(
                r#"
                UPDATE branch_attempts
                SET status = 'completed', result_trace_id = ?1,
                    result_snapshot_id = ?2, result_snapshot_digest = ?3,
                    heartbeat_at = ?4, completed_at = ?4,
                    version = version + 1, updated_at = ?4
                WHERE id = ?5 AND version = ?6 AND status = 'running_live'
                "#,
                params![
                    input.result_trace_id,
                    snapshot_id,
                    digest_sha256,
                    now,
                    input.attempt_id.as_str(),
                    input.expected_version,
                ],
            )
            .map_err(db_error("complete_branch_attempt"))?
        };
        if changed != 1 {
            return Err(FailureServiceError::version_conflict(
                "branch_attempt",
                input.attempt_id.as_str(),
                input.expected_version,
                before.version,
            ));
        }
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, failure_id.as_str()],
        )
        .map_err(db_error("touch_completed_branch_failure"))?;
        let snapshot = read_execution_snapshot(&tx, &snapshot_id)?.ok_or_else(|| {
            FailureServiceError::internal("read_completed_branch_snapshot", false)
        })?;
        let snapshot_json = serde_json::to_value(&snapshot).map_err(|_| {
            FailureServiceError::internal("serialize_branch_execution_snapshot", false)
        })?;
        append_activity(
            &tx,
            &failure_id,
            ActivityAppend {
                event_kind: "branch_snapshot_created",
                subject_type: "branch_snapshot",
                subject_id: &snapshot_id,
                before: None,
                after: Some(&snapshot_json),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        let after_attempt = read_attempt(&tx, &input.attempt_id)?
            .map(|value| value.0)
            .ok_or_else(|| FailureServiceError::internal("read_completed_branch_attempt", false))?;
        let before_json = serde_json::to_value(&before)
            .map_err(|_| FailureServiceError::internal("serialize_branch_attempt", false))?;
        let after_json = serde_json::to_value(&after_attempt)
            .map_err(|_| FailureServiceError::internal("serialize_branch_attempt", false))?;
        append_activity(
            &tx,
            &failure_id,
            ActivityAppend {
                event_kind: "branch_attempt_completed",
                subject_type: "branch_attempt",
                subject_id: input.attempt_id.as_str(),
                before: Some(&before_json),
                after: Some(&after_json),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        if is_experiment {
            let mut analytics_event = super::analytics::AnalyticsEvent::new(
                super::analytics::AnalyticsEventName::ExperimentRunCompleted,
                input.attempt_id.as_str(),
            );
            analytics_event.failure_id = Some(failure_id.as_str().to_string());
            analytics_event.attempt_ordinal = Some(before.attempt_number as u32);
            analytics_event.outcome = Some("succeeded");
            analytics_event.duration_bucket = Some(super::analytics::duration_bucket_between(
                &before.created_at,
                &now,
            ));
            analytics_event.actor_channel = Some(match actor.kind {
                ActorKind::DesktopUser => "desktop",
                ActorKind::IdeAgent => "mcp",
                ActorKind::System => "system",
            });
            self.enqueue_analytics_tx(&tx, &analytics_event)
                .map_err(db_error("enqueue_experiment_completed_analytics"))?;
        }
        tx.commit()
            .map_err(db_error("commit_complete_branch_attempt"))?;
        Ok(snapshot)
    }

    pub fn read_branch_execution_snapshot(
        &self,
        snapshot_id: &str,
    ) -> Result<Option<BranchExecutionSnapshot>, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        read_execution_snapshot(&conn, snapshot_id)
    }

    pub fn recover_branch_control(
        &self,
        input: RecoverBranchControlInput,
        actor: MutationActor,
    ) -> Result<BranchRecoverySummary, FailureServiceError> {
        let actor = actor.validate()?;
        let now = chrono::DateTime::parse_from_rfc3339(&input.now)
            .map_err(|_| FailureServiceError::validation("now", "must be an RFC 3339 timestamp"))?;
        let stale_before =
            chrono::DateTime::parse_from_rfc3339(&input.stale_before).map_err(|_| {
                FailureServiceError::validation("staleBefore", "must be an RFC 3339 timestamp")
            })?;
        if stale_before > now {
            return Err(FailureServiceError::validation(
                "staleBefore",
                "must not be later than now",
            ));
        }

        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_recover_branch_control"))?;
        let mut claim_statement = tx
            .prepare(
                r#"
                SELECT claim.id, claim.attempt_id, claim.request_id,
                       branch.failure_id
                FROM branch_control_claims claim
                JOIN branch_attempts attempt ON attempt.id = claim.attempt_id
                JOIN failure_branches branch ON branch.id = attempt.branch_id
                WHERE claim.status = 'reserved' AND claim.expires_at <= ?1
                ORDER BY claim.expires_at, claim.id
                "#,
            )
            .map_err(db_error("list_expired_control_claims"))?;
        let expired_claims = claim_statement
            .query_map(params![input.now], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })
            .map_err(db_error("list_expired_control_claims"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error("list_expired_control_claims"))?;
        drop(claim_statement);
        for (claim_id, attempt_id, request_id, failure_id) in &expired_claims {
            tx.execute(
                r#"
                UPDATE branch_control_claims
                SET status = 'expired'
                WHERE id = ?1 AND status = 'reserved'
                "#,
                params![claim_id],
            )
            .map_err(db_error("expire_control_claim"))?;
            let failure_id = FailureId::parse(failure_id.clone())?;
            let after = serde_json::json!({
                "id": claim_id,
                "attemptId": attempt_id,
                "requestId": request_id,
                "status": "expired",
            });
            append_activity(
                &tx,
                &failure_id,
                ActivityAppend {
                    event_kind: "branch_claim_expired",
                    subject_type: "branch_claim",
                    subject_id: claim_id,
                    before: None,
                    after: Some(&after),
                    actor: &actor,
                    occurred_at: &input.now,
                },
            )?;
        }

        let mut attempt_statement = tx
            .prepare(
                r#"
                SELECT attempt.id
                FROM branch_attempts attempt
                WHERE attempt.status IN ('replaying', 'waiting')
                  AND COALESCE(attempt.heartbeat_at, attempt.updated_at) < ?1
                  AND NOT EXISTS (
                    SELECT 1
                    FROM branch_occurrences occurrence
                    WHERE occurrence.attempt_id = attempt.id
                      AND occurrence.state = 'decided'
                      AND occurrence.delivered_at IS NULL
                  )
                ORDER BY attempt.updated_at, attempt.id
                "#,
            )
            .map_err(db_error("list_stale_control_attempts"))?;
        let stale_attempts = attempt_statement
            .query_map(params![input.stale_before], |row| row.get::<_, String>(0))
            .map_err(db_error("list_stale_control_attempts"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error("list_stale_control_attempts"))?;
        drop(attempt_statement);
        for attempt_id in &stale_attempts {
            let attempt_id = BranchAttemptId::parse(attempt_id.clone())?;
            let (before, failure_id) = read_attempt(&tx, &attempt_id)?.ok_or_else(|| {
                FailureServiceError::internal("read_stale_control_attempt", false)
            })?;
            let mut occurrence_statement = tx
                .prepare(
                    r#"
                    SELECT id FROM branch_occurrences
                    WHERE attempt_id = ?1
                      AND state IN ('registered', 'waiting')
                    ORDER BY registered_at, id
                    "#,
                )
                .map_err(db_error("list_stale_control_occurrences"))?;
            let occurrence_ids = occurrence_statement
                .query_map(params![attempt_id.as_str()], |row| row.get::<_, String>(0))
                .map_err(db_error("list_stale_control_occurrences"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(db_error("list_stale_control_occurrences"))?;
            drop(occurrence_statement);
            tx.execute(
                r#"
                UPDATE branch_occurrences
                SET state = 'control_failed', decided_at = COALESCE(decided_at, ?1)
                WHERE attempt_id = ?2 AND state IN ('registered', 'waiting')
                "#,
                params![input.now, attempt_id.as_str()],
            )
            .map_err(db_error("fail_stale_control_occurrences"))?;
            tx.execute(
                r#"
                UPDATE branch_attempts
                SET status = 'failed', failure_code = 'control_lost',
                    failure_message = 'Managed control expired before a terminal decision.',
                    heartbeat_at = ?1, completed_at = ?1,
                    version = version + 1, updated_at = ?1
                WHERE id = ?2 AND status IN ('replaying', 'waiting')
                "#,
                params![input.now, attempt_id.as_str()],
            )
            .map_err(db_error("fail_stale_control_attempt"))?;
            for occurrence_id in occurrence_ids {
                let occurrence_id = OccurrenceId::parse(occurrence_id)?;
                let occurrence = read_occurrence(&tx, &occurrence_id)?.ok_or_else(|| {
                    FailureServiceError::internal("read_failed_control_occurrence", false)
                })?;
                let after = serde_json::to_value(&occurrence).map_err(|_| {
                    FailureServiceError::internal("serialize_control_occurrence", false)
                })?;
                append_activity(
                    &tx,
                    &failure_id,
                    ActivityAppend {
                        event_kind: "branch_occurrence_control_failed",
                        subject_type: "branch_occurrence",
                        subject_id: occurrence_id.as_str(),
                        before: None,
                        after: Some(&after),
                        actor: &actor,
                        occurred_at: &input.now,
                    },
                )?;
            }
            let after = read_attempt(&tx, &attempt_id)?
                .map(|value| value.0)
                .ok_or_else(|| {
                    FailureServiceError::internal("read_failed_control_attempt", false)
                })?;
            let before_json = serde_json::to_value(&before)
                .map_err(|_| FailureServiceError::internal("serialize_branch_attempt", false))?;
            let after_json = serde_json::to_value(&after)
                .map_err(|_| FailureServiceError::internal("serialize_branch_attempt", false))?;
            append_activity(
                &tx,
                &failure_id,
                ActivityAppend {
                    event_kind: "branch_attempt_failed",
                    subject_type: "branch_attempt",
                    subject_id: attempt_id.as_str(),
                    before: Some(&before_json),
                    after: Some(&after_json),
                    actor: &actor,
                    occurred_at: &input.now,
                },
            )?;
            tx.execute(
                "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
                params![input.now, failure_id.as_str()],
            )
            .map_err(db_error("touch_recovered_branch_failure"))?;
        }
        tx.commit()
            .map_err(db_error("commit_recover_branch_control"))?;
        Ok(BranchRecoverySummary {
            expired_claims: expired_claims.len(),
            failed_attempts: stale_attempts.len(),
        })
    }

    #[cfg(test)]
    fn branch_count(&self) -> Result<i64, rusqlite::Error> {
        self.conn.lock().expect("db lock").query_row(
            "SELECT COUNT(*) FROM failure_branches",
            [],
            |row| row.get(0),
        )
    }

    #[cfg(test)]
    pub(crate) fn seed_branch_failure_for_control_test(&self) -> FailureId {
        let failure_id = FailureId::generate();
        let snapshot_id = format!("snapshot_{}", &failure_id.as_str()[8..]);
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            r#"
            INSERT INTO failures (
              id, title, status, version, created_at, updated_at, last_activity_at
            ) VALUES (
              ?1, 'Control failure', 'investigating', 1,
              '2026-07-26T00:00:00.000Z',
              '2026-07-26T00:00:00.000Z',
              '2026-07-26T00:00:00.000Z'
            )
            "#,
            params![failure_id.as_str()],
        )
        .unwrap();
        conn.execute(
            r#"
            INSERT INTO failure_evidence_snapshots (
              id, failure_id, source_trace_id, schema_version, captured_at,
              completeness, partial_reasons_json, digest_sha256,
              span_count, attribute_count, event_count, payload_count
            ) VALUES (
              ?1, ?2, 'source-trace', 1, '2026-07-26T00:00:00.000Z',
              'complete', '[]', ?3, 1, 0, 0, 0
            )
            "#,
            params![snapshot_id, failure_id.as_str(), "a".repeat(64)],
        )
        .unwrap();
        failure_id
    }
}

#[cfg(test)]
mod tests {
    use opentelemetry_proto::tonic::collector::trace::v1::ExportTraceServiceRequest;
    use opentelemetry_proto::tonic::common::v1::any_value::Value as AnyValueKind;
    use opentelemetry_proto::tonic::common::v1::{AnyValue, KeyValue};
    use opentelemetry_proto::tonic::resource::v1::Resource;
    use opentelemetry_proto::tonic::trace::v1::{ResourceSpans, ScopeSpans, Span, Status};
    use rusqlite::params;
    use serde_json::{json, Value};

    use super::super::Db;
    use super::{
        digest_json, validate_messages_value, validate_model_output_value, BRANCH_SNAPSHOT_SCHEMA,
        MIGRATION_V10,
    };
    use crate::audit::{AuditBoundaryKind, AuditProvenance};
    use crate::branches::{
        AcknowledgeDecisionInput, ArmBranchInput, BoundaryKind, BoundaryRole,
        BranchAssessmentEvidence, BranchAttemptId, BranchAttemptStatus, BranchComparison,
        BranchFindingEvidence, BranchId, BreakpointOccurrence, ComparisonAvailability,
        ComparisonTarget, CompleteBranchAttemptInput, CreateBoundaryRuleInput,
        CreateBranchFindingInput, CreateBranchInput, DecisionKind, DeleteBranchFindingInput,
        DiagnosticAssessmentSource, DiagnosticAssessmentValue, ExperimentSessionId,
        ExperimentSessionStatus, GetBranchComparisonInput, GetBranchWorkspaceNodeInput,
        GetExperimentSessionInput, MatchBranchBoundaryInput, OccurrenceId, OccurrenceState,
        OperationKind, PromoteExperimentSessionInput, Provenance, RecordBranchAssessmentInput,
        RecoverBranchControlInput, RegisterOccurrenceInput, ReserveControlClaimInput,
        SubmitDecisionInput, TransitionBranchAttemptInput, UpdateBranchFindingInput,
    };
    use crate::failures::{
        ActorKind, DeleteFailureInput, FailureErrorCode, FailureId, MutationActor,
        PromoteTraceInput,
    };
    use crate::payloads::{BlobStore, DEFAULT_MAX_PAYLOAD_BYTES};
    use crate::semconv;

    fn actor() -> MutationActor {
        MutationActor {
            kind: ActorKind::DesktopUser,
            label: "Desktop user".into(),
        }
    }

    fn string_attr(key: &str, value: &str) -> KeyValue {
        KeyValue {
            key: key.into(),
            value: Some(AnyValue {
                value: Some(AnyValueKind::StringValue(value.into())),
            }),
            key_strindex: 0,
        }
    }

    fn comparison_trace(seed: u8, status: i32, output: &str) -> ExportTraceServiceRequest {
        ExportTraceServiceRequest {
            resource_spans: vec![ResourceSpans {
                resource: Some(Resource {
                    attributes: vec![string_attr("service.name", "comparison-svc")],
                    ..Default::default()
                }),
                scope_spans: vec![ScopeSpans {
                    spans: vec![Span {
                        trace_id: vec![seed; 16],
                        span_id: vec![seed; 8],
                        name: "lookup".into(),
                        kind: 1,
                        start_time_unix_nano: 100,
                        end_time_unix_nano: 200,
                        attributes: vec![
                            string_attr(semconv::attr::SPAN_KIND, "tool"),
                            string_attr(semconv::attr::TOOL_NAME, "lookup"),
                            string_attr(semconv::attr::REPLAY_SEQUENCE_INDEX, "0"),
                            string_attr(semconv::attr::REPLAY_OUTPUT, output),
                        ],
                        status: Some(Status {
                            code: status,
                            message: if status == 2 {
                                "recorded failure".into()
                            } else {
                                String::new()
                            },
                        }),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }],
        }
    }

    fn complete_comparison_branch(
        db: &Db,
        blobs: &BlobStore,
        branch_id: &BranchId,
        trace_seed: u8,
        output: &str,
    ) -> crate::branches::BranchExecutionSnapshot {
        db.ingest_export(&comparison_trace(trace_seed, 1, output))
            .unwrap();
        let attempt = db
            .arm_branch_record(
                ArmBranchInput {
                    branch_id: branch_id.clone(),
                },
                actor(),
            )
            .unwrap();
        db.conn
            .lock()
            .unwrap()
            .execute(
                "UPDATE branch_attempts SET status = 'running_live' WHERE id = ?1",
                params![attempt.id.as_str()],
            )
            .unwrap();
        db.complete_branch_attempt(
            blobs,
            CompleteBranchAttemptInput {
                attempt_id: attempt.id,
                expected_version: attempt.version,
                result_trace_id: hex::encode([trace_seed; 16]),
            },
            actor(),
        )
        .unwrap()
    }

    fn seed_failure(db: &Db, digest: char) -> FailureId {
        let failure_id = FailureId::generate();
        let snapshot_id = format!("snapshot_{}", &failure_id.as_str()[8..]);
        let digest = digest.to_string().repeat(64);
        let conn = db.conn.lock().unwrap();
        conn.execute(
            r#"
            INSERT INTO failures (
              id, title, status, version, created_at, updated_at, last_activity_at
            ) VALUES (
              ?1, 'Seed failure', 'investigating', 1,
              '2026-07-26T00:00:00.000Z',
              '2026-07-26T00:00:00.000Z',
              '2026-07-26T00:00:00.000Z'
            )
            "#,
            params![failure_id.as_str()],
        )
        .unwrap();
        conn.execute(
            r#"
            INSERT INTO failure_evidence_snapshots (
              id, failure_id, source_trace_id, schema_version, captured_at,
              completeness, partial_reasons_json, digest_sha256,
              span_count, attribute_count, event_count, payload_count
            ) VALUES (
              ?1, ?2, 'source-trace', 1, '2026-07-26T00:00:00.000Z',
              'complete', '[]', ?3, 1, 0, 0, 0
            )
            "#,
            params![snapshot_id, failure_id.as_str(), digest],
        )
        .unwrap();
        failure_id
    }

    fn rule() -> CreateBoundaryRuleInput {
        CreateBoundaryRuleInput {
            role: BoundaryRole::Selected,
            boundary_kind: BoundaryKind::Result,
            operation_kind: OperationKind::Tool,
            operation_name: "lookup".into(),
            operation_server: None,
            agent_scope: Some("planner".into()),
            sequence_index: 0,
            baseline_span_id: "0123456789abcdef".into(),
            baseline_event_id: None,
            recorded_value: json!({"kind": "result", "value": {"answer": 1}}),
            descriptor: json!({
                "schemaVersion": 1,
                "envelopeKind": "result",
                "jsonKind": "object",
                "allowKindChange": false
            }),
        }
    }

    fn input(
        failure_id: FailureId,
        parent_branch_id: Option<crate::branches::BranchId>,
        title: &str,
    ) -> CreateBranchInput {
        CreateBranchInput {
            failure_id,
            parent_branch_id,
            title: title.into(),
            hypothesis: "Changing this boundary changes the path".into(),
            change_summary: Some("Use a controlled result".into()),
            constants: json!({"downstream": "live"}),
            boundary_rules: vec![rule()],
        }
    }

    #[test]
    fn draft_experiment_session_is_durable_and_hidden_from_branch_graph() {
        let db = Db::open_in_memory().unwrap();
        db.configure_telemetry_identity(crate::telemetry_identity::TelemetryIdentityState::new(
            Some(uuid::Uuid::new_v4()),
        ));
        let failure_id = seed_failure(&db, 'a');
        let mut second = rule();
        second.operation_name = "summarize".into();
        second.sequence_index = 1;
        second.baseline_span_id = "fedcba9876543210".into();
        let session_id =
            ExperimentSessionId::parse(crate::failures::generate_prefixed_id("experiment"))
                .unwrap();
        let session = db
            .create_experiment_session_record(
                CreateBranchInput {
                    failure_id: failure_id.clone(),
                    parent_branch_id: None,
                    title: "Experiment · 2 breakpoints".into(),
                    hypothesis: "The combined changes should recover the run".into(),
                    change_summary: None,
                    constants: json!({}),
                    boundary_rules: vec![rule(), second],
                },
                session_id.clone(),
                "The combined changes should recover the run".into(),
                actor(),
            )
            .unwrap();

        assert_eq!(session.status, ExperimentSessionStatus::Draft);
        assert_eq!(session.selected_breakpoint_count, 2);
        assert!(db.read_branch_graph(&failure_id).unwrap().nodes.is_empty());
        assert_eq!(
            db.read_experiment_session(GetExperimentSessionInput {
                failure_id: failure_id.clone(),
                session_id,
            })
            .unwrap()
            .unwrap()
            .branch
            .boundary_rules
            .len(),
            2
        );
        assert_eq!(
            db.list_experiment_sessions(&failure_id)
                .unwrap()
                .sessions
                .len(),
            1
        );
        let analytics = db.due_analytics(10).unwrap();
        assert_eq!(analytics.len(), 1);
        assert_eq!(analytics[0].event_name, "experiment_created");
        assert_eq!(
            analytics[0].failure_id.as_deref(),
            Some(failure_id.as_str())
        );
    }

    #[test]
    fn promotion_persists_compound_intervention_and_skip_counts() {
        let db = Db::open_in_memory().unwrap();
        let failure_id = seed_failure(&db, 'a');
        let mut second = rule();
        second.operation_name = "summarize".into();
        second.sequence_index = 1;
        second.baseline_span_id = "fedcba9876543210".into();
        let mut third = rule();
        third.operation_name = "publish".into();
        third.sequence_index = 2;
        third.baseline_span_id = "0011223344556677".into();
        let session_id =
            ExperimentSessionId::parse(crate::failures::generate_prefixed_id("experiment"))
                .unwrap();
        let session = db
            .create_experiment_session_record(
                CreateBranchInput {
                    failure_id: failure_id.clone(),
                    parent_branch_id: None,
                    title: "Experiment · compound".into(),
                    hypothesis: "Two edits should recover the run".into(),
                    change_summary: None,
                    constants: json!({}),
                    boundary_rules: vec![rule(), second, third],
                },
                session_id.clone(),
                "Two edits should recover the run".into(),
                actor(),
            )
            .unwrap();
        let attempt = db
            .arm_branch_record(
                ArmBranchInput {
                    branch_id: session.branch.id.clone(),
                },
                actor(),
            )
            .unwrap();
        let now = "2026-07-26T00:01:00.000Z";
        let snapshot_id = crate::failures::generate_prefixed_id("branch_snapshot");
        let snapshot_digest = "d".repeat(64);
        let mut conn = db.conn.lock().unwrap();
        let tx = conn.transaction().unwrap();
        for (index, boundary) in session.branch.boundary_rules.iter().take(2).enumerate() {
            let occurrence_id = crate::failures::generate_prefixed_id("occurrence");
            let decision_id = crate::failures::generate_prefixed_id("decision");
            let payload = json!({"kind": "result", "value": {"answer": index + 10}});
            let payload_json = serde_json::to_string(&payload).unwrap();
            tx.execute(
                r#"
                INSERT INTO branch_occurrences (
                  id, attempt_id, boundary_rule_id, request_id, request_hash,
                  runtime_span_id, sequence_index, state, recorded_value_json,
                  current_value_json, descriptor_json, validation_errors_json,
                  registered_at, waiting_at, decided_at, delivered_at
                ) VALUES (
                  ?1, ?2, ?3, ?4, ?5, ?6, ?7, 'delivered', ?8, ?9, ?10,
                  '[]', ?11, ?11, ?11, ?11
                )
                "#,
                params![
                    occurrence_id,
                    attempt.id.as_str(),
                    boundary.id,
                    format!("request-{index}"),
                    format!("{:064x}", index + 1),
                    format!("{:016x}", index + 1),
                    boundary.sequence_index,
                    serde_json::to_string(&boundary.recorded_value).unwrap(),
                    payload_json,
                    serde_json::to_string(&boundary.descriptor).unwrap(),
                    now,
                ],
            )
            .unwrap();
            tx.execute(
                r#"
                INSERT INTO branch_decisions (
                  id, occurrence_id, kind, provenance, payload_json,
                  payload_digest, actor_kind, actor_label, created_at
                ) VALUES (?1, ?2, 'return', 'edited', ?3, ?4,
                          'desktop_user', 'Desktop user', ?5)
                "#,
                params![
                    decision_id,
                    occurrence_id,
                    serde_json::to_string(&payload).unwrap(),
                    format!("{:064x}", index + 10),
                    now,
                ],
            )
            .unwrap();
        }
        tx.execute(
            r#"
            INSERT INTO branch_execution_snapshots (
              id, failure_id, branch_id, attempt_id, source_trace_id,
              schema_version, captured_at, canonical_json, digest_sha256,
              span_count, payload_count
            ) VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, '{}', ?7, 0, 0)
            "#,
            params![
                snapshot_id,
                failure_id.as_str(),
                session.branch.id.as_str(),
                attempt.id.as_str(),
                "b".repeat(32),
                now,
                snapshot_digest,
            ],
        )
        .unwrap();
        tx.execute(
            r#"
            UPDATE branch_attempts
            SET status = 'completed', result_trace_id = ?1,
                result_snapshot_id = ?2, result_snapshot_digest = ?3,
                completed_at = ?4, updated_at = ?4, version = version + 1
            WHERE id = ?5
            "#,
            params![
                "b".repeat(32),
                snapshot_id,
                snapshot_digest,
                now,
                attempt.id.as_str(),
            ],
        )
        .unwrap();
        tx.commit().unwrap();
        drop(conn);

        let completed = db
            .read_experiment_session(GetExperimentSessionInput {
                failure_id: failure_id.clone(),
                session_id: session_id.clone(),
            })
            .unwrap()
            .unwrap();
        assert_eq!(completed.status, ExperimentSessionStatus::Completed);
        assert_eq!(completed.edited_breakpoint_count, 2);
        assert_eq!(completed.skipped_boundary_rule_ids.len(), 1);

        let promoted = db
            .promote_experiment_session_record(
                PromoteExperimentSessionInput {
                    session_id,
                    expected_version: completed.version,
                    title: None,
                },
                actor(),
            )
            .unwrap();
        assert_eq!(
            promoted.branch.intervention_mode,
            crate::branches::BranchInterventionMode::Compound
        );
        assert_eq!(promoted.branch.intervention_count, 2);
        assert_eq!(promoted.branch.skipped_boundary_count, 1);
        assert_eq!(db.read_branch_graph(&failure_id).unwrap().nodes.len(), 1);
    }

    #[test]
    fn guided_experiment_passes_through_between_selected_breakpoints() {
        let db = Db::open_in_memory().unwrap();
        let failure_id = seed_failure(&db, 'a');
        let mut later = rule();
        later.operation_name = "third".into();
        later.sequence_index = 2;
        later.baseline_span_id = "fedcba9876543210".into();
        let session_id =
            ExperimentSessionId::parse(crate::failures::generate_prefixed_id("experiment"))
                .unwrap();
        let session = db
            .create_experiment_session_record(
                CreateBranchInput {
                    failure_id,
                    parent_branch_id: None,
                    title: "Experiment · sparse breakpoints".into(),
                    hypothesis: "Pause twice".into(),
                    change_summary: None,
                    constants: json!({}),
                    boundary_rules: vec![rule(), later],
                },
                session_id,
                "Pause twice".into(),
                actor(),
            )
            .unwrap();
        let attempt = db
            .arm_branch_record(
                ArmBranchInput {
                    branch_id: session.branch.id,
                },
                actor(),
            )
            .unwrap();
        let trace_id = "a".repeat(32);
        db.conn
            .lock()
            .unwrap()
            .execute(
                r#"
                UPDATE branch_attempts
                SET status = 'replaying', bound_trace_id = ?1, prefix_cursor = 1
                WHERE id = ?2
                "#,
                params![trace_id, attempt.id.as_str()],
            )
            .unwrap();

        assert!(db
            .match_active_branch_boundary(
                MatchBranchBoundaryInput {
                    trace_id: trace_id.clone(),
                    sequence_index: 1,
                    operation_kind: OperationKind::Tool,
                    operation_name: "middle".into(),
                    operation_server: None,
                    agent_scope: Some("planner".into()),
                },
                actor(),
            )
            .unwrap()
            .is_none());
        assert_eq!(
            db.read_branch_attempt(&attempt.id)
                .unwrap()
                .unwrap()
                .prefix_cursor,
            1
        );
        let matched = db
            .match_active_branch_boundary(
                MatchBranchBoundaryInput {
                    trace_id,
                    sequence_index: 2,
                    operation_kind: OperationKind::Tool,
                    operation_name: "third".into(),
                    operation_server: None,
                    agent_scope: Some("planner".into()),
                },
                actor(),
            )
            .unwrap()
            .unwrap();
        assert_eq!(matched.rule.operation_name, "third");
        assert_eq!(matched.rule.role, BoundaryRole::Selected);
    }

    #[test]
    fn five_breakpoints_pause_and_promote_one_compound_branch_from_one_attempt() {
        let db = Db::open_in_memory().unwrap();
        let failure_id = seed_failure(&db, 'a');
        let rules = (0..5)
            .map(|index| {
                let mut boundary = rule();
                boundary.operation_name = format!("step_{}", index + 1);
                boundary.sequence_index = index;
                boundary.baseline_span_id = format!("{:016x}", index + 1);
                boundary.recorded_value = json!({"kind":"result","value":{"step":index + 1}});
                boundary
            })
            .collect::<Vec<_>>();
        let session_id =
            ExperimentSessionId::parse(crate::failures::generate_prefixed_id("experiment"))
                .unwrap();
        let session = db
            .create_experiment_session_record(
                CreateBranchInput {
                    failure_id: failure_id.clone(),
                    parent_branch_id: None,
                    title: "Experiment · five breakpoints".into(),
                    hypothesis: "Two ordered edits should recover the run".into(),
                    change_summary: None,
                    constants: json!({}),
                    boundary_rules: rules,
                },
                session_id.clone(),
                "Two ordered edits should recover the run".into(),
                actor(),
            )
            .unwrap();
        let attempt = db
            .arm_branch_record(
                ArmBranchInput {
                    branch_id: session.branch.id.clone(),
                },
                actor(),
            )
            .unwrap();
        let trace_id = "e".repeat(32);

        for index in 0..5 {
            let matched = db
                .match_active_branch_boundary(
                    MatchBranchBoundaryInput {
                        trace_id: trace_id.clone(),
                        sequence_index: index,
                        operation_kind: OperationKind::Tool,
                        operation_name: format!("step_{}", index + 1),
                        operation_server: None,
                        agent_scope: Some("planner".into()),
                    },
                    actor(),
                )
                .unwrap()
                .unwrap();
            let request_id = format!("five_breakpoints_{index}");
            let canonical = json!({
                "request_id": request_id,
                "sequence_index": index
            });
            let claim = db
                .reserve_control_claim(
                    ReserveControlClaimInput {
                        attempt_id: attempt.id.clone(),
                        request_id: request_id.clone(),
                        canonical_request: canonical.clone(),
                        expires_at: "2099-07-26T00:00:10.000Z".into(),
                    },
                    actor(),
                )
                .unwrap();
            let occurrence = db
                .register_control_occurrence(
                    RegisterOccurrenceInput {
                        claim_id: claim.id,
                        claim_token: claim.claim_token,
                        attempt_id: attempt.id.clone(),
                        boundary_rule_id: matched.rule.id,
                        request_id,
                        canonical_request: canonical,
                        trace_id: trace_id.clone(),
                        runtime_span_id: format!("{:016x}", index + 100),
                        parent_runtime_span_id: None,
                        sequence_index: index,
                        current_value: json!({
                            "kind":"result",
                            "value":{"step":index + 1}
                        }),
                    },
                    actor(),
                )
                .unwrap();
            let edited = matches!(index, 1 | 3);
            if index == 2 {
                let error = db
                    .submit_branch_decision(
                        SubmitDecisionInput {
                            occurrence_id: occurrence.id.clone(),
                            kind: DecisionKind::Return,
                            provenance: Some(Provenance::Recorded),
                            payload: occurrence.recorded_value.clone(),
                        },
                        actor(),
                    )
                    .unwrap_err();
                assert_eq!(
                    error.code,
                    crate::failures::FailureErrorCode::ValidationError
                );
            }
            let decision = db
                .submit_branch_decision(
                    SubmitDecisionInput {
                        occurrence_id: occurrence.id.clone(),
                        kind: DecisionKind::Return,
                        provenance: Some(if edited {
                            Provenance::Edited
                        } else if index > 1 {
                            Provenance::Live
                        } else {
                            Provenance::Recorded
                        }),
                        payload: if edited {
                            json!({"kind":"result","value":{"step":index + 100}})
                        } else if index > 1 {
                            occurrence.current_value.clone()
                        } else {
                            occurrence.recorded_value.clone()
                        },
                    },
                    actor(),
                )
                .unwrap();
            db.acknowledge_branch_decision(
                AcknowledgeDecisionInput {
                    occurrence_id: occurrence.id,
                    decision_id: decision.id,
                },
                actor(),
            )
            .unwrap();

            let current = db.read_branch_attempt(&attempt.id).unwrap().unwrap();
            assert_eq!(current.prefix_cursor, index + 1);
            assert_eq!(
                current.status,
                if index >= 1 {
                    BranchAttemptStatus::RunningLive
                } else {
                    BranchAttemptStatus::Replaying
                }
            );
        }

        let now = "2026-07-26T00:02:00.000Z";
        let snapshot_id = crate::failures::generate_prefixed_id("branch_snapshot");
        let snapshot_digest = "f".repeat(64);
        let mut conn = db.conn.lock().unwrap();
        let tx = conn.transaction().unwrap();
        tx.execute(
            r#"
            INSERT INTO branch_execution_snapshots (
              id, failure_id, branch_id, attempt_id, source_trace_id,
              schema_version, captured_at, canonical_json, digest_sha256,
              span_count, payload_count
            ) VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, '{}', ?7, 0, 0)
            "#,
            params![
                snapshot_id,
                failure_id.as_str(),
                session.branch.id.as_str(),
                attempt.id.as_str(),
                trace_id,
                now,
                snapshot_digest,
            ],
        )
        .unwrap();
        tx.execute(
            r#"
            UPDATE branch_attempts
            SET status = 'completed', result_trace_id = ?1,
                result_snapshot_id = ?2, result_snapshot_digest = ?3,
                completed_at = ?4, updated_at = ?4, version = version + 1
            WHERE id = ?5
            "#,
            params![
                trace_id,
                snapshot_id,
                snapshot_digest,
                now,
                attempt.id.as_str(),
            ],
        )
        .unwrap();
        tx.commit().unwrap();
        drop(conn);

        let completed = db
            .read_experiment_session(GetExperimentSessionInput {
                failure_id,
                session_id: session_id.clone(),
            })
            .unwrap()
            .unwrap();
        assert_eq!(completed.status, ExperimentSessionStatus::Completed);
        assert_eq!(completed.selected_breakpoint_count, 5);
        assert_eq!(completed.edited_breakpoint_count, 2);
        assert!(completed.skipped_boundary_rule_ids.is_empty());

        let promoted = db
            .promote_experiment_session_record(
                PromoteExperimentSessionInput {
                    session_id,
                    expected_version: completed.version,
                    title: None,
                },
                actor(),
            )
            .unwrap();
        assert_eq!(
            promoted.branch.intervention_mode,
            crate::branches::BranchInterventionMode::Compound
        );
        assert_eq!(promoted.branch.intervention_count, 2);
        assert_eq!(promoted.branch.skipped_boundary_count, 0);
    }

    fn v9_connection() -> rusqlite::Connection {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(super::super::MIGRATION_V1).unwrap();
        conn.execute_batch(super::super::MIGRATION_V2).unwrap();
        conn.execute_batch(super::super::MIGRATION_V3).unwrap();
        conn.execute_batch(super::super::MIGRATION_V4).unwrap();
        conn.execute_batch(super::super::MIGRATION_V5).unwrap();
        conn.execute_batch(super::super::MIGRATION_V6).unwrap();
        conn.execute_batch(super::super::MIGRATION_V7).unwrap();
        conn.execute_batch(super::super::failures::MIGRATION_V8)
            .unwrap();
        conn.execute_batch(super::super::reproductions::MIGRATION_V9)
            .unwrap();
        conn
    }

    fn complete_parent_snapshot(db: &Db, branch_id: &str, failure_id: &str) -> String {
        let attempt_id = crate::failures::generate_prefixed_id("branch_attempt");
        let snapshot_id = crate::failures::generate_prefixed_id("branch_snapshot");
        let canonical = json!({
            "schema": BRANCH_SNAPSHOT_SCHEMA,
            "schemaVersion": 1,
            "trace": {},
            "spans": [{}],
            "payloads": [],
        });
        let digest = digest_json(&canonical, "test_snapshot_digest").unwrap();
        let conn = db.conn.lock().unwrap();
        conn.execute(
            r#"
            INSERT INTO branch_attempts (
              id, branch_id, attempt_number, status, protocol_version,
              result_trace_id, result_snapshot_id, result_snapshot_digest,
              version, created_at, updated_at, completed_at
            ) VALUES (
              ?1, ?2, 1, 'completed', 1, 'result-trace', ?3, ?4, 1,
              '2026-07-26T00:01:00.000Z',
              '2026-07-26T00:02:00.000Z',
              '2026-07-26T00:02:00.000Z'
            )
            "#,
            params![attempt_id, branch_id, snapshot_id, digest],
        )
        .unwrap();
        conn.execute(
            r#"
            INSERT INTO branch_execution_snapshots (
              id, failure_id, branch_id, attempt_id, source_trace_id,
              schema_version, captured_at, canonical_json, digest_sha256,
              span_count, payload_count
            ) VALUES (
              ?1, ?2, ?3, ?4, 'result-trace', 1,
              '2026-07-26T00:02:00.000Z', ?5, ?6, 1, 0
            )
            "#,
            params![
                snapshot_id,
                failure_id,
                branch_id,
                attempt_id,
                serde_json::to_string(&canonical).unwrap(),
                digest
            ],
        )
        .unwrap();
        digest
    }

    #[test]
    fn creates_root_siblings_and_a_nested_child_with_frozen_baselines() {
        let path = std::env::temp_dir().join(format!(
            "debrix-branch-lineage-restart-{}-{}.db",
            std::process::id(),
            crate::failures::generate_prefixed_id("test")
        ));
        let _ = std::fs::remove_file(&path);
        let db = Db::open(&path).unwrap();
        let failure_id = seed_failure(&db, 'a');

        let first = db
            .create_branch_record(input(failure_id.clone(), None, "First"), actor())
            .unwrap();
        let sibling = db
            .create_branch_record(input(failure_id.clone(), None, "Sibling"), actor())
            .unwrap();

        assert_eq!(first.depth, 1);
        assert_eq!(sibling.depth, 1);
        assert_eq!(first.baseline_snapshot_id, sibling.baseline_snapshot_id);
        assert_eq!(first.baseline_digest, "a".repeat(64));

        let parent_digest = complete_parent_snapshot(&db, first.id.as_str(), failure_id.as_str());
        let nested = db
            .create_branch_record(
                input(failure_id.clone(), Some(first.id.clone()), "Nested"),
                actor(),
            )
            .unwrap();

        assert_eq!(nested.depth, 2);
        assert_eq!(nested.parent_branch_id, Some(first.id.clone()));
        assert_eq!(nested.baseline_digest, parent_digest);

        drop(db);
        let db = Db::open(&path).unwrap();
        let graph = db.read_branch_graph(&failure_id).unwrap();
        assert_eq!(graph.nodes.len(), 3);
        assert!(graph.nodes.iter().any(|node| node.branch.id == first.id));
        assert!(graph.nodes.iter().any(|node| node.branch.id == sibling.id));
        let nested_node = graph
            .nodes
            .iter()
            .find(|node| node.branch.id == nested.id)
            .unwrap();
        assert_eq!(
            nested_node.compare_to_parent_snapshot_id,
            nested.baseline_snapshot_id
        );
        assert_eq!(
            nested_node.compare_to_original_snapshot_id,
            graph.original_snapshot_id
        );
        {
            let conn = db.conn.lock().unwrap();
            assert!(conn
                .execute(
                    r#"
                    UPDATE failure_branches
                    SET parent_branch_id = ?1, depth = 3,
                        baseline_kind = 'branch_result'
                    WHERE id = ?2
                    "#,
                    params![nested.id.as_str(), first.id.as_str()],
                )
                .is_err());
        }
        drop(db);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn migration_v10_preserves_v9_activity_and_rolls_back_as_one_unit() {
        let failure_id = FailureId::generate();
        let mut conn = v9_connection();
        conn.execute(
            r#"
            INSERT INTO failures (
              id, title, status, version, created_at, updated_at, last_activity_at
            ) VALUES (
              ?1, 'Legacy', 'investigating', 1,
              '2026-07-26T00:00:00.000Z',
              '2026-07-26T00:00:00.000Z',
              '2026-07-26T00:00:00.000Z'
            )
            "#,
            params![failure_id.as_str()],
        )
        .unwrap();
        conn.execute(
            r#"
            INSERT INTO failure_activity (
              id, failure_id, sequence, event_kind, subject_type, subject_id,
              before_json, after_json, actor_kind, actor_label, occurred_at
            ) VALUES (
              'activity_legacy', ?1, 1, 'failure_created', 'failure', ?1,
              NULL, '{}', 'system', 'Migration',
              '2026-07-26T00:00:00.000Z'
            )
            "#,
            params![failure_id.as_str()],
        )
        .unwrap();
        let tx = conn.transaction().unwrap();
        tx.execute_batch(MIGRATION_V10).unwrap();
        tx.commit().unwrap();
        let activity_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM failure_activity WHERE id = 'activity_legacy'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(activity_count, 1);
        let activity_sql: String = conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'failure_activity'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(activity_sql.contains("branch_attempt_completed"));

        let mut rollback = v9_connection();
        let tx = rollback.transaction().unwrap();
        let invalid = format!("{MIGRATION_V10}\nTHIS IS NOT SQL;");
        assert!(tx.execute_batch(&invalid).is_err());
        drop(tx);
        let branch_tables: i64 = rollback
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'failure_branches'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(branch_tables, 0);
        let old_activity_sql: String = rollback
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'failure_activity'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(!old_activity_sql.contains("branch_attempt_completed"));
    }

    #[test]
    fn invalid_parentage_and_boundary_shape_leave_no_rows() {
        let db = Db::open_in_memory().unwrap();
        let first_failure = seed_failure(&db, 'a');
        let second_failure = seed_failure(&db, 'c');
        let parent = db
            .create_branch_record(input(first_failure.clone(), None, "Parent"), actor())
            .unwrap();
        let before = db.branch_count().unwrap();

        let error = db
            .create_branch_record(
                input(
                    second_failure.clone(),
                    Some(parent.id.clone()),
                    "Cross failure",
                ),
                actor(),
            )
            .unwrap_err();
        assert_eq!(error.code, FailureErrorCode::InvalidParent);
        assert_eq!(db.branch_count().unwrap(), before);

        let error = db
            .create_branch_record(input(first_failure, Some(parent.id), "Incomplete"), actor())
            .unwrap_err();
        assert!(matches!(
            error.code,
            FailureErrorCode::InvalidParent | FailureErrorCode::ParentNotComplete
        ));
        assert_eq!(db.branch_count().unwrap(), before);

        let mut duplicate = input(second_failure, None, "Duplicate");
        duplicate.boundary_rules.push(rule());
        let error = db.create_branch_record(duplicate, actor()).unwrap_err();
        assert_eq!(error.code, FailureErrorCode::ValidationError);
        assert_eq!(db.branch_count().unwrap(), before);
    }

    #[test]
    fn one_active_attempt_and_closed_transitions_are_transactional() {
        let db = Db::open_in_memory().unwrap();
        let failure_id = seed_failure(&db, 'a');
        let first = db
            .create_branch_record(input(failure_id.clone(), None, "First"), actor())
            .unwrap();
        let second = db
            .create_branch_record(input(failure_id, None, "Second"), actor())
            .unwrap();

        let armed = db
            .arm_branch_record(
                ArmBranchInput {
                    branch_id: first.id,
                },
                actor(),
            )
            .unwrap();
        assert_eq!(armed.status, BranchAttemptStatus::Armed);
        assert_eq!(armed.attempt_number, 1);

        let conflict = db
            .arm_branch_record(
                ArmBranchInput {
                    branch_id: second.id.clone(),
                },
                actor(),
            )
            .unwrap_err();
        assert_eq!(conflict.code, FailureErrorCode::BranchAlreadyActive);

        let before_version = armed.version;
        let invalid = db
            .transition_branch_attempt_record(
                TransitionBranchAttemptInput {
                    attempt_id: armed.id.clone(),
                    expected_version: before_version,
                    next_status: BranchAttemptStatus::Completed,
                    bound_trace_id: None,
                    failure_code: None,
                    failure_message: None,
                },
                actor(),
            )
            .unwrap_err();
        assert_eq!(invalid.code, FailureErrorCode::InvalidTransition);
        assert_eq!(
            db.read_branch_attempt(&armed.id).unwrap().unwrap().version,
            before_version
        );

        let cancelled = db
            .transition_branch_attempt_record(
                TransitionBranchAttemptInput {
                    attempt_id: armed.id,
                    expected_version: before_version,
                    next_status: BranchAttemptStatus::Cancelled,
                    bound_trace_id: None,
                    failure_code: None,
                    failure_message: None,
                },
                actor(),
            )
            .unwrap();
        assert_eq!(cancelled.status, BranchAttemptStatus::Cancelled);
        assert!(cancelled.completed_at.is_some());

        let retry = db
            .arm_branch_record(
                ArmBranchInput {
                    branch_id: second.id,
                },
                actor(),
            )
            .unwrap();
        assert_eq!(retry.status, BranchAttemptStatus::Armed);
    }

    #[test]
    fn duplicate_create_and_arm_are_atomic_under_concurrent_delivery() {
        let db = Db::open_in_memory().unwrap();
        let failure_id = seed_failure(&db, 'a');
        let create = input(failure_id, None, "Concurrent duplicate");
        let create_barrier = std::sync::Arc::new(std::sync::Barrier::new(3));
        let create_handles = (0..2)
            .map(|_| {
                let db = db.clone();
                let create = create.clone();
                let barrier = create_barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    db.create_branch_record(create, actor()).unwrap()
                })
            })
            .collect::<Vec<_>>();
        create_barrier.wait();
        let created = create_handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(created[0].id, created[1].id);
        assert_eq!(db.branch_count().unwrap(), 1);

        let arm_barrier = std::sync::Arc::new(std::sync::Barrier::new(3));
        let arm_handles = (0..2)
            .map(|_| {
                let db = db.clone();
                let branch_id = created[0].id.clone();
                let barrier = arm_barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    db.arm_branch_record(ArmBranchInput { branch_id }, actor())
                        .unwrap()
                })
            })
            .collect::<Vec<_>>();
        arm_barrier.wait();
        let armed = arm_handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(armed[0].id, armed[1].id);
        assert_eq!(armed[0].attempt_number, 1);
        let attempt_count: i64 = db
            .conn
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM branch_attempts", [], |row| row.get(0))
            .unwrap();
        assert_eq!(attempt_count, 1);
    }

    #[test]
    fn frozen_prefix_and_selected_boundary_advance_one_durable_cursor() {
        let db = Db::open_in_memory().unwrap();
        let failure_id = seed_failure(&db, 'a');
        let mut create = input(failure_id.clone(), None, "Prefix");
        let mut frozen = rule();
        frozen.role = BoundaryRole::Frozen;
        frozen.operation_name = "first".into();
        frozen.sequence_index = 0;
        frozen.baseline_span_id = "0000000000000001".into();
        frozen.recorded_value = json!({"kind":"result","value":{"step":1}});
        let mut selected = rule();
        selected.operation_name = "second".into();
        selected.sequence_index = 1;
        selected.baseline_span_id = "0000000000000002".into();
        selected.recorded_value = json!({"kind":"result","value":{"step":2}});
        create.boundary_rules = vec![frozen, selected];
        let branch = db.create_branch_record(create, actor()).unwrap();
        let attempt = db
            .arm_branch_record(
                ArmBranchInput {
                    branch_id: branch.id.clone(),
                },
                actor(),
            )
            .unwrap();
        let trace_id = "a".repeat(32);

        let first = db
            .match_active_branch_boundary(
                MatchBranchBoundaryInput {
                    trace_id: trace_id.clone(),
                    sequence_index: 0,
                    operation_kind: OperationKind::Tool,
                    operation_name: "first".into(),
                    operation_server: None,
                    agent_scope: Some("planner".into()),
                },
                actor(),
            )
            .unwrap()
            .unwrap();
        assert_eq!(first.rule.role, BoundaryRole::Frozen);
        let canonical = json!({"request_id":"prefix_0","sequence_index":0});
        let claim = db
            .reserve_control_claim(
                ReserveControlClaimInput {
                    attempt_id: attempt.id.clone(),
                    request_id: "prefix_0".into(),
                    canonical_request: canonical.clone(),
                    expires_at: "2099-07-26T00:00:10.000Z".into(),
                },
                actor(),
            )
            .unwrap();
        let occurrence = db
            .register_control_occurrence(
                RegisterOccurrenceInput {
                    claim_id: claim.id,
                    claim_token: claim.claim_token,
                    attempt_id: attempt.id.clone(),
                    boundary_rule_id: first.rule.id,
                    request_id: "prefix_0".into(),
                    canonical_request: canonical,
                    trace_id: trace_id.clone(),
                    runtime_span_id: "0000000000000010".into(),
                    parent_runtime_span_id: None,
                    sequence_index: 0,
                    current_value: json!({"input":1}),
                },
                actor(),
            )
            .unwrap();
        let decision = db
            .submit_branch_decision(
                SubmitDecisionInput {
                    occurrence_id: occurrence.id.clone(),
                    kind: DecisionKind::Return,
                    provenance: Some(Provenance::Recorded),
                    payload: occurrence.recorded_value.clone(),
                },
                actor(),
            )
            .unwrap();
        db.acknowledge_branch_decision(
            AcknowledgeDecisionInput {
                occurrence_id: occurrence.id,
                decision_id: decision.id,
            },
            actor(),
        )
        .unwrap();
        let replaying = db.read_branch_attempt(&attempt.id).unwrap().unwrap();
        assert_eq!(replaying.status, BranchAttemptStatus::Replaying);
        assert_eq!(replaying.prefix_cursor, 1);
        assert_eq!(replaying.bound_trace_id.as_deref(), Some(trace_id.as_str()));

        let second = db
            .match_active_branch_boundary(
                MatchBranchBoundaryInput {
                    trace_id: trace_id.clone(),
                    sequence_index: 1,
                    operation_kind: OperationKind::Tool,
                    operation_name: "second".into(),
                    operation_server: None,
                    agent_scope: Some("planner".into()),
                },
                actor(),
            )
            .unwrap()
            .unwrap();
        assert_eq!(second.rule.role, BoundaryRole::Selected);
        let canonical = json!({"request_id":"selected_1","sequence_index":1});
        let claim = db
            .reserve_control_claim(
                ReserveControlClaimInput {
                    attempt_id: attempt.id.clone(),
                    request_id: "selected_1".into(),
                    canonical_request: canonical.clone(),
                    expires_at: "2099-07-26T00:00:10.000Z".into(),
                },
                actor(),
            )
            .unwrap();
        let occurrence = db
            .register_control_occurrence(
                RegisterOccurrenceInput {
                    claim_id: claim.id,
                    claim_token: claim.claim_token,
                    attempt_id: attempt.id.clone(),
                    boundary_rule_id: second.rule.id,
                    request_id: "selected_1".into(),
                    canonical_request: canonical,
                    trace_id: trace_id.clone(),
                    runtime_span_id: "0000000000000011".into(),
                    parent_runtime_span_id: None,
                    sequence_index: 1,
                    current_value: json!({"input":2}),
                },
                actor(),
            )
            .unwrap();
        let decision = db
            .submit_branch_decision(
                SubmitDecisionInput {
                    occurrence_id: occurrence.id.clone(),
                    kind: DecisionKind::Return,
                    provenance: Some(Provenance::Edited),
                    payload: json!({"kind":"result","value":{"step":22}}),
                },
                actor(),
            )
            .unwrap();
        db.acknowledge_branch_decision(
            AcknowledgeDecisionInput {
                occurrence_id: occurrence.id,
                decision_id: decision.id,
            },
            actor(),
        )
        .unwrap();
        let live = db.read_branch_attempt(&attempt.id).unwrap().unwrap();
        assert_eq!(live.status, BranchAttemptStatus::RunningLive);
        assert_eq!(live.prefix_cursor, 2);
        assert!(db.is_running_live_branch_trace(&trace_id).unwrap());

        let audit = db.get_failure_audit_report(&failure_id).unwrap();
        assert!(audit.facts.iter().any(|fact| {
            fact.provenance == Some(AuditProvenance::Recorded)
                && fact.boundary_kind == Some(AuditBoundaryKind::Result)
                && fact.decision_kind.as_deref() == Some("return")
                && fact
                    .payload_digest
                    .as_ref()
                    .is_some_and(|value| value.len() == 64)
        }));
        assert!(audit.facts.iter().any(|fact| {
            fact.provenance == Some(AuditProvenance::Edited)
                && fact.boundary_kind == Some(AuditBoundaryKind::Result)
        }));
        assert!(audit.facts.iter().any(|fact| {
            fact.event_kind == "branch_attempt_running_live"
                && fact.provenance == Some(AuditProvenance::Live)
        }));
    }

    #[test]
    fn invalid_result_edit_stays_waiting_with_actionable_errors() {
        let db = Db::open_in_memory().unwrap();
        let failure_id = seed_failure(&db, 'a');
        let branch = db
            .create_branch_record(input(failure_id, None, "Invalid edit"), actor())
            .unwrap();
        let attempt = db
            .arm_branch_record(
                ArmBranchInput {
                    branch_id: branch.id.clone(),
                },
                actor(),
            )
            .unwrap();
        let canonical = json!({"request_id":"edit_0","sequence_index":0});
        let claim = db
            .reserve_control_claim(
                ReserveControlClaimInput {
                    attempt_id: attempt.id.clone(),
                    request_id: "edit_0".into(),
                    canonical_request: canonical.clone(),
                    expires_at: "2099-07-26T00:00:10.000Z".into(),
                },
                actor(),
            )
            .unwrap();
        let occurrence = db
            .register_control_occurrence(
                RegisterOccurrenceInput {
                    claim_id: claim.id,
                    claim_token: claim.claim_token,
                    attempt_id: attempt.id.clone(),
                    boundary_rule_id: branch.boundary_rules[0].id.clone(),
                    request_id: "edit_0".into(),
                    canonical_request: canonical,
                    trace_id: "a".repeat(32),
                    runtime_span_id: "0000000000000010".into(),
                    parent_runtime_span_id: None,
                    sequence_index: 0,
                    current_value: json!({"input":1}),
                },
                actor(),
            )
            .unwrap();
        let error = db
            .submit_branch_decision(
                SubmitDecisionInput {
                    occurrence_id: occurrence.id.clone(),
                    kind: DecisionKind::Return,
                    provenance: Some(Provenance::Edited),
                    payload: json!({"kind":"result","value":"wrong type"}),
                },
                actor(),
            )
            .unwrap_err();
        assert_eq!(error.code, FailureErrorCode::InvalidEdit);
        let waiting = db.read_control_occurrence(&occurrence.id).unwrap().unwrap();
        assert_eq!(waiting.state, OccurrenceState::Waiting);
        assert_eq!(
            db.read_branch_attempt(&attempt.id).unwrap().unwrap().status,
            BranchAttemptStatus::Waiting
        );
        assert!(waiting
            .validation_errors
            .iter()
            .any(|message| message.contains("JSON object")));

        let decision = db
            .submit_branch_decision(
                SubmitDecisionInput {
                    occurrence_id: occurrence.id.clone(),
                    kind: DecisionKind::Return,
                    provenance: Some(Provenance::Edited),
                    payload: json!({"kind":"result","value":{"answer":42}}),
                },
                actor(),
            )
            .unwrap();
        assert_eq!(decision.provenance, Some(Provenance::Edited));
        assert!(db
            .read_control_occurrence(&occurrence.id)
            .unwrap()
            .unwrap()
            .validation_errors
            .is_empty());
    }

    #[test]
    fn input_edit_validates_shape_and_kind_before_committing_invoke() {
        let path = std::env::temp_dir().join(format!(
            "debrix-input-edit-restart-{}-{}.db",
            std::process::id(),
            crate::failures::generate_prefixed_id("test")
        ));
        let _ = std::fs::remove_file(&path);
        let db = Db::open(&path).unwrap();
        let failure_id = seed_failure(&db, 'a');
        let mut create = input(failure_id, None, "Input edit");
        let mut selected = rule();
        selected.boundary_kind = BoundaryKind::Input;
        selected.recorded_value = json!({"query":"recorded","limit":1});
        selected.descriptor = json!({
            "schemaVersion": 1,
            "operationKind": "tool",
            "jsonKind": "object",
            "parameters": [
                {
                    "name": "query",
                    "kind": "positional_or_keyword",
                    "required": true,
                    "hasDefault": false,
                    "editable": true,
                    "jsonKind": "string",
                    "pythonType": "builtins.str"
                },
                {
                    "name": "limit",
                    "kind": "keyword_only",
                    "required": false,
                    "hasDefault": true,
                    "editable": true,
                    "jsonKind": "number",
                    "pythonType": "builtins.int"
                }
            ],
            "jsonSchema": {
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "enum": ["recorded", "edited"]
                    },
                    "limit": {"type": "integer"}
                },
                "required": ["query", "limit"],
                "additionalProperties": false
            }
        });
        create.boundary_rules = vec![selected];
        let branch = db.create_branch_record(create, actor()).unwrap();
        let attempt = db
            .arm_branch_record(
                ArmBranchInput {
                    branch_id: branch.id.clone(),
                },
                actor(),
            )
            .unwrap();
        let canonical = json!({"request_id":"input_0","sequence_index":0});
        let claim = db
            .reserve_control_claim(
                ReserveControlClaimInput {
                    attempt_id: attempt.id.clone(),
                    request_id: "input_0".into(),
                    canonical_request: canonical.clone(),
                    expires_at: "2099-07-26T00:00:10.000Z".into(),
                },
                actor(),
            )
            .unwrap();
        let occurrence = db
            .register_control_occurrence(
                RegisterOccurrenceInput {
                    claim_id: claim.id,
                    claim_token: claim.claim_token,
                    attempt_id: attempt.id.clone(),
                    boundary_rule_id: branch.boundary_rules[0].id.clone(),
                    request_id: "input_0".into(),
                    canonical_request: canonical,
                    trace_id: "a".repeat(32),
                    runtime_span_id: "0000000000000010".into(),
                    parent_runtime_span_id: None,
                    sequence_index: 0,
                    current_value: json!({"query":"recorded","limit":1}),
                },
                actor(),
            )
            .unwrap();

        for (payload, expected) in [
            (
                json!({"query":"edited"}),
                "input keys must exactly match editable parameters",
            ),
            (
                json!({"query":"edited","limit":"many"}),
                "input parameter limit must remain JSON number",
            ),
            (
                json!({"query":"forbidden","limit":2}),
                "input.query must match the captured enum",
            ),
        ] {
            let error = db
                .submit_branch_decision(
                    SubmitDecisionInput {
                        occurrence_id: occurrence.id.clone(),
                        kind: DecisionKind::Invoke,
                        provenance: Some(Provenance::Edited),
                        payload,
                    },
                    actor(),
                )
                .unwrap_err();
            assert_eq!(error.code, FailureErrorCode::InvalidEdit);
            assert!(db
                .read_control_occurrence(&occurrence.id)
                .unwrap()
                .unwrap()
                .validation_errors
                .iter()
                .any(|message| message == expected));
        }

        drop(db);
        let reopened = Db::open(&path).unwrap();
        let restored = reopened
            .read_control_occurrence(&occurrence.id)
            .unwrap()
            .unwrap();
        assert_eq!(restored.state, OccurrenceState::Waiting);
        assert_eq!(restored.validation_errors.len(), 1);
        assert_eq!(
            restored.validation_errors[0],
            "input.query must match the captured enum"
        );

        let decision = reopened
            .submit_branch_decision(
                SubmitDecisionInput {
                    occurrence_id: occurrence.id.clone(),
                    kind: DecisionKind::Invoke,
                    provenance: Some(Provenance::Edited),
                    payload: json!({"query":"edited","limit":2}),
                },
                actor(),
            )
            .unwrap();
        assert_eq!(decision.kind, DecisionKind::Invoke);
        assert_eq!(decision.provenance, Some(Provenance::Edited));
        assert_eq!(
            reopened
                .read_control_occurrence(&occurrence.id)
                .unwrap()
                .unwrap()
                .state,
            OccurrenceState::Decided
        );
        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn llm_decision_validators_preserve_roles_and_recursive_response_shape() {
        let occurrence = BreakpointOccurrence {
            id: OccurrenceId::parse(crate::failures::generate_prefixed_id("occurrence")).unwrap(),
            attempt_id: BranchAttemptId::parse(crate::failures::generate_prefixed_id(
                "branch_attempt",
            ))
            .unwrap(),
            boundary_rule_id: "rule_llm".into(),
            request_id: "request_llm".into(),
            request_hash: "a".repeat(64),
            runtime_span_id: "1".repeat(16),
            parent_runtime_span_id: None,
            sequence_index: 0,
            state: OccurrenceState::Waiting,
            recorded_value: json!({
                "messages": [
                    {"role":"developer","content":"Use tools","metadata":{"priority":2}},
                    {
                        "role":"assistant",
                        "content":"",
                        "tool_calls":[{"id":"call_1","arguments":{"limit":2}}]
                    }
                ]
            }),
            current_value: json!({}),
            descriptor: json!({}),
            validation_errors: Vec::new(),
            registered_at: "2026-07-26T00:00:00.000Z".into(),
            waiting_at: Some("2026-07-26T00:00:00.000Z".into()),
            decided_at: None,
            delivered_at: None,
        };
        let valid_messages = json!({
            "messages": [
                {"role":"developer","content":"Use approved tools","metadata":{"priority":3}},
                {
                    "role":"assistant",
                    "content":"Calling lookup",
                    "tool_calls":[{"id":"call_2","arguments":{"limit":3}}]
                }
            ]
        });
        assert!(
            validate_messages_value(&occurrence, Some(Provenance::Edited), &valid_messages)
                .is_empty()
        );

        let mut wrong_role = valid_messages.clone();
        wrong_role["messages"][0]["role"] = Value::String("system".into());
        assert!(
            validate_messages_value(&occurrence, Some(Provenance::Edited), &wrong_role)
                .iter()
                .any(|error| error == "messages[0].role must remain developer")
        );

        let mut wrong_shape = valid_messages;
        wrong_shape["messages"][1]["tool_calls"][0]["arguments"]["limit"] =
            Value::String("three".into());
        assert!(validate_messages_value(
            &occurrence,
            Some(Provenance::Edited),
            &wrong_shape
        )
        .iter()
        .any(|error| {
            error
                == "messages input.messages[1].tool_calls[0].arguments.limit must remain JSON number"
        }));

        let mut output_occurrence = occurrence;
        output_occurrence.recorded_value = json!({
            "kind":"result",
            "value":{
                "content":"recorded",
                "model":"provider",
                "usage":{"input_tokens":2,"output_tokens":3},
                "metadata":{"finish_reason":"stop"}
            }
        });
        let valid_output = json!({
            "kind":"result",
            "value":{
                "content":"edited",
                "model":"provider",
                "usage":{"input_tokens":2,"output_tokens":4},
                "metadata":{"finish_reason":"length"}
            }
        });
        assert!(validate_model_output_value(
            &output_occurrence,
            Some(Provenance::Edited),
            &valid_output
        )
        .is_empty());
        let mut wrong_output = valid_output;
        wrong_output["value"]["usage"]["output_tokens"] = Value::String("four".into());
        assert!(validate_model_output_value(
            &output_occurrence,
            Some(Provenance::Edited),
            &wrong_output
        )
        .iter()
        .any(|error| { error == "model output.usage.output_tokens must remain JSON number" }));
    }

    #[test]
    fn invalid_llm_message_edit_remains_waiting_across_restart() {
        let path = std::env::temp_dir().join(format!(
            "debrix-llm-edit-restart-{}-{}.db",
            std::process::id(),
            crate::failures::generate_prefixed_id("test")
        ));
        let _ = std::fs::remove_file(&path);
        let db = Db::open(&path).unwrap();
        let failure_id = seed_failure(&db, 'a');
        let mut create = input(failure_id, None, "LLM message edit");
        let mut selected = rule();
        selected.boundary_kind = BoundaryKind::Messages;
        selected.operation_kind = OperationKind::Llm;
        selected.operation_name = "complete".into();
        selected.recorded_value = json!({
            "messages": [
                {"role":"developer","content":"Use tools","metadata":{"priority":2}},
                {
                    "role":"assistant",
                    "content":"",
                    "tool_calls":[{"id":"call_1","arguments":{"limit":2}}]
                }
            ]
        });
        selected.descriptor = json!({
            "schemaVersion": 1,
            "operationKind": "llm",
            "jsonKind": "object",
            "parameters": [{
                "name": "messages",
                "kind": "sequence",
                "jsonKind": "array",
                "pythonType": "builtins.list"
            }]
        });
        create.boundary_rules = vec![selected];
        let branch = db.create_branch_record(create, actor()).unwrap();
        let attempt = db
            .arm_branch_record(
                ArmBranchInput {
                    branch_id: branch.id.clone(),
                },
                actor(),
            )
            .unwrap();
        let canonical = json!({"request_id":"llm_0","sequence_index":0});
        let claim = db
            .reserve_control_claim(
                ReserveControlClaimInput {
                    attempt_id: attempt.id.clone(),
                    request_id: "llm_0".into(),
                    canonical_request: canonical.clone(),
                    expires_at: "2099-07-26T00:00:10.000Z".into(),
                },
                actor(),
            )
            .unwrap();
        let occurrence = db
            .register_control_occurrence(
                RegisterOccurrenceInput {
                    claim_id: claim.id,
                    claim_token: claim.claim_token,
                    attempt_id: attempt.id,
                    boundary_rule_id: branch.boundary_rules[0].id.clone(),
                    request_id: "llm_0".into(),
                    canonical_request: canonical,
                    trace_id: "a".repeat(32),
                    runtime_span_id: "0000000000000010".into(),
                    parent_runtime_span_id: None,
                    sequence_index: 0,
                    current_value: branch.boundary_rules[0].recorded_value.clone(),
                },
                actor(),
            )
            .unwrap();
        let invalid = json!({
            "messages": [
                {"role":"system","content":"Use approved tools","metadata":{"priority":3}},
                {
                    "role":"assistant",
                    "content":"Calling lookup",
                    "tool_calls":[{"id":"call_2","arguments":{"limit":3}}]
                }
            ]
        });
        let error = db
            .submit_branch_decision(
                SubmitDecisionInput {
                    occurrence_id: occurrence.id.clone(),
                    kind: DecisionKind::Invoke,
                    provenance: Some(Provenance::Edited),
                    payload: invalid,
                },
                actor(),
            )
            .unwrap_err();
        assert_eq!(error.code, FailureErrorCode::InvalidEdit);
        drop(db);

        let reopened = Db::open(&path).unwrap();
        let restored = reopened
            .read_control_occurrence(&occurrence.id)
            .unwrap()
            .unwrap();
        assert_eq!(restored.state, OccurrenceState::Waiting);
        assert_eq!(
            restored.validation_errors,
            vec!["messages[0].role must remain developer"]
        );
        reopened
            .submit_branch_decision(
                SubmitDecisionInput {
                    occurrence_id: occurrence.id.clone(),
                    kind: DecisionKind::Invoke,
                    provenance: Some(Provenance::Edited),
                    payload: json!({
                        "messages": [
                            {
                                "role":"developer",
                                "content":"Use approved tools",
                                "metadata":{"priority":3}
                            },
                            {
                                "role":"assistant",
                                "content":"Calling lookup",
                                "tool_calls":[{"id":"call_2","arguments":{"limit":3}}]
                            }
                        ]
                    }),
                },
                actor(),
            )
            .unwrap();
        assert_eq!(
            reopened
                .read_control_occurrence(&occurrence.id)
                .unwrap()
                .unwrap()
                .state,
            OccurrenceState::Decided
        );
        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn bound_prefix_mismatch_fails_closed() {
        let db = Db::open_in_memory().unwrap();
        let failure_id = seed_failure(&db, 'a');
        let mut create = input(failure_id, None, "Mismatch");
        let mut frozen = rule();
        frozen.role = BoundaryRole::Frozen;
        frozen.operation_name = "first".into();
        let mut selected = rule();
        selected.operation_name = "second".into();
        selected.sequence_index = 1;
        selected.baseline_span_id = "0000000000000002".into();
        create.boundary_rules = vec![frozen, selected];
        let branch = db.create_branch_record(create, actor()).unwrap();
        let armed = db
            .arm_branch_record(
                ArmBranchInput {
                    branch_id: branch.id,
                },
                actor(),
            )
            .unwrap();
        let trace_id = "a".repeat(32);
        db.transition_branch_attempt_record(
            TransitionBranchAttemptInput {
                attempt_id: armed.id.clone(),
                expected_version: armed.version,
                next_status: BranchAttemptStatus::Replaying,
                bound_trace_id: Some(trace_id.clone()),
                failure_code: None,
                failure_message: None,
            },
            actor(),
        )
        .unwrap();
        let error = db
            .match_active_branch_boundary(
                MatchBranchBoundaryInput {
                    trace_id,
                    sequence_index: 0,
                    operation_kind: OperationKind::Tool,
                    operation_name: "unexpected".into(),
                    operation_server: None,
                    agent_scope: Some("planner".into()),
                },
                actor(),
            )
            .unwrap_err();
        assert_eq!(error.code, FailureErrorCode::ExecutionMismatch);
        let failed = db.read_branch_attempt(&armed.id).unwrap().unwrap();
        assert_eq!(failed.status, BranchAttemptStatus::Failed);
        assert_eq!(failed.failure_code.as_deref(), Some("execution_mismatch"));
    }

    #[test]
    fn every_active_control_state_and_terminal_failure_survives_restart() {
        let path = std::env::temp_dir().join(format!(
            "debrix-branch-state-restart-{}-{}.db",
            std::process::id(),
            crate::failures::generate_prefixed_id("test")
        ));
        let _ = std::fs::remove_file(&path);
        let db = Db::open(&path).unwrap();
        let failure_id = seed_failure(&db, 'a');
        let branch = db
            .create_branch_record(
                input(failure_id.clone(), None, "State restart matrix"),
                actor(),
            )
            .unwrap();
        let attempt = db
            .arm_branch_record(
                ArmBranchInput {
                    branch_id: branch.id.clone(),
                },
                actor(),
            )
            .unwrap();
        drop(db);

        let db = Db::open(&path).unwrap();
        assert_eq!(
            db.read_branch_attempt(&attempt.id).unwrap().unwrap().status,
            BranchAttemptStatus::Armed
        );
        let trace_id = "a".repeat(32);
        db.transition_branch_attempt_record(
            TransitionBranchAttemptInput {
                attempt_id: attempt.id.clone(),
                expected_version: attempt.version,
                next_status: BranchAttemptStatus::Replaying,
                bound_trace_id: Some(trace_id.clone()),
                failure_code: None,
                failure_message: None,
            },
            actor(),
        )
        .unwrap();
        drop(db);

        let db = Db::open(&path).unwrap();
        assert_eq!(
            db.read_branch_attempt(&attempt.id).unwrap().unwrap().status,
            BranchAttemptStatus::Replaying
        );
        let matched = db
            .match_active_branch_boundary(
                MatchBranchBoundaryInput {
                    trace_id: trace_id.clone(),
                    sequence_index: 0,
                    operation_kind: OperationKind::Tool,
                    operation_name: "lookup".into(),
                    operation_server: None,
                    agent_scope: Some("planner".into()),
                },
                actor(),
            )
            .unwrap()
            .unwrap();
        let canonical_request = json!({
            "request_id": "restart_matrix_0",
            "trace_id": trace_id,
            "operation": {"kind": "tool", "name": "lookup"}
        });
        let claim = db
            .reserve_control_claim(
                ReserveControlClaimInput {
                    attempt_id: attempt.id.clone(),
                    request_id: "restart_matrix_0".into(),
                    canonical_request: canonical_request.clone(),
                    expires_at: "2099-07-26T00:00:10.000Z".into(),
                },
                actor(),
            )
            .unwrap();
        let occurrence = db
            .register_control_occurrence(
                RegisterOccurrenceInput {
                    claim_id: claim.id,
                    claim_token: claim.claim_token,
                    attempt_id: attempt.id.clone(),
                    boundary_rule_id: matched.rule.id,
                    request_id: "restart_matrix_0".into(),
                    canonical_request,
                    trace_id: trace_id.clone(),
                    runtime_span_id: "0000000000000010".into(),
                    parent_runtime_span_id: None,
                    sequence_index: 0,
                    current_value: json!({"query":"current"}),
                },
                actor(),
            )
            .unwrap();
        drop(db);

        let db = Db::open(&path).unwrap();
        assert_eq!(
            db.read_branch_attempt(&attempt.id).unwrap().unwrap().status,
            BranchAttemptStatus::Waiting
        );
        assert_eq!(
            db.read_control_occurrence(&occurrence.id)
                .unwrap()
                .unwrap()
                .state,
            OccurrenceState::Waiting
        );
        let decision = db
            .submit_branch_decision(
                SubmitDecisionInput {
                    occurrence_id: occurrence.id.clone(),
                    kind: DecisionKind::Return,
                    provenance: Some(Provenance::Recorded),
                    payload: occurrence.recorded_value.clone(),
                },
                actor(),
            )
            .unwrap();
        drop(db);

        let db = Db::open(&path).unwrap();
        assert_eq!(
            db.read_control_occurrence(&occurrence.id)
                .unwrap()
                .unwrap()
                .state,
            OccurrenceState::Decided
        );
        assert_eq!(
            db.read_branch_decision(&occurrence.id).unwrap().unwrap().id,
            decision.id
        );
        db.acknowledge_branch_decision(
            AcknowledgeDecisionInput {
                occurrence_id: occurrence.id.clone(),
                decision_id: decision.id,
            },
            actor(),
        )
        .unwrap();
        drop(db);

        let db = Db::open(&path).unwrap();
        let running = db.read_branch_attempt(&attempt.id).unwrap().unwrap();
        assert_eq!(running.status, BranchAttemptStatus::RunningLive);
        assert_eq!(
            db.read_control_occurrence(&occurrence.id)
                .unwrap()
                .unwrap()
                .state,
            OccurrenceState::Delivered
        );
        db.transition_branch_attempt_record(
            TransitionBranchAttemptInput {
                attempt_id: attempt.id.clone(),
                expected_version: running.version,
                next_status: BranchAttemptStatus::Cancelled,
                bound_trace_id: None,
                failure_code: None,
                failure_message: None,
            },
            actor(),
        )
        .unwrap();
        drop(db);

        let db = Db::open(&path).unwrap();
        assert_eq!(
            db.read_branch_attempt(&attempt.id).unwrap().unwrap().status,
            BranchAttemptStatus::Cancelled
        );
        let mismatch = db
            .create_branch_record(
                input(failure_id, None, "Restarted terminal failure"),
                actor(),
            )
            .unwrap();
        let failed_attempt = db
            .arm_branch_record(
                ArmBranchInput {
                    branch_id: mismatch.id,
                },
                actor(),
            )
            .unwrap();
        db.transition_branch_attempt_record(
            TransitionBranchAttemptInput {
                attempt_id: failed_attempt.id.clone(),
                expected_version: failed_attempt.version,
                next_status: BranchAttemptStatus::Replaying,
                bound_trace_id: Some(trace_id.clone()),
                failure_code: None,
                failure_message: None,
            },
            actor(),
        )
        .unwrap();
        let mismatch_error = db
            .match_active_branch_boundary(
                MatchBranchBoundaryInput {
                    trace_id,
                    sequence_index: 0,
                    operation_kind: OperationKind::Tool,
                    operation_name: "unexpected".into(),
                    operation_server: None,
                    agent_scope: Some("planner".into()),
                },
                actor(),
            )
            .unwrap_err();
        assert_eq!(mismatch_error.code, FailureErrorCode::ExecutionMismatch);
        drop(db);

        let reopened = Db::open(&path).unwrap();
        let failed = reopened
            .read_branch_attempt(&failed_attempt.id)
            .unwrap()
            .unwrap();
        assert_eq!(failed.status, BranchAttemptStatus::Failed);
        assert_eq!(failed.failure_code.as_deref(), Some("execution_mismatch"));
        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn claimed_occurrence_and_first_decision_survive_restart() {
        let path = std::env::temp_dir().join(format!(
            "debrix-branch-restart-{}-{}.db",
            std::process::id(),
            crate::failures::generate_prefixed_id("test")
        ));
        let _ = std::fs::remove_file(&path);
        let db = Db::open(&path).unwrap();
        let failure_id = seed_failure(&db, 'a');
        let branch = db
            .create_branch_record(input(failure_id.clone(), None, "Restart"), actor())
            .unwrap();
        let attempt = db
            .arm_branch_record(
                ArmBranchInput {
                    branch_id: branch.id.clone(),
                },
                actor(),
            )
            .unwrap();
        let canonical_request = json!({
            "request_id": "control_request_123",
            "trace_id": "0123456789abcdef0123456789abcdef",
            "operation": {"kind": "tool", "name": "lookup"}
        });
        let claim = db
            .reserve_control_claim(
                ReserveControlClaimInput {
                    attempt_id: attempt.id.clone(),
                    request_id: "control_request_123".into(),
                    canonical_request: canonical_request.clone(),
                    expires_at: "2099-07-26T00:00:10.000Z".into(),
                },
                actor(),
            )
            .unwrap();
        {
            let conn = db.conn.lock().unwrap();
            let stored: String = conn
                .query_row(
                    "SELECT token_digest FROM branch_control_claims WHERE id = ?1",
                    params![claim.id.as_str()],
                    |row| row.get(0),
                )
                .unwrap();
            assert_ne!(stored, claim.claim_token);
            assert_eq!(stored.len(), 64);
        }

        let registration = RegisterOccurrenceInput {
            claim_id: claim.id,
            claim_token: claim.claim_token,
            attempt_id: attempt.id.clone(),
            boundary_rule_id: branch.boundary_rules[0].id.clone(),
            request_id: "control_request_123".into(),
            canonical_request,
            trace_id: "0123456789abcdef0123456789abcdef".into(),
            runtime_span_id: "0123456789abcdef".into(),
            parent_runtime_span_id: None,
            sequence_index: 0,
            current_value: json!({"answer": 0}),
        };
        let occurrence = db
            .register_control_occurrence(registration.clone(), actor())
            .unwrap();
        assert_eq!(occurrence.state, OccurrenceState::Waiting);
        assert_eq!(
            db.read_branch_attempt(&attempt.id).unwrap().unwrap().status,
            BranchAttemptStatus::Waiting
        );

        let mut unauthorized_retry = registration.clone();
        unauthorized_retry.claim_token = "claim_token_wrong".into();
        let unauthorized = db
            .register_control_occurrence(unauthorized_retry, actor())
            .unwrap_err();
        assert_eq!(unauthorized.code, FailureErrorCode::ControlConflict);

        let mut conflicting_request = registration;
        conflicting_request.canonical_request["operation"]["name"] =
            Value::String("different".into());
        let conflict = db
            .register_control_occurrence(conflicting_request, actor())
            .unwrap_err();
        assert_eq!(conflict.code, FailureErrorCode::ControlConflict);

        let decision_input = SubmitDecisionInput {
            occurrence_id: occurrence.id.clone(),
            kind: DecisionKind::Return,
            provenance: Some(Provenance::Edited),
            payload: json!({
                "kind": "result",
                "value": {"answer": 42}
            }),
        };
        let decision = db
            .submit_branch_decision(decision_input.clone(), actor())
            .unwrap();
        let duplicate = db.submit_branch_decision(decision_input, actor()).unwrap();
        assert_eq!(duplicate.id, decision.id);

        let conflicting_decision = db
            .submit_branch_decision(
                SubmitDecisionInput {
                    occurrence_id: occurrence.id.clone(),
                    kind: DecisionKind::Return,
                    provenance: Some(Provenance::Edited),
                    payload: json!({
                        "kind": "result",
                        "value": {"answer": 99}
                    }),
                },
                actor(),
            )
            .unwrap_err();
        assert_eq!(conflicting_decision.code, FailureErrorCode::ControlConflict);
        drop(db);

        let reopened = Db::open(&path).unwrap();
        let graph = reopened.read_branch_graph(&failure_id).unwrap();
        assert_eq!(graph.nodes.len(), 1);
        assert_eq!(graph.nodes[0].branch.id, branch.id);
        assert_eq!(graph.nodes[0].latest_provenance, Some(Provenance::Edited));
        assert_eq!(
            graph.nodes[0].latest_occurrence_state,
            Some(OccurrenceState::Decided)
        );
        let workspace = reopened
            .read_branch_workspace_node(GetBranchWorkspaceNodeInput {
                failure_id: failure_id.clone(),
                branch_id: branch.id.clone(),
            })
            .unwrap();
        assert_eq!(workspace.attempts.len(), 1);
        assert_eq!(workspace.attempts[0].attempt.id, attempt.id);
        assert_eq!(workspace.attempts[0].occurrences.len(), 1);
        assert_eq!(
            workspace.attempts[0].occurrences[0]
                .decision
                .as_ref()
                .map(|value| value.id.clone()),
            Some(decision.id.clone())
        );
        let another_failure = seed_failure(&reopened, 'b');
        let cross_failure = reopened
            .read_branch_workspace_node(GetBranchWorkspaceNodeInput {
                failure_id: another_failure,
                branch_id: branch.id.clone(),
            })
            .unwrap_err();
        assert_eq!(cross_failure.code, FailureErrorCode::BranchNotFound);
        let restored = reopened
            .read_control_occurrence(&occurrence.id)
            .unwrap()
            .unwrap();
        assert_eq!(restored.state, OccurrenceState::Decided);
        assert!(restored.delivered_at.is_none());
        assert_eq!(
            reopened
                .read_branch_decision(&occurrence.id)
                .unwrap()
                .unwrap()
                .id,
            decision.id
        );

        let delivered = reopened
            .acknowledge_branch_decision(
                AcknowledgeDecisionInput {
                    occurrence_id: occurrence.id,
                    decision_id: decision.id,
                },
                actor(),
            )
            .unwrap();
        assert_eq!(delivered.state, OccurrenceState::Delivered);
        assert_eq!(
            reopened
                .read_branch_attempt(&attempt.id)
                .unwrap()
                .unwrap()
                .status,
            BranchAttemptStatus::RunningLive
        );
        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn completed_snapshot_is_immutable_and_pins_payload_after_trace_cleanup() {
        let root = std::env::temp_dir().join(format!(
            "debrix-branch-snapshot-{}-{}",
            std::process::id(),
            crate::failures::generate_prefixed_id("test")
        ));
        let _ = std::fs::remove_dir_all(&root);
        let blobs = crate::payloads::BlobStore::open(
            root.join("payloads"),
            crate::payloads::DEFAULT_MAX_PAYLOAD_BYTES,
        )
        .unwrap();
        let db = Db::open_in_memory().unwrap();
        let failure_id = seed_failure(&db, 'a');
        let branch = db
            .create_branch_record(input(failure_id.clone(), None, "Snapshot"), actor())
            .unwrap();
        let armed = db
            .arm_branch_record(
                ArmBranchInput {
                    branch_id: branch.id.clone(),
                },
                actor(),
            )
            .unwrap();
        let bound_trace = "d".repeat(32);
        let replaying = db
            .transition_branch_attempt_record(
                TransitionBranchAttemptInput {
                    attempt_id: armed.id.clone(),
                    expected_version: armed.version,
                    next_status: BranchAttemptStatus::Replaying,
                    bound_trace_id: Some(bound_trace),
                    failure_code: None,
                    failure_message: None,
                },
                actor(),
            )
            .unwrap();
        let waiting = db
            .transition_branch_attempt_record(
                TransitionBranchAttemptInput {
                    attempt_id: armed.id.clone(),
                    expected_version: replaying.version,
                    next_status: BranchAttemptStatus::Waiting,
                    bound_trace_id: None,
                    failure_code: None,
                    failure_message: None,
                },
                actor(),
            )
            .unwrap();
        let running = db
            .transition_branch_attempt_record(
                TransitionBranchAttemptInput {
                    attempt_id: armed.id.clone(),
                    expected_version: waiting.version,
                    next_status: BranchAttemptStatus::RunningLive,
                    bound_trace_id: None,
                    failure_code: None,
                    failure_message: None,
                },
                actor(),
            )
            .unwrap();

        let result_trace_id = "e".repeat(32);
        let span_id = "f".repeat(16);
        let (sha, bytes) = blobs
            .put_uncompressed(br#"{"content":"branch result"}"#)
            .unwrap();
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                r#"
                INSERT INTO traces (
                  trace_id, service_name, started_at_ns, ended_at_ns,
                  span_count, manual_failed
                ) VALUES (?1, 'svc', 10, 20, 1, 0)
                "#,
                params![result_trace_id],
            )
            .unwrap();
            conn.execute(
                r#"
                INSERT INTO spans (
                  span_id, trace_id, name, kind, debrix_kind, status_code,
                  start_time_unix_nano, end_time_unix_nano, service_name
                ) VALUES (?1, ?2, 'result', 1, 'agent', 1, 10, 20, 'svc')
                "#,
                params![span_id, result_trace_id],
            )
            .unwrap();
            conn.execute(
                r#"
                INSERT INTO payloads (
                  sha256, path, bytes, kind, service_name, trace_id, truncated
                ) VALUES (?1, ?2, ?3, 'response', 'svc', ?4, 0)
                "#,
                params![
                    sha,
                    blobs.path_for_sha(&sha).to_string_lossy(),
                    bytes as i64,
                    result_trace_id
                ],
            )
            .unwrap();
            conn.execute(
                r#"
                INSERT INTO payload_refs (
                  sha256, trace_id, kind, service_name, bytes
                ) VALUES (?1, ?2, 'response', 'svc', ?3)
                "#,
                params![sha, result_trace_id, bytes as i64],
            )
            .unwrap();
        }

        let snapshot = db
            .complete_branch_attempt(
                &blobs,
                CompleteBranchAttemptInput {
                    attempt_id: armed.id.clone(),
                    expected_version: running.version,
                    result_trace_id: result_trace_id.clone(),
                },
                actor(),
            )
            .unwrap();
        assert_eq!(snapshot.span_count, 1);
        assert_eq!(snapshot.payload_count, 1);
        assert_eq!(
            db.read_branch_attempt(&armed.id).unwrap().unwrap().status,
            BranchAttemptStatus::Completed
        );

        assert!(db.delete_trace(&result_trace_id).unwrap().is_empty());
        {
            let conn = db.conn.lock().unwrap();
            let traces: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM traces WHERE trace_id = ?1",
                    params![result_trace_id],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(traces, 0);
        }
        let restored = db
            .read_branch_execution_snapshot(&snapshot.id)
            .unwrap()
            .unwrap();
        assert_eq!(restored.digest_sha256, snapshot.digest_sha256);
        assert_eq!(restored.canonical, snapshot.canonical);
        assert!(blobs.exists(&sha));

        {
            let conn = db.conn.lock().unwrap();
            assert!(conn
                .execute(
                    "UPDATE branch_execution_snapshots SET span_count = 2 WHERE id = ?1",
                    params![snapshot.id],
                )
                .is_err());
            assert!(conn
                .execute(
                    "DELETE FROM branch_execution_snapshots WHERE id = ?1",
                    params![snapshot.id],
                )
                .is_err());
        }
        let nested = db
            .create_branch_record(
                input(failure_id.clone(), Some(branch.id), "Nested from snapshot"),
                actor(),
            )
            .unwrap();
        assert_eq!(nested.baseline_snapshot_id, snapshot.id);
        let orphaned = db
            .delete_failure_aggregate(DeleteFailureInput {
                failure_id,
                expected_version: 1,
                confirm_display_number: 1,
            })
            .unwrap();
        assert_eq!(orphaned, vec![sha.clone()]);
        assert_eq!(db.branch_count().unwrap(), 0);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn result_snapshot_failure_leaves_attempt_failed_with_diagnostic() {
        let root = std::env::temp_dir().join(format!(
            "debrix-branch-snapshot-failure-{}-{}",
            std::process::id(),
            crate::failures::generate_prefixed_id("test")
        ));
        let _ = std::fs::remove_dir_all(&root);
        let blobs = crate::payloads::BlobStore::open(
            root.join("payloads"),
            crate::payloads::DEFAULT_MAX_PAYLOAD_BYTES,
        )
        .unwrap();
        let db = Db::open_in_memory().unwrap();
        let failure_id = seed_failure(&db, 'a');
        let branch = db
            .create_branch_record(input(failure_id, None, "Snapshot failure"), actor())
            .unwrap();
        let armed = db
            .arm_branch_record(
                ArmBranchInput {
                    branch_id: branch.id,
                },
                actor(),
            )
            .unwrap();
        let result_trace_id = "d".repeat(32);
        let replaying = db
            .transition_branch_attempt_record(
                TransitionBranchAttemptInput {
                    attempt_id: armed.id.clone(),
                    expected_version: armed.version,
                    next_status: BranchAttemptStatus::Replaying,
                    bound_trace_id: Some(result_trace_id.clone()),
                    failure_code: None,
                    failure_message: None,
                },
                actor(),
            )
            .unwrap();
        let waiting = db
            .transition_branch_attempt_record(
                TransitionBranchAttemptInput {
                    attempt_id: armed.id.clone(),
                    expected_version: replaying.version,
                    next_status: BranchAttemptStatus::Waiting,
                    bound_trace_id: None,
                    failure_code: None,
                    failure_message: None,
                },
                actor(),
            )
            .unwrap();
        db.transition_branch_attempt_record(
            TransitionBranchAttemptInput {
                attempt_id: armed.id.clone(),
                expected_version: waiting.version,
                next_status: BranchAttemptStatus::RunningLive,
                bound_trace_id: None,
                failure_code: None,
                failure_message: None,
            },
            actor(),
        )
        .unwrap();

        let missing_sha = "e".repeat(64);
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                r#"
                INSERT INTO traces (
                  trace_id, service_name, started_at_ns, ended_at_ns,
                  span_count, manual_failed
                ) VALUES (?1, 'svc', 10, 20, 1, 0)
                "#,
                params![result_trace_id],
            )
            .unwrap();
            conn.execute(
                r#"
                INSERT INTO spans (
                  span_id, trace_id, name, kind, debrix_kind, status_code,
                  start_time_unix_nano, end_time_unix_nano, service_name
                ) VALUES ('ffffffffffffffff', ?1, 'result', 1, 'agent', 1, 10, 20, 'svc')
                "#,
                params![result_trace_id],
            )
            .unwrap();
            conn.execute(
                r#"
                INSERT INTO payloads (
                  sha256, path, bytes, kind, service_name, trace_id, truncated
                ) VALUES (?1, ?2, 4, 'response', 'svc', ?3, 0)
                "#,
                params![
                    missing_sha,
                    blobs.path_for_sha(&missing_sha).to_string_lossy(),
                    result_trace_id
                ],
            )
            .unwrap();
            conn.execute(
                r#"
                INSERT INTO payload_refs (
                  sha256, trace_id, kind, service_name, bytes
                ) VALUES (?1, ?2, 'response', 'svc', 4)
                "#,
                params![missing_sha, result_trace_id],
            )
            .unwrap();
        }

        let error = crate::services::branches::finalize_ready_attempts(&db, &blobs).unwrap_err();
        assert_eq!(
            error.code,
            crate::failures::FailureErrorCode::ResultSnapshotFailed
        );
        let failed = db.read_branch_attempt(&armed.id).unwrap().unwrap();
        assert_eq!(failed.status, BranchAttemptStatus::Failed);
        assert_eq!(
            failed.failure_code.as_deref(),
            Some("result_snapshot_failed")
        );
        assert_eq!(
            failed.failure_message.as_deref(),
            Some(error.message.as_str())
        );
        assert!(failed.result_snapshot_id.is_none());

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn recovery_expires_unbound_claims_and_fails_only_stale_waiters() {
        let db = Db::open_in_memory().unwrap();
        let failure_id = seed_failure(&db, 'a');
        let branch = db
            .create_branch_record(input(failure_id, None, "Recovery"), actor())
            .unwrap();
        let attempt = db
            .arm_branch_record(
                ArmBranchInput {
                    branch_id: branch.id.clone(),
                },
                actor(),
            )
            .unwrap();
        let canonical_request = json!({
            "request_id": "control_request_recovery",
            "operation": {"kind": "tool", "name": "lookup"}
        });
        db.reserve_control_claim(
            ReserveControlClaimInput {
                attempt_id: attempt.id.clone(),
                request_id: "control_request_expired".into(),
                canonical_request: canonical_request.clone(),
                expires_at: "2099-01-01T00:00:00.000Z".into(),
            },
            actor(),
        )
        .unwrap();
        let expired = db
            .recover_branch_control(
                RecoverBranchControlInput {
                    now: "2100-01-01T00:00:00.000Z".into(),
                    stale_before: "2000-01-01T00:00:00.000Z".into(),
                },
                actor(),
            )
            .unwrap();
        assert_eq!(expired.expired_claims, 1);
        assert_eq!(expired.failed_attempts, 0);
        assert_eq!(
            db.read_branch_attempt(&attempt.id).unwrap().unwrap().status,
            BranchAttemptStatus::Armed
        );

        let claim = db
            .reserve_control_claim(
                ReserveControlClaimInput {
                    attempt_id: attempt.id.clone(),
                    request_id: "control_request_recovery".into(),
                    canonical_request: canonical_request.clone(),
                    expires_at: "2101-01-01T00:00:00.000Z".into(),
                },
                actor(),
            )
            .unwrap();
        let occurrence = db
            .register_control_occurrence(
                RegisterOccurrenceInput {
                    claim_id: claim.id,
                    claim_token: claim.claim_token,
                    attempt_id: attempt.id.clone(),
                    boundary_rule_id: branch.boundary_rules[0].id.clone(),
                    request_id: "control_request_recovery".into(),
                    canonical_request,
                    trace_id: "0123456789abcdef0123456789abcdef".into(),
                    runtime_span_id: "0123456789abcdef".into(),
                    parent_runtime_span_id: None,
                    sequence_index: 0,
                    current_value: json!({"answer": 0}),
                },
                actor(),
            )
            .unwrap();

        let recovered = db
            .recover_branch_control(
                RecoverBranchControlInput {
                    now: "2100-01-01T00:00:00.000Z".into(),
                    stale_before: "2099-12-31T00:00:00.000Z".into(),
                },
                actor(),
            )
            .unwrap();
        assert_eq!(recovered.expired_claims, 0);
        assert_eq!(recovered.failed_attempts, 1);
        let failed = db.read_branch_attempt(&attempt.id).unwrap().unwrap();
        assert_eq!(failed.status, BranchAttemptStatus::Failed);
        assert_eq!(failed.failure_code.as_deref(), Some("control_lost"));
        assert_eq!(
            db.read_control_occurrence(&occurrence.id)
                .unwrap()
                .unwrap()
                .state,
            OccurrenceState::ControlFailed
        );
    }

    #[test]
    fn root_and_nested_comparisons_are_restart_safe_after_trace_cleanup() {
        let root = std::env::temp_dir().join(format!(
            "debrix-branch-comparison-restart-{}",
            crate::failures::generate_prefixed_id("test")
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let database_path = root.join("debrix.db");
        let blob_path = root.join("blobs");
        let db = Db::open(&database_path).unwrap();
        let blobs = BlobStore::open(blob_path.clone(), DEFAULT_MAX_PAYLOAD_BYTES).unwrap();
        db.ingest_export(&comparison_trace(0x71, 2, r#"{"answer":"recorded"}"#))
            .unwrap();
        let promoted = crate::services::failures::promote_trace(
            &db,
            &blobs,
            PromoteTraceInput {
                trace_id: hex::encode([0x71; 16]),
                mark_failed_if_needed: false,
            },
            actor(),
        )
        .unwrap();
        let root_branch = db
            .create_branch_record(
                input(promoted.failure.id.clone(), None, "Root comparison"),
                actor(),
            )
            .unwrap();
        let root_snapshot =
            complete_comparison_branch(&db, &blobs, &root_branch.id, 0x72, r#"{"answer":"root"}"#);
        let root_comparison: BranchComparison = crate::services::branch_comparison::compare(
            &db,
            &blobs,
            GetBranchComparisonInput {
                failure_id: promoted.failure.id.clone(),
                branch_id: root_branch.id.clone(),
                target: ComparisonTarget::Parent,
            },
        )
        .unwrap();
        assert_eq!(root_comparison.availability, ComparisonAvailability::Ready);
        assert_eq!(
            root_comparison.baseline.as_ref().unwrap().id,
            promoted.snapshot.id
        );
        assert_eq!(
            root_comparison.result.as_ref().unwrap().id,
            root_snapshot.id
        );
        assert!(root_comparison.first_divergence.is_some());

        let nested_branch = db
            .create_branch_record(
                input(
                    promoted.failure.id.clone(),
                    Some(root_branch.id.clone()),
                    "Nested comparison",
                ),
                actor(),
            )
            .unwrap();
        let nested_snapshot = complete_comparison_branch(
            &db,
            &blobs,
            &nested_branch.id,
            0x73,
            r#"{"answer":"nested"}"#,
        );
        let parent_comparison = crate::services::branch_comparison::compare(
            &db,
            &blobs,
            GetBranchComparisonInput {
                failure_id: promoted.failure.id.clone(),
                branch_id: nested_branch.id.clone(),
                target: ComparisonTarget::Parent,
            },
        )
        .unwrap();
        let original_comparison = crate::services::branch_comparison::compare(
            &db,
            &blobs,
            GetBranchComparisonInput {
                failure_id: promoted.failure.id.clone(),
                branch_id: nested_branch.id.clone(),
                target: ComparisonTarget::Original,
            },
        )
        .unwrap();
        assert_eq!(
            parent_comparison.baseline.as_ref().unwrap().id,
            root_snapshot.id
        );
        assert_eq!(
            original_comparison.baseline.as_ref().unwrap().id,
            promoted.snapshot.id
        );
        assert_eq!(
            parent_comparison.result.as_ref().unwrap().id,
            nested_snapshot.id
        );
        let parent_digest = parent_comparison.canonical_digest.clone();
        let original_digest = original_comparison.canonical_digest.clone();

        for seed in [0x71, 0x72, 0x73] {
            db.delete_trace(&hex::encode([seed; 16])).unwrap();
        }
        drop(db);
        let reopened = Db::open(&database_path).unwrap();
        let reopened_blobs = BlobStore::open(blob_path, DEFAULT_MAX_PAYLOAD_BYTES).unwrap();
        let restarted_parent = crate::services::branch_comparison::compare(
            &reopened,
            &reopened_blobs,
            GetBranchComparisonInput {
                failure_id: promoted.failure.id.clone(),
                branch_id: nested_branch.id.clone(),
                target: ComparisonTarget::Parent,
            },
        )
        .unwrap();
        let restarted_original = crate::services::branch_comparison::compare(
            &reopened,
            &reopened_blobs,
            GetBranchComparisonInput {
                failure_id: promoted.failure.id,
                branch_id: nested_branch.id,
                target: ComparisonTarget::Original,
            },
        )
        .unwrap();
        assert_eq!(restarted_parent.canonical_digest, parent_digest);
        assert_eq!(restarted_original.canonical_digest, original_digest);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn assessments_are_append_only_and_findings_are_versioned_evidence() {
        let path = std::env::temp_dir().join(format!(
            "debrix-branch-diagnostics-restart-{}.db",
            crate::failures::generate_prefixed_id("test")
        ));
        let _ = std::fs::remove_file(&path);
        let db = Db::open(&path).unwrap();
        let failure_id = seed_failure(&db, 'a');
        let branch = db
            .create_branch_record(input(failure_id.clone(), None, "Diagnostics"), actor())
            .unwrap();
        complete_parent_snapshot(&db, branch.id.as_str(), failure_id.as_str());
        let workspace = db
            .read_branch_workspace_node(GetBranchWorkspaceNodeInput {
                failure_id: failure_id.clone(),
                branch_id: branch.id.clone(),
            })
            .unwrap();
        let attempt = &workspace.attempts[0].attempt;
        let result_snapshot_id = attempt.result_snapshot_id.clone().unwrap();
        let comparison_digest = "d".repeat(64);
        let assessment_input = RecordBranchAssessmentInput {
            branch_id: branch.id.clone(),
            value: DiagnosticAssessmentValue::Inconclusive,
            source: DiagnosticAssessmentSource::Human,
            label: "Error disappeared, downstream behavior was not validated".into(),
            evidence: BranchAssessmentEvidence {
                schema_version: 1,
                attempt_id: attempt.id.clone(),
                result_snapshot_id: result_snapshot_id.clone(),
                comparison_digest: comparison_digest.clone(),
                external_validator: None,
            },
        };
        let assessment = db
            .record_branch_assessment(assessment_input.clone(), actor())
            .unwrap();
        let duplicate = db
            .record_branch_assessment(assessment_input, actor())
            .unwrap();
        assert_eq!(duplicate.id, assessment.id);
        {
            let conn = db.conn.lock().unwrap();
            assert!(conn
                .execute(
                    "UPDATE branch_assessments SET value = 'failed' WHERE id = ?1",
                    params![assessment.id.as_str()],
                )
                .is_err());
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM branch_assessments WHERE branch_id = ?1",
                    params![branch.id.as_str()],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(count, 1);
        }

        let evidence = BranchFindingEvidence {
            schema_version: 1,
            baseline_snapshot_id: branch.baseline_snapshot_id.clone(),
            result_snapshot_id,
            comparison_digest,
            assessment_id: Some(assessment.id.clone()),
            boundary_rule_id: Some(branch.boundary_rules[0].id.clone()),
            baseline_span_id: None,
            result_span_id: None,
        };
        let finding = db
            .create_branch_finding(
                CreateBranchFindingInput {
                    branch_id: branch.id.clone(),
                    body: "The controlled result changes the downstream path.".into(),
                    evidence: evidence.clone(),
                },
                actor(),
            )
            .unwrap();
        let conflict = db
            .update_branch_finding(
                UpdateBranchFindingInput {
                    branch_id: branch.id.clone(),
                    finding_id: finding.id.clone(),
                    expected_version: 2,
                    body: "stale".into(),
                    evidence: evidence.clone(),
                },
                actor(),
            )
            .unwrap_err();
        assert_eq!(conflict.code, FailureErrorCode::VersionConflict);
        let updated = db
            .update_branch_finding(
                UpdateBranchFindingInput {
                    branch_id: branch.id.clone(),
                    finding_id: finding.id.clone(),
                    expected_version: 1,
                    body: "The controlled result changes the first downstream tool.".into(),
                    evidence,
                },
                actor(),
            )
            .unwrap();
        assert_eq!(updated.version, 2);
        let graph = db.read_branch_graph(&failure_id).unwrap();
        let graph_node = graph
            .nodes
            .iter()
            .find(|node| node.branch.id == branch.id)
            .unwrap();
        assert_eq!(
            graph_node.latest_assessment.as_ref().map(|value| &value.id),
            Some(&assessment.id)
        );
        assert_eq!(graph_node.finding_count, 1);
        drop(db);
        let db = Db::open(&path).unwrap();
        let restarted = db
            .read_branch_workspace_node(GetBranchWorkspaceNodeInput {
                failure_id: failure_id.clone(),
                branch_id: branch.id.clone(),
            })
            .unwrap();
        assert_eq!(restarted.assessments[0].id, assessment.id);
        assert_eq!(restarted.findings[0].id, updated.id);
        assert_eq!(restarted.findings[0].version, 2);
        assert!(
            db.delete_branch_finding(
                DeleteBranchFindingInput {
                    branch_id: branch.id.clone(),
                    finding_id: updated.id,
                    expected_version: updated.version,
                },
                actor(),
            )
            .unwrap()
            .deleted
        );
        let workspace = db
            .read_branch_workspace_node(GetBranchWorkspaceNodeInput {
                failure_id,
                branch_id: branch.id,
            })
            .unwrap();
        assert_eq!(workspace.assessments.len(), 1);
        assert!(workspace.findings.is_empty());
        drop(db);
        let _ = std::fs::remove_file(path);
    }
}
