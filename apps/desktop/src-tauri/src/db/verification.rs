//! Durable FW v3 outcome, actual-change, verification, and regression storage.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{Duration, SecondsFormat, Utc};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::failures::{append_activity, db_error, read_failure, ActivityAppend};
use super::Db;
use crate::failures::{
    now_rfc3339_millis, ActorKind, FailureId, FailureServiceError, FailureStatus, MutationActor,
    OutcomeContractState,
};
use crate::payloads::BlobStore;
use crate::semconv;
use crate::verification::{
    ActualChange, ActualChangeId, ActualChangeRevision, ArchiveRegressionInput,
    ArmFixVerificationInput, CancelVerificationAttemptInput, DeterministicTestDefinition,
    EvaluateTracePredicateInput, ExternalExecutionOwner, ExternalValidatorSubmission,
    FailureRegression, FailureRegressionDetail, FixedProof, FixedProofId, GenerateRegressionInput,
    HumanVerdictDefinition, OutcomeContract, OutcomeContractId, OutcomeContractRevision,
    OutcomeContractType, OutcomeResult, OutcomeResultId, OutcomeResultValue,
    ProbabilisticJudgeDefinition, PutActualChangeInput, PutOutcomeContractInput, RegressionId,
    RegressionLaunch, RegressionRecipeInput, RegressionRecipeRevision, RegressionRecurrenceState,
    RegressionRerunHistory, RegressionStatus, ReviseRegressionRecipeInput,
    StartRegressionRerunInput, StatePredicateDefinition, SubmitExternalValidatorResultInput,
    SubmitHumanVerdictInput, TracePredicateDefinition, VerificationAttempt, VerificationAttemptId,
    VerificationAttemptStatus, VerificationBindReceipt, VerificationBindRequest,
    VerificationCheckReceipt, VerificationCheckRequest, VerificationCompatibility,
    VerificationCompletion, VerificationLaunch, VerificationMutationResult, VerificationPurpose,
    VerificationSetup, VerificationSnapshot, VerificationSnapshotId, VERIFICATION_PROTOCOL_VERSION,
    VERIFICATION_TOKEN_TTL_MINUTES,
};

pub(super) const MIGRATION_V11: &str = r#"
CREATE TABLE failures_v11 (
  display_number INTEGER PRIMARY KEY AUTOINCREMENT,
  id TEXT NOT NULL UNIQUE
    CHECK (length(id) = 34
      AND substr(id, 1, 8) = 'failure_'
      AND substr(id, 9) NOT GLOB '*[^0123456789abcdefghjkmnpqrstvwxyz]*'),
  title TEXT NOT NULL CHECK (length(trim(title)) BETWEEN 1 AND 200),
  status TEXT NOT NULL
    CHECK (status IN ('investigating', 'paused', 'dismissed', 'fixed')),
  owner_label TEXT
    CHECK (owner_label IS NULL OR length(trim(owner_label)) BETWEEN 1 AND 120),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  last_activity_at TEXT NOT NULL
);

INSERT INTO failures_v11 (
  display_number, id, title, status, owner_label, version,
  created_at, updated_at, last_activity_at
)
SELECT
  display_number, id, title, status, owner_label, version,
  created_at, updated_at, last_activity_at
FROM failures;

DROP TABLE failures;
ALTER TABLE failures_v11 RENAME TO failures;
CREATE INDEX idx_failures_status_activity
  ON failures(status, last_activity_at DESC, id DESC);
CREATE INDEX idx_failures_owner_activity
  ON failures(owner_label, last_activity_at DESC, id DESC);

CREATE TABLE failure_outcome_contracts (
  id TEXT PRIMARY KEY,
  failure_id TEXT NOT NULL UNIQUE REFERENCES failures(id) ON DELETE CASCADE,
  current_revision INTEGER NOT NULL CHECK (current_revision >= 1),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  FOREIGN KEY (id, current_revision)
    REFERENCES failure_outcome_contract_revisions(contract_id, revision)
    DEFERRABLE INITIALLY DEFERRED
);

CREATE TABLE failure_outcome_contract_revisions (
  contract_id TEXT NOT NULL
    REFERENCES failure_outcome_contracts(id) ON DELETE CASCADE,
  revision INTEGER NOT NULL CHECK (revision >= 1),
  intended_behavior TEXT NOT NULL
    CHECK (length(trim(intended_behavior)) BETWEEN 1 AND 50000),
  contract_type TEXT NOT NULL CHECK (contract_type IN (
    'deterministic_test', 'trace_predicate', 'state_predicate',
    'human_verdict', 'probabilistic_judge'
  )),
  definition_version INTEGER NOT NULL CHECK (definition_version = 1),
  definition_json TEXT NOT NULL CHECK (
    json_valid(definition_json) AND json_type(definition_json) = 'object'
  ),
  author_kind TEXT NOT NULL CHECK (
    author_kind IN ('desktop_user', 'ide_agent', 'system')
  ),
  author_label TEXT NOT NULL CHECK (length(trim(author_label)) BETWEEN 1 AND 200),
  provenance_json TEXT NOT NULL CHECK (
    json_valid(provenance_json) AND json_type(provenance_json) = 'object'
  ),
  created_at TEXT NOT NULL,
  PRIMARY KEY (contract_id, revision)
);
CREATE TRIGGER failure_outcome_contract_revisions_no_update
BEFORE UPDATE ON failure_outcome_contract_revisions
BEGIN SELECT RAISE(ABORT, 'immutable outcome contract revision'); END;
CREATE TRIGGER failure_outcome_contract_revisions_no_delete
BEFORE DELETE ON failure_outcome_contract_revisions
WHEN debrix_failure_aggregate_delete_authorized() != 1
BEGIN SELECT RAISE(ABORT, 'immutable outcome contract revision'); END;

CREATE TABLE failure_actual_changes (
  id TEXT PRIMARY KEY,
  failure_id TEXT NOT NULL UNIQUE REFERENCES failures(id) ON DELETE CASCADE,
  current_revision INTEGER NOT NULL CHECK (current_revision >= 1),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  FOREIGN KEY (id, current_revision)
    REFERENCES failure_actual_change_revisions(actual_change_id, revision)
    DEFERRABLE INITIALLY DEFERRED
);

CREATE TABLE failure_actual_change_revisions (
  actual_change_id TEXT NOT NULL
    REFERENCES failure_actual_changes(id) ON DELETE CASCADE,
  revision INTEGER NOT NULL CHECK (revision >= 1),
  change_type TEXT NOT NULL CHECK (
    change_type IN ('source', 'prompt', 'schema', 'tool', 'model', 'policy', 'other')
  ),
  summary TEXT NOT NULL CHECK (length(trim(summary)) BETWEEN 1 AND 500),
  details TEXT CHECK (details IS NULL OR length(trim(details)) BETWEEN 1 AND 50000),
  reference TEXT NOT NULL CHECK (length(trim(reference)) BETWEEN 1 AND 2000),
  revision_ref TEXT
    CHECK (revision_ref IS NULL OR length(trim(revision_ref)) BETWEEN 1 AND 500),
  digest_sha256 TEXT CHECK (
    digest_sha256 IS NULL OR (
      length(digest_sha256) = 64
      AND digest_sha256 NOT GLOB '*[^0123456789abcdef]*'
    )
  ),
  author_kind TEXT NOT NULL CHECK (
    author_kind IN ('desktop_user', 'ide_agent', 'system')
  ),
  author_label TEXT NOT NULL CHECK (length(trim(author_label)) BETWEEN 1 AND 200),
  provenance_json TEXT NOT NULL CHECK (
    json_valid(provenance_json) AND json_type(provenance_json) = 'object'
  ),
  created_at TEXT NOT NULL,
  PRIMARY KEY (actual_change_id, revision)
);
CREATE TRIGGER failure_actual_change_revisions_no_update
BEFORE UPDATE ON failure_actual_change_revisions
BEGIN SELECT RAISE(ABORT, 'immutable actual change revision'); END;
CREATE TRIGGER failure_actual_change_revisions_no_delete
BEFORE DELETE ON failure_actual_change_revisions
WHEN debrix_failure_aggregate_delete_authorized() != 1
BEGIN SELECT RAISE(ABORT, 'immutable actual change revision'); END;

CREATE TABLE failure_verification_attempts (
  id TEXT PRIMARY KEY,
  failure_id TEXT NOT NULL REFERENCES failures(id) ON DELETE CASCADE,
  failure_version INTEGER NOT NULL CHECK (failure_version >= 1),
  contract_id TEXT NOT NULL,
  contract_revision INTEGER NOT NULL CHECK (contract_revision >= 1),
  actual_change_id TEXT NOT NULL,
  actual_change_revision INTEGER NOT NULL CHECK (actual_change_revision >= 1),
  purpose TEXT NOT NULL CHECK (purpose IN ('fix_verification', 'regression_rerun')),
  regression_id TEXT REFERENCES failure_regressions(id) ON DELETE SET NULL,
  original_snapshot_id TEXT NOT NULL
    REFERENCES failure_evidence_snapshots(id) ON DELETE RESTRICT,
  original_snapshot_digest TEXT NOT NULL CHECK (
    length(original_snapshot_digest) = 64
      AND original_snapshot_digest NOT GLOB '*[^0123456789abcdef]*'
  ),
  status TEXT NOT NULL CHECK (status IN (
    'armed', 'bound', 'awaiting_result', 'passed', 'failed',
    'inconclusive', 'cancelled', 'control_failed'
  )),
  protocol_version INTEGER NOT NULL CHECK (protocol_version >= 1),
  run_token_digest TEXT CHECK (
    run_token_digest IS NULL OR (
      length(run_token_digest) = 64
      AND run_token_digest NOT GLOB '*[^0123456789abcdef]*'
    )
  ),
  run_token_expires_at TEXT,
  bound_trace_id TEXT,
  bound_runtime_span_id TEXT,
  sdk_json TEXT CHECK (sdk_json IS NULL OR (
    json_valid(sdk_json) AND json_type(sdk_json) = 'object'
  )),
  no_override_audit_json TEXT CHECK (no_override_audit_json IS NULL OR (
    json_valid(no_override_audit_json) AND json_type(no_override_audit_json) = 'object'
  )),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  failure_code TEXT,
  failure_message TEXT,
  created_at TEXT NOT NULL,
  bound_at TEXT,
  evidence_ready_at TEXT,
  updated_at TEXT NOT NULL,
  completed_at TEXT,
  FOREIGN KEY (contract_id, contract_revision)
    REFERENCES failure_outcome_contract_revisions(contract_id, revision) ON DELETE RESTRICT,
  FOREIGN KEY (actual_change_id, actual_change_revision)
    REFERENCES failure_actual_change_revisions(actual_change_id, revision) ON DELETE RESTRICT,
  CHECK (
    (purpose = 'fix_verification' AND regression_id IS NULL)
    OR (purpose = 'regression_rerun' AND regression_id IS NOT NULL)
  ),
  CHECK (
    (status = 'armed' AND run_token_digest IS NOT NULL
      AND run_token_expires_at IS NOT NULL AND bound_trace_id IS NULL
      AND completed_at IS NULL AND failure_code IS NULL)
    OR
    (status IN ('bound', 'awaiting_result') AND run_token_digest IS NULL
      AND bound_trace_id IS NOT NULL AND bound_at IS NOT NULL
      AND completed_at IS NULL AND failure_code IS NULL)
    OR
    (status IN ('passed', 'failed', 'inconclusive', 'cancelled')
      AND run_token_digest IS NULL AND completed_at IS NOT NULL
      AND failure_code IS NULL)
    OR
    (status = 'control_failed' AND run_token_digest IS NULL
      AND completed_at IS NOT NULL AND failure_code IS NOT NULL)
  )
);
CREATE UNIQUE INDEX uq_failure_one_global_active_verification
  ON failure_verification_attempts((1))
  WHERE status IN ('armed', 'bound', 'awaiting_result');
CREATE INDEX idx_failure_verification_history
  ON failure_verification_attempts(failure_id, created_at DESC, id DESC);
CREATE INDEX idx_failure_verification_status
  ON failure_verification_attempts(status, updated_at);

CREATE TABLE failure_verification_snapshots (
  id TEXT PRIMARY KEY,
  failure_id TEXT NOT NULL REFERENCES failures(id) ON DELETE CASCADE,
  attempt_id TEXT NOT NULL UNIQUE
    REFERENCES failure_verification_attempts(id) ON DELETE CASCADE,
  source_trace_id TEXT NOT NULL CHECK (length(trim(source_trace_id)) > 0),
  schema_version INTEGER NOT NULL CHECK (schema_version = 1),
  captured_at TEXT NOT NULL,
  canonical_json TEXT NOT NULL CHECK (
    json_valid(canonical_json) AND json_type(canonical_json) = 'object'
  ),
  digest_sha256 TEXT NOT NULL CHECK (
    length(digest_sha256) = 64
      AND digest_sha256 NOT GLOB '*[^0123456789abcdef]*'
  ),
  span_count INTEGER NOT NULL CHECK (span_count >= 0),
  payload_count INTEGER NOT NULL CHECK (payload_count >= 0)
);
CREATE INDEX idx_failure_verification_snapshots
  ON failure_verification_snapshots(failure_id, captured_at, id);
CREATE TRIGGER failure_verification_snapshots_no_update
BEFORE UPDATE ON failure_verification_snapshots
BEGIN SELECT RAISE(ABORT, 'immutable verification snapshot'); END;
CREATE TRIGGER failure_verification_snapshots_no_delete
BEFORE DELETE ON failure_verification_snapshots
WHEN debrix_failure_aggregate_delete_authorized() != 1
BEGIN SELECT RAISE(ABORT, 'immutable verification snapshot'); END;

CREATE TABLE failure_verification_payload_pins (
  snapshot_id TEXT NOT NULL
    REFERENCES failure_verification_snapshots(id) ON DELETE CASCADE,
  sha256 TEXT NOT NULL REFERENCES payloads(sha256) ON DELETE RESTRICT,
  kind TEXT,
  service_name TEXT,
  agent_name TEXT,
  bytes INTEGER NOT NULL CHECK (bytes >= 0),
  original_bytes INTEGER CHECK (original_bytes IS NULL OR original_bytes >= 0),
  truncated INTEGER NOT NULL CHECK (truncated IN (0, 1)),
  PRIMARY KEY (snapshot_id, sha256)
);
CREATE INDEX idx_failure_verification_payload_pins_sha
  ON failure_verification_payload_pins(sha256);
CREATE TRIGGER failure_verification_payload_pins_no_update
BEFORE UPDATE ON failure_verification_payload_pins
BEGIN SELECT RAISE(ABORT, 'immutable verification snapshot'); END;
CREATE TRIGGER failure_verification_payload_pins_no_delete
BEFORE DELETE ON failure_verification_payload_pins
WHEN debrix_failure_aggregate_delete_authorized() != 1
BEGIN SELECT RAISE(ABORT, 'immutable verification snapshot'); END;

CREATE TABLE failure_outcome_results (
  id TEXT PRIMARY KEY,
  failure_id TEXT NOT NULL REFERENCES failures(id) ON DELETE CASCADE,
  attempt_id TEXT NOT NULL UNIQUE
    REFERENCES failure_verification_attempts(id) ON DELETE CASCADE,
  contract_id TEXT NOT NULL,
  contract_revision INTEGER NOT NULL CHECK (contract_revision >= 1),
  result TEXT NOT NULL CHECK (result IN ('passed', 'failed', 'inconclusive')),
  validator_kind TEXT NOT NULL CHECK (validator_kind IN (
    'deterministic_test', 'trace_predicate', 'state_predicate',
    'human_verdict', 'probabilistic_judge'
  )),
  validator_json TEXT NOT NULL CHECK (
    json_valid(validator_json) AND json_type(validator_json) = 'object'
  ),
  evidence_json TEXT NOT NULL CHECK (
    json_valid(evidence_json) AND json_type(evidence_json) = 'object'
  ),
  actor_kind TEXT NOT NULL CHECK (
    actor_kind IN ('desktop_user', 'ide_agent', 'system')
  ),
  actor_label TEXT NOT NULL CHECK (length(trim(actor_label)) BETWEEN 1 AND 200),
  evaluated_at TEXT NOT NULL,
  FOREIGN KEY (contract_id, contract_revision)
    REFERENCES failure_outcome_contract_revisions(contract_id, revision) ON DELETE RESTRICT
);
CREATE INDEX idx_failure_outcome_results
  ON failure_outcome_results(failure_id, evaluated_at DESC, id DESC);
CREATE TRIGGER failure_outcome_results_no_update
BEFORE UPDATE ON failure_outcome_results
BEGIN SELECT RAISE(ABORT, 'immutable outcome result'); END;
CREATE TRIGGER failure_outcome_results_no_delete
BEFORE DELETE ON failure_outcome_results
WHEN debrix_failure_aggregate_delete_authorized() != 1
BEGIN SELECT RAISE(ABORT, 'immutable outcome result'); END;

CREATE TABLE failure_fixed_proofs (
  id TEXT PRIMARY KEY,
  failure_id TEXT NOT NULL REFERENCES failures(id) ON DELETE CASCADE,
  attempt_id TEXT NOT NULL UNIQUE
    REFERENCES failure_verification_attempts(id) ON DELETE RESTRICT,
  outcome_result_id TEXT NOT NULL UNIQUE
    REFERENCES failure_outcome_results(id) ON DELETE RESTRICT,
  failure_version INTEGER NOT NULL CHECK (failure_version >= 1),
  actor_kind TEXT NOT NULL CHECK (
    actor_kind IN ('desktop_user', 'ide_agent', 'system')
  ),
  actor_label TEXT NOT NULL CHECK (length(trim(actor_label)) BETWEEN 1 AND 200),
  fixed_at TEXT NOT NULL
);
CREATE INDEX idx_failure_fixed_proofs
  ON failure_fixed_proofs(failure_id, fixed_at DESC, id DESC);
CREATE TRIGGER failure_fixed_proofs_no_update
BEFORE UPDATE ON failure_fixed_proofs
BEGIN SELECT RAISE(ABORT, 'immutable fixed proof'); END;
CREATE TRIGGER failure_fixed_proofs_no_delete
BEFORE DELETE ON failure_fixed_proofs
WHEN debrix_failure_aggregate_delete_authorized() != 1
BEGIN SELECT RAISE(ABORT, 'immutable fixed proof'); END;

CREATE TABLE failure_regressions (
  id TEXT PRIMARY KEY,
  failure_id TEXT NOT NULL REFERENCES failures(id) ON DELETE CASCADE,
  source_attempt_id TEXT NOT NULL UNIQUE
    REFERENCES failure_verification_attempts(id) ON DELETE RESTRICT,
  source_outcome_result_id TEXT NOT NULL UNIQUE
    REFERENCES failure_outcome_results(id) ON DELETE RESTRICT,
  contract_id TEXT NOT NULL,
  contract_revision INTEGER NOT NULL CHECK (contract_revision >= 1),
  actual_change_id TEXT NOT NULL,
  actual_change_revision INTEGER NOT NULL CHECK (actual_change_revision >= 1),
  original_snapshot_id TEXT NOT NULL
    REFERENCES failure_evidence_snapshots(id) ON DELETE RESTRICT,
  original_snapshot_digest TEXT NOT NULL CHECK (
    length(original_snapshot_digest) = 64
      AND original_snapshot_digest NOT GLOB '*[^0123456789abcdef]*'
  ),
  verification_snapshot_id TEXT NOT NULL
    REFERENCES failure_verification_snapshots(id) ON DELETE RESTRICT,
  current_recipe_revision INTEGER NOT NULL CHECK (current_recipe_revision >= 1),
  status TEXT NOT NULL CHECK (status IN ('active', 'archived')),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  FOREIGN KEY (contract_id, contract_revision)
    REFERENCES failure_outcome_contract_revisions(contract_id, revision) ON DELETE RESTRICT,
  FOREIGN KEY (actual_change_id, actual_change_revision)
    REFERENCES failure_actual_change_revisions(actual_change_id, revision) ON DELETE RESTRICT
);
CREATE INDEX idx_failure_regressions
  ON failure_regressions(failure_id, created_at DESC, id DESC);

CREATE TABLE failure_regression_recipe_revisions (
  regression_id TEXT NOT NULL
    REFERENCES failure_regressions(id) ON DELETE CASCADE,
  revision INTEGER NOT NULL CHECK (revision >= 1),
  name TEXT NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 500),
  instructions TEXT NOT NULL CHECK (length(trim(instructions)) BETWEEN 1 AND 50000),
  entrypoint_ref TEXT
    CHECK (entrypoint_ref IS NULL OR length(trim(entrypoint_ref)) BETWEEN 1 AND 2000),
  recipe_json TEXT NOT NULL CHECK (
    json_valid(recipe_json) AND json_type(recipe_json) = 'object'
  ),
  actor_kind TEXT NOT NULL CHECK (
    actor_kind IN ('desktop_user', 'ide_agent', 'system')
  ),
  actor_label TEXT NOT NULL CHECK (length(trim(actor_label)) BETWEEN 1 AND 200),
  created_at TEXT NOT NULL,
  PRIMARY KEY (regression_id, revision)
);
CREATE TRIGGER failure_regression_recipe_revisions_no_update
BEFORE UPDATE ON failure_regression_recipe_revisions
BEGIN SELECT RAISE(ABORT, 'immutable regression recipe revision'); END;
CREATE TRIGGER failure_regression_recipe_revisions_no_delete
BEFORE DELETE ON failure_regression_recipe_revisions
WHEN debrix_failure_aggregate_delete_authorized() != 1
BEGIN SELECT RAISE(ABORT, 'immutable regression recipe revision'); END;

DROP TRIGGER failure_activity_no_update;
DROP TRIGGER failure_activity_no_delete;
DROP INDEX idx_failure_activity_parent;
ALTER TABLE failure_activity RENAME TO failure_activity_v10;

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
    'branch_finding_created', 'branch_finding_updated', 'branch_finding_deleted',
    'outcome_contract_created', 'outcome_contract_revised',
    'actual_change_created', 'actual_change_revised',
    'verification_armed', 'verification_bound', 'verification_evidence_ready',
    'verification_passed', 'verification_failed', 'verification_inconclusive',
    'verification_cancelled', 'verification_control_failed',
    'verification_snapshot_created', 'outcome_result_recorded',
    'failure_fixed', 'failure_reopened',
    'regression_created', 'regression_revised', 'regression_archived',
    'regression_rerun_started'
  )),
  subject_type TEXT NOT NULL CHECK (subject_type IN (
    'failure', 'note', 'hypothesis', 'experiment_plan', 'trace_link', 'reproduction',
    'branch', 'branch_attempt', 'branch_claim', 'branch_occurrence',
    'branch_decision', 'branch_snapshot', 'branch_assessment', 'branch_finding',
    'outcome_contract', 'actual_change', 'verification_attempt',
    'verification_snapshot', 'outcome_result', 'fixed_proof',
    'regression', 'regression_recipe'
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

INSERT INTO failure_activity SELECT * FROM failure_activity_v10;
DROP TABLE failure_activity_v10;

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

pub(super) const MIGRATION_V12: &str = r#"
ALTER TABLE failure_verification_attempts
  ADD COLUMN regression_recipe_revision INTEGER
  CHECK (
    regression_recipe_revision IS NULL
    OR regression_recipe_revision >= 1
  );

CREATE INDEX idx_failure_regression_attempt_history
  ON failure_verification_attempts(
    regression_id, created_at DESC, id DESC
  );

CREATE TRIGGER failure_verification_attempts_recipe_pin_insert
BEFORE INSERT ON failure_verification_attempts
WHEN
  (
    NEW.purpose = 'fix_verification'
    AND (
      NEW.regression_id IS NOT NULL
      OR NEW.regression_recipe_revision IS NOT NULL
    )
  )
  OR
  (
    NEW.purpose = 'regression_rerun'
    AND (
      NEW.regression_id IS NULL
      OR NEW.regression_recipe_revision IS NULL
      OR NOT EXISTS (
        SELECT 1
        FROM failure_regression_recipe_revisions recipe
        WHERE recipe.regression_id = NEW.regression_id
          AND recipe.revision = NEW.regression_recipe_revision
      )
    )
  )
BEGIN
  SELECT RAISE(ABORT, 'invalid regression recipe pin');
END;

CREATE TRIGGER failure_verification_attempts_recipe_pin_no_update
BEFORE UPDATE OF purpose, regression_id, regression_recipe_revision
ON failure_verification_attempts
BEGIN
  SELECT RAISE(ABORT, 'immutable verification purpose and recipe pin');
END;
"#;

fn decode_json(raw: String, component: &str, id: &str) -> Result<Value, FailureServiceError> {
    serde_json::from_str(&raw)
        .map_err(|_| FailureServiceError::evidence_corrupt(component, id, "stored JSON is invalid"))
}

fn actor_from_stored(
    kind: &str,
    label: String,
    component: &str,
    id: &str,
) -> Result<MutationActor, FailureServiceError> {
    let kind = match kind {
        "desktop_user" => ActorKind::DesktopUser,
        "ide_agent" => ActorKind::IdeAgent,
        "system" => ActorKind::System,
        _ => {
            return Err(FailureServiceError::evidence_corrupt(
                component,
                id,
                "stored actor kind is invalid",
            ))
        }
    };
    MutationActor { kind, label }.validate()
}

pub(super) fn read_outcome_contract_state(
    conn: &Connection,
    failure_id: &FailureId,
) -> Result<OutcomeContractState, FailureServiceError> {
    let exists: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM failure_outcome_contracts WHERE failure_id = ?1)",
            params![failure_id.as_str()],
            |row| row.get(0),
        )
        .map_err(db_error("read_outcome_contract_state"))?;
    if !exists {
        return Ok(OutcomeContractState::NotDefined);
    }
    let latest = conn
        .query_row(
            r#"
            SELECT result.result
            FROM failure_outcome_contracts contract
            JOIN failure_actual_changes actual_change
              ON actual_change.failure_id = contract.failure_id
            JOIN failure_outcome_results result
              ON result.failure_id = contract.failure_id
             AND result.contract_id = contract.id
             AND result.contract_revision = contract.current_revision
            JOIN failure_verification_attempts attempt
              ON attempt.id = result.attempt_id
             AND attempt.purpose = 'fix_verification'
             AND attempt.actual_change_id = actual_change.id
             AND attempt.actual_change_revision = actual_change.current_revision
            WHERE contract.failure_id = ?1
            ORDER BY result.evaluated_at DESC, result.id DESC
            LIMIT 1
            "#,
            params![failure_id.as_str()],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(db_error("read_outcome_contract_result_state"))?;
    match latest.as_deref() {
        Some("passed") => Ok(OutcomeContractState::Passed),
        Some("failed") => Ok(OutcomeContractState::Failed),
        Some("inconclusive") => Ok(OutcomeContractState::Inconclusive),
        Some(other) => Err(FailureServiceError::evidence_corrupt(
            "outcome_result",
            failure_id.as_str(),
            &format!("stored outcome state {other} is invalid"),
        )),
        None => Ok(OutcomeContractState::Defined),
    }
}

fn read_outcome_contract(
    conn: &Connection,
    failure_id: &FailureId,
) -> Result<Option<OutcomeContract>, FailureServiceError> {
    let row = conn
        .query_row(
            r#"
            SELECT id, current_revision, version, created_at, updated_at
            FROM failure_outcome_contracts WHERE failure_id = ?1
            "#,
            params![failure_id.as_str()],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                ))
            },
        )
        .optional()
        .map_err(db_error("read_outcome_contract"))?;
    let Some((id, current_revision, version, created_at, updated_at)) = row else {
        return Ok(None);
    };
    let id = OutcomeContractId::parse(id)?;
    let mut stmt = conn
        .prepare(
            r#"
            SELECT revision, intended_behavior, contract_type, definition_version,
                   definition_json, author_kind, author_label, provenance_json, created_at
            FROM failure_outcome_contract_revisions
            WHERE contract_id = ?1 ORDER BY revision
            "#,
        )
        .map_err(db_error("read_outcome_contract_revisions"))?;
    let rows = stmt
        .query_map(params![id.as_str()], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, String>(8)?,
            ))
        })
        .map_err(db_error("read_outcome_contract_revisions"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error("read_outcome_contract_revisions"))?;
    let mut revisions = Vec::with_capacity(rows.len());
    for (
        revision,
        intended_behavior,
        contract_type,
        definition_version,
        definition_json,
        author_kind,
        author_label,
        provenance_json,
        revision_created_at,
    ) in rows
    {
        let revision_id = format!("{}:{revision}", id.as_str());
        let contract_type =
            crate::verification::OutcomeContractType::from_stored(&contract_type, &revision_id)?;
        let definition = decode_json(definition_json, "outcome_contract_revision", &revision_id)?;
        let provenance = decode_json(provenance_json, "outcome_contract_revision", &revision_id)?;
        let validated = PutOutcomeContractInput {
            failure_id: failure_id.clone(),
            expected_version: None,
            intended_behavior: intended_behavior.clone(),
            contract_type,
            definition_version,
            definition: definition.clone(),
            provenance: provenance.clone(),
        }
        .validate()
        .map_err(|_| {
            FailureServiceError::evidence_corrupt(
                "outcome_contract_revision",
                &revision_id,
                "stored definition violates its versioned contract",
            )
        })?;
        if validated.intended_behavior != intended_behavior
            || validated.definition != definition
            || validated.provenance != provenance
        {
            return Err(FailureServiceError::evidence_corrupt(
                "outcome_contract_revision",
                &revision_id,
                "stored definition is not normalized",
            ));
        }
        revisions.push(OutcomeContractRevision {
            contract_id: id.clone(),
            revision,
            intended_behavior,
            contract_type,
            definition_version,
            definition,
            author: actor_from_stored(
                &author_kind,
                author_label,
                "outcome_contract_revision",
                &revision_id,
            )?,
            provenance,
            created_at: revision_created_at,
        });
    }
    if revisions.is_empty()
        || current_revision != revisions.len() as i64
        || revisions.last().map(|revision| revision.revision) != Some(current_revision)
    {
        return Err(FailureServiceError::evidence_corrupt(
            "outcome_contract",
            id.as_str(),
            "current revision pointer is invalid",
        ));
    }
    Ok(Some(OutcomeContract {
        id,
        failure_id: failure_id.clone(),
        current_revision,
        version,
        created_at,
        updated_at,
        revisions,
    }))
}

fn read_actual_change(
    conn: &Connection,
    failure_id: &FailureId,
) -> Result<Option<ActualChange>, FailureServiceError> {
    let row = conn
        .query_row(
            r#"
            SELECT id, current_revision, version, created_at, updated_at
            FROM failure_actual_changes WHERE failure_id = ?1
            "#,
            params![failure_id.as_str()],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                ))
            },
        )
        .optional()
        .map_err(db_error("read_actual_change"))?;
    let Some((id, current_revision, version, created_at, updated_at)) = row else {
        return Ok(None);
    };
    let id = ActualChangeId::parse(id)?;
    let mut stmt = conn
        .prepare(
            r#"
            SELECT revision, change_type, summary, details, reference, revision_ref,
                   digest_sha256, author_kind, author_label, provenance_json, created_at
            FROM failure_actual_change_revisions
            WHERE actual_change_id = ?1 ORDER BY revision
            "#,
        )
        .map_err(db_error("read_actual_change_revisions"))?;
    let rows = stmt
        .query_map(params![id.as_str()], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, String>(8)?,
                row.get::<_, String>(9)?,
                row.get::<_, String>(10)?,
            ))
        })
        .map_err(db_error("read_actual_change_revisions"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error("read_actual_change_revisions"))?;
    let mut revisions = Vec::with_capacity(rows.len());
    for (
        revision,
        change_type,
        summary,
        details,
        reference,
        revision_ref,
        digest_sha256,
        author_kind,
        author_label,
        provenance_json,
        revision_created_at,
    ) in rows
    {
        let revision_id = format!("{}:{revision}", id.as_str());
        let change_type =
            crate::verification::ActualChangeType::from_stored(&change_type, &revision_id)?;
        let provenance = decode_json(provenance_json, "actual_change_revision", &revision_id)?;
        let validated = PutActualChangeInput {
            failure_id: failure_id.clone(),
            expected_version: None,
            change_type,
            summary: summary.clone(),
            details: details.clone(),
            reference: reference.clone(),
            revision_ref: revision_ref.clone(),
            digest_sha256: digest_sha256.clone(),
            provenance: provenance.clone(),
        }
        .validate()
        .map_err(|_| {
            FailureServiceError::evidence_corrupt(
                "actual_change_revision",
                &revision_id,
                "stored definition violates its versioned contract",
            )
        })?;
        if validated.summary != summary
            || validated.details != details
            || validated.reference != reference
            || validated.revision_ref != revision_ref
            || validated.digest_sha256 != digest_sha256
            || validated.provenance != provenance
        {
            return Err(FailureServiceError::evidence_corrupt(
                "actual_change_revision",
                &revision_id,
                "stored definition is not normalized",
            ));
        }
        revisions.push(ActualChangeRevision {
            actual_change_id: id.clone(),
            revision,
            change_type,
            summary,
            details,
            reference,
            revision_ref,
            digest_sha256,
            author: actor_from_stored(
                &author_kind,
                author_label,
                "actual_change_revision",
                &revision_id,
            )?,
            provenance,
            created_at: revision_created_at,
        });
    }
    if revisions.is_empty()
        || current_revision != revisions.len() as i64
        || revisions.last().map(|revision| revision.revision) != Some(current_revision)
    {
        return Err(FailureServiceError::evidence_corrupt(
            "actual_change",
            id.as_str(),
            "current revision pointer is invalid",
        ));
    }
    Ok(Some(ActualChange {
        id,
        failure_id: failure_id.clone(),
        current_revision,
        version,
        created_at,
        updated_at,
        revisions,
    }))
}

fn read_failure_status(
    tx: &Transaction<'_>,
    failure_id: &FailureId,
) -> Result<FailureStatus, FailureServiceError> {
    let stored = tx
        .query_row(
            "SELECT status FROM failures WHERE id = ?1",
            params![failure_id.as_str()],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(db_error("read_verification_failure"))?
        .ok_or_else(|| FailureServiceError::failure_not_found(failure_id, None))?;
    FailureStatus::from_stored(&stored)
}

fn decode_verification_sdk(
    raw: String,
    attempt_id: &VerificationAttemptId,
) -> Result<Value, FailureServiceError> {
    decode_json(raw, "verification_attempt", attempt_id.as_str())
}

fn public_verification_sdk(
    raw: String,
    attempt_id: &VerificationAttemptId,
) -> Result<Value, FailureServiceError> {
    let mut sdk = decode_verification_sdk(raw, attempt_id)?;
    let object = sdk.as_object_mut().ok_or_else(|| {
        FailureServiceError::evidence_corrupt(
            "verification_attempt",
            attempt_id.as_str(),
            "sdk metadata is not an object",
        )
    })?;
    object.remove("bindRequestId");
    Ok(sdk)
}

fn read_private_verification_sdk(
    conn: &Connection,
    attempt_id: &VerificationAttemptId,
) -> Result<Option<Value>, FailureServiceError> {
    conn.query_row(
        "SELECT sdk_json FROM failure_verification_attempts WHERE id = ?1",
        params![attempt_id.as_str()],
        |row| row.get::<_, Option<String>>(0),
    )
    .optional()
    .map_err(db_error("read_private_verification_sdk"))?
    .flatten()
    .map(|raw| decode_verification_sdk(raw, attempt_id))
    .transpose()
}

fn read_verification_attempt(
    conn: &Connection,
    attempt_id: &VerificationAttemptId,
) -> Result<Option<VerificationAttempt>, FailureServiceError> {
    conn.query_row(
        r#"
        SELECT failure_id, failure_version, contract_id, contract_revision,
               actual_change_id, actual_change_revision, purpose, regression_id,
               regression_recipe_revision, original_snapshot_id,
               original_snapshot_digest, status,
               protocol_version, bound_trace_id, bound_runtime_span_id, sdk_json,
               no_override_audit_json, version, failure_code, failure_message,
               created_at, bound_at, evidence_ready_at, updated_at, completed_at
        FROM failure_verification_attempts
        WHERE id = ?1
        "#,
        params![attempt_id.as_str()],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, i64>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, Option<String>>(7)?,
                row.get::<_, Option<i64>>(8)?,
                row.get::<_, String>(9)?,
                row.get::<_, String>(10)?,
                row.get::<_, String>(11)?,
                row.get::<_, i64>(12)?,
                row.get::<_, Option<String>>(13)?,
                row.get::<_, Option<String>>(14)?,
                row.get::<_, Option<String>>(15)?,
                row.get::<_, Option<String>>(16)?,
                row.get::<_, i64>(17)?,
                row.get::<_, Option<String>>(18)?,
                row.get::<_, Option<String>>(19)?,
                row.get::<_, String>(20)?,
                row.get::<_, Option<String>>(21)?,
                row.get::<_, Option<String>>(22)?,
                row.get::<_, String>(23)?,
                row.get::<_, Option<String>>(24)?,
            ))
        },
    )
    .optional()
    .map_err(db_error("read_verification_attempt"))?
    .map(
        |(
            failure_id,
            failure_version,
            contract_id,
            contract_revision,
            actual_change_id,
            actual_change_revision,
            purpose,
            regression_id,
            regression_recipe_revision,
            original_snapshot_id,
            original_snapshot_digest,
            status,
            protocol_version,
            bound_trace_id,
            bound_runtime_span_id,
            sdk_json,
            no_override_audit_json,
            version,
            failure_code,
            failure_message,
            created_at,
            bound_at,
            evidence_ready_at,
            updated_at,
            completed_at,
        )| {
            Ok(VerificationAttempt {
                id: attempt_id.clone(),
                failure_id: FailureId::parse(failure_id)?,
                failure_version,
                contract_id: OutcomeContractId::parse(contract_id)?,
                contract_revision,
                actual_change_id: ActualChangeId::parse(actual_change_id)?,
                actual_change_revision,
                purpose: VerificationPurpose::from_stored(&purpose, attempt_id.as_str())?,
                regression_id: regression_id.map(RegressionId::parse).transpose()?,
                regression_recipe_revision,
                original_snapshot_id,
                original_snapshot_digest,
                status: VerificationAttemptStatus::from_stored(&status, attempt_id.as_str())?,
                protocol_version,
                bound_trace_id,
                bound_runtime_span_id,
                sdk: sdk_json
                    .map(|raw| public_verification_sdk(raw, attempt_id))
                    .transpose()?,
                no_override_audit: no_override_audit_json
                    .map(|raw| decode_json(raw, "verification_attempt", attempt_id.as_str()))
                    .transpose()?,
                version,
                failure_code,
                failure_message,
                created_at,
                bound_at,
                evidence_ready_at,
                updated_at,
                completed_at,
            })
        },
    )
    .transpose()
}

fn verification_token() -> Result<(String, String), FailureServiceError> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|_| FailureServiceError::internal("generate_verification_token", false))?;
    let token = URL_SAFE_NO_PAD.encode(bytes);
    let digest = hex::encode(Sha256::digest(token.as_bytes()));
    Ok((token, digest))
}

fn constant_time_token_matches(token: &str, stored_digest: &str) -> bool {
    let candidate = Sha256::digest(token.as_bytes());
    let Ok(expected) = hex::decode(stored_digest) else {
        return false;
    };
    if expected.len() != candidate.len() {
        return false;
    }
    candidate
        .iter()
        .zip(expected)
        .fold(0_u8, |difference, (left, right)| {
            difference | (left ^ right)
        })
        == 0
}

fn terminally_fail_attempt(
    tx: &Transaction<'_>,
    before: &VerificationAttempt,
    code: &str,
    message: &str,
    actor: &MutationActor,
    now: &str,
) -> Result<VerificationAttempt, FailureServiceError> {
    let changed = tx
        .execute(
            r#"
            UPDATE failure_verification_attempts
            SET status = 'control_failed', run_token_digest = NULL,
                run_token_expires_at = NULL, failure_code = ?1,
                failure_message = ?2, completed_at = ?3, updated_at = ?3,
                version = version + 1
            WHERE id = ?4 AND version = ?5
              AND status IN ('armed', 'bound')
            "#,
            params![code, message, now, before.id.as_str(), before.version],
        )
        .map_err(db_error("fail_verification_attempt"))?;
    if changed != 1 {
        return Err(FailureServiceError::version_conflict(
            "verification_attempt",
            before.id.as_str(),
            before.version,
            before.version + 1,
        ));
    }
    tx.execute(
        "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
        params![now, before.failure_id.as_str()],
    )
    .map_err(db_error("touch_failed_verification"))?;
    let after = read_verification_attempt(tx, &before.id)?
        .ok_or_else(|| FailureServiceError::internal("read_failed_verification", false))?;
    let before_json = serde_json::to_value(before)
        .map_err(|_| FailureServiceError::internal("serialize_verification_attempt", false))?;
    let after_json = serde_json::to_value(&after)
        .map_err(|_| FailureServiceError::internal("serialize_verification_attempt", false))?;
    append_activity(
        tx,
        &before.failure_id,
        ActivityAppend {
            event_kind: "verification_control_failed",
            subject_type: "verification_attempt",
            subject_id: before.id.as_str(),
            before: Some(&before_json),
            after: Some(&after_json),
            actor,
            occurred_at: now,
        },
    )?;
    Ok(after)
}

fn expire_armed_attempts(
    tx: &Transaction<'_>,
    actor: &MutationActor,
    now: &str,
) -> Result<usize, FailureServiceError> {
    let mut statement = tx
        .prepare(
            r#"
            SELECT id
            FROM failure_verification_attempts
            WHERE status = 'armed' AND run_token_expires_at <= ?1
            ORDER BY created_at, id
            "#,
        )
        .map_err(db_error("list_expired_verification_attempts"))?;
    let ids = statement
        .query_map(params![now], |row| row.get::<_, String>(0))
        .map_err(db_error("list_expired_verification_attempts"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error("list_expired_verification_attempts"))?;
    drop(statement);
    let mut expired = 0;
    for id in ids {
        let attempt_id = VerificationAttemptId::parse(id)?;
        let Some(before) = read_verification_attempt(tx, &attempt_id)? else {
            continue;
        };
        terminally_fail_attempt(
            tx,
            &before,
            "verification_token_expired",
            "The verification launch capability expired before binding.",
            actor,
            now,
        )?;
        expired += 1;
    }
    Ok(expired)
}

fn active_controller_reason(
    tx: &Transaction<'_>,
) -> Result<Option<&'static str>, FailureServiceError> {
    let replay: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM replay_sessions WHERE status IN ('armed', 'running'))",
            [],
            |row| row.get(0),
        )
        .map_err(db_error("read_active_replay_for_verification"))?;
    if replay {
        return Ok(Some("replay_active"));
    }
    let branch: bool = tx
        .query_row(
            r#"
            SELECT EXISTS(
              SELECT 1 FROM branch_attempts
              WHERE status IN ('armed', 'replaying', 'waiting', 'running_live')
            )
            "#,
            [],
            |row| row.get(0),
        )
        .map_err(db_error("read_active_branch_for_verification"))?;
    Ok(branch.then_some("controlled_branch_active"))
}

fn bind_receipt(
    attempt: &VerificationAttempt,
) -> Result<VerificationBindReceipt, FailureServiceError> {
    Ok(VerificationBindReceipt {
        protocol_version: attempt.protocol_version,
        mode: "managed".into(),
        attempt_id: attempt.id.clone(),
        purpose: attempt.purpose,
        trace_id: attempt.bound_trace_id.clone().ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "verification_attempt",
                attempt.id.as_str(),
                "bound trace is missing",
            )
        })?,
        root_span_id: attempt.bound_runtime_span_id.clone().ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "verification_attempt",
                attempt.id.as_str(),
                "bound root span is missing",
            )
        })?,
        boundary_checks_required: true,
    })
}

fn canonical_json_and_digest(value: &Value) -> Result<(String, String), FailureServiceError> {
    let bytes = serde_json::to_vec(value)
        .map_err(|_| FailureServiceError::internal("serialize_verification_snapshot", false))?;
    let digest = hex::encode(Sha256::digest(&bytes));
    let canonical = String::from_utf8(bytes)
        .map_err(|_| FailureServiceError::internal("serialize_verification_snapshot", false))?;
    Ok((canonical, digest))
}

fn audit_no_override_trace(
    attempt: &VerificationAttempt,
    canonical: &Value,
) -> Result<Value, FailureServiceError> {
    let root_span_id = attempt.bound_runtime_span_id.as_deref().ok_or_else(|| {
        FailureServiceError::evidence_corrupt(
            "verification_attempt",
            attempt.id.as_str(),
            "bound root span is missing",
        )
    })?;
    let spans = canonical
        .get("spans")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "verification_trace",
                attempt.id.as_str(),
                "captured spans are missing",
            )
        })?;
    let expected = [
        (semconv::attr::VERIFICATION_ATTEMPT_ID, attempt.id.as_str()),
        (
            semconv::attr::VERIFICATION_PURPOSE,
            attempt.purpose.as_str(),
        ),
        (semconv::attr::VERIFICATION_PROTOCOL_VERSION, "1"),
        (semconv::attr::VERIFICATION_ROOT_SPAN_ID, root_span_id),
        (semconv::attr::VERIFICATION_NO_OVERRIDES, "true"),
    ];
    let mut debrix_span_count = 0_i64;
    let mut root_seen = false;
    for span in spans {
        let span_id = span
            .get("spanId")
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        let is_root = span_id == root_span_id;
        let is_debrix_span = span.get("debrixKind").is_some_and(Value::is_string);
        if is_root {
            root_seen = true;
            if !is_debrix_span {
                return Err(FailureServiceError::no_override_violation(
                    attempt.id.as_str(),
                    span_id,
                    "the bound root is not a Debrix-owned span",
                ));
            }
        }
        let attributes = span
            .get("attributes")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                FailureServiceError::evidence_corrupt(
                    "verification_span",
                    span_id,
                    "captured attributes are missing",
                )
            })?;
        let mut values = std::collections::HashMap::<&str, &str>::new();
        for attribute in attributes {
            let Some(key) = attribute.get("key").and_then(Value::as_str) else {
                return Err(FailureServiceError::evidence_corrupt(
                    "verification_span",
                    span_id,
                    "an attribute key is invalid",
                ));
            };
            let Some(value) = attribute.get("value").and_then(Value::as_str) else {
                return Err(FailureServiceError::evidence_corrupt(
                    "verification_span",
                    span_id,
                    "an attribute value is invalid",
                ));
            };
            if key == semconv::attr::STUB {
                return Err(FailureServiceError::no_override_violation(
                    attempt.id.as_str(),
                    span_id,
                    "debrix.stub is present",
                ));
            }
            if key.starts_with("debrix.control.") {
                return Err(FailureServiceError::no_override_violation(
                    attempt.id.as_str(),
                    span_id,
                    "a debrix.control attribute is present",
                ));
            }
            if values.insert(key, value).is_some() && key.starts_with("debrix.verification.") {
                return Err(FailureServiceError::no_override_violation(
                    attempt.id.as_str(),
                    span_id,
                    "a verification attribute is duplicated",
                ));
            }
        }
        if is_debrix_span {
            debrix_span_count += 1;
            for (key, expected_value) in expected {
                if values.get(key).copied() != Some(expected_value) {
                    return Err(FailureServiceError::no_override_violation(
                        attempt.id.as_str(),
                        span_id,
                        &format!("{key} does not match the bound attempt"),
                    ));
                }
            }
        } else if values
            .keys()
            .any(|key| key.starts_with("debrix.verification."))
        {
            return Err(FailureServiceError::no_override_violation(
                attempt.id.as_str(),
                span_id,
                "a non-Debrix span carries verification provenance",
            ));
        }
    }
    if !root_seen {
        return Err(FailureServiceError::evidence_corrupt(
            "verification_trace",
            attempt.id.as_str(),
            "the bound root span is missing",
        ));
    }
    if debrix_span_count == 0 {
        return Err(FailureServiceError::evidence_corrupt(
            "verification_trace",
            attempt.id.as_str(),
            "the trace has no Debrix-owned spans",
        ));
    }
    Ok(json!({
        "schema": "debrix.no-override-audit.v1",
        "schemaVersion": 1,
        "attemptId": attempt.id.as_str(),
        "traceId": attempt.bound_trace_id,
        "rootSpanId": root_span_id,
        "debrixSpanCount": debrix_span_count,
        "stubAttributes": 0,
        "controlAttributes": 0,
        "matchingVerificationProvenance": true,
    }))
}

fn verification_payloads_pending(canonical: &Value) -> Result<bool, FailureServiceError> {
    let captured = canonical
        .get("payloads")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "verification_trace",
                "payloads",
                "captured payload list is missing",
            )
        })?
        .iter()
        .filter_map(|payload| payload.get("sha256").and_then(Value::as_str))
        .collect::<std::collections::HashSet<_>>();
    let spans = canonical
        .get("spans")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "verification_trace",
                "spans",
                "captured spans are missing",
            )
        })?;
    for span in spans {
        let span_id = span
            .get("spanId")
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        let attributes = span
            .get("attributes")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                FailureServiceError::evidence_corrupt(
                    "verification_span",
                    span_id,
                    "captured attributes are missing",
                )
            })?;
        for attribute in attributes {
            let key = attribute.get("key").and_then(Value::as_str);
            if !matches!(
                key,
                Some(
                    semconv::attr::MESSAGES_BLOB_REF
                        | semconv::attr::RESPONSE_BLOB_REF
                        | semconv::attr::PAYLOAD_BLOB_REF
                )
            ) {
                continue;
            }
            let raw = attribute
                .get("value")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let Some(sha) = raw.strip_prefix("sha256:") else {
                return Err(FailureServiceError::evidence_corrupt(
                    "verification_span",
                    span_id,
                    "a payload reference is invalid",
                ));
            };
            if sha.len() != 64
                || sha
                    .bytes()
                    .any(|byte| !byte.is_ascii_digit() && !matches!(byte, b'a'..=b'f'))
            {
                return Err(FailureServiceError::evidence_corrupt(
                    "verification_span",
                    span_id,
                    "a payload reference digest is invalid",
                ));
            }
            if !captured.contains(sha) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn read_verification_snapshot(
    conn: &Connection,
    attempt_id: &VerificationAttemptId,
) -> Result<Option<VerificationSnapshot>, FailureServiceError> {
    conn.query_row(
        r#"
        SELECT id, failure_id, source_trace_id, schema_version, captured_at,
               canonical_json, digest_sha256, span_count, payload_count
        FROM failure_verification_snapshots
        WHERE attempt_id = ?1
        "#,
        params![attempt_id.as_str()],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, i64>(7)?,
                row.get::<_, i64>(8)?,
            ))
        },
    )
    .optional()
    .map_err(db_error("read_verification_snapshot"))?
    .map(
        |(
            id,
            failure_id,
            source_trace_id,
            schema_version,
            captured_at,
            canonical_json,
            digest_sha256,
            span_count,
            payload_count,
        )| {
            Ok(VerificationSnapshot {
                id: VerificationSnapshotId::parse(id)?,
                failure_id: FailureId::parse(failure_id)?,
                attempt_id: attempt_id.clone(),
                source_trace_id,
                schema_version,
                captured_at,
                canonical: decode_json(
                    canonical_json,
                    "verification_snapshot",
                    attempt_id.as_str(),
                )?,
                digest_sha256,
                span_count,
                payload_count,
            })
        },
    )
    .transpose()
}

fn read_outcome_result(
    conn: &Connection,
    attempt_id: &VerificationAttemptId,
) -> Result<Option<OutcomeResult>, FailureServiceError> {
    conn.query_row(
        r#"
        SELECT id, failure_id, contract_id, contract_revision, result,
               validator_kind, validator_json, evidence_json, actor_kind,
               actor_label, evaluated_at
        FROM failure_outcome_results
        WHERE attempt_id = ?1
        "#,
        params![attempt_id.as_str()],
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
                row.get::<_, String>(8)?,
                row.get::<_, String>(9)?,
                row.get::<_, String>(10)?,
            ))
        },
    )
    .optional()
    .map_err(db_error("read_outcome_result"))?
    .map(
        |(
            id,
            failure_id,
            contract_id,
            contract_revision,
            result,
            validator_kind,
            validator_json,
            evidence_json,
            actor_kind,
            actor_label,
            evaluated_at,
        )| {
            let id = OutcomeResultId::parse(id)?;
            Ok(OutcomeResult {
                result: OutcomeResultValue::from_stored(&result, id.as_str())?,
                validator_kind: OutcomeContractType::from_stored(&validator_kind, id.as_str())?,
                validator: decode_json(validator_json, "outcome_result", id.as_str())?,
                evidence: decode_json(evidence_json, "outcome_result", id.as_str())?,
                actor: actor_from_stored(&actor_kind, actor_label, "outcome_result", id.as_str())?,
                id,
                failure_id: FailureId::parse(failure_id)?,
                attempt_id: attempt_id.clone(),
                contract_id: OutcomeContractId::parse(contract_id)?,
                contract_revision,
                evaluated_at,
            })
        },
    )
    .transpose()
}

fn read_fixed_proof_for_attempt(
    conn: &Connection,
    attempt_id: &VerificationAttemptId,
) -> Result<Option<FixedProof>, FailureServiceError> {
    conn.query_row(
        r#"
        SELECT id, failure_id, outcome_result_id, failure_version,
               actor_kind, actor_label, fixed_at
        FROM failure_fixed_proofs
        WHERE attempt_id = ?1
        "#,
        params![attempt_id.as_str()],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
            ))
        },
    )
    .optional()
    .map_err(db_error("read_fixed_proof"))?
    .map(
        |(
            id,
            failure_id,
            outcome_result_id,
            failure_version,
            actor_kind,
            actor_label,
            fixed_at,
        )| {
            let id = FixedProofId::parse(id)?;
            Ok(FixedProof {
                actor: actor_from_stored(&actor_kind, actor_label, "fixed_proof", id.as_str())?,
                id,
                failure_id: FailureId::parse(failure_id)?,
                attempt_id: attempt_id.clone(),
                outcome_result_id: OutcomeResultId::parse(outcome_result_id)?,
                failure_version,
                fixed_at,
            })
        },
    )
    .transpose()
}

fn read_latest_fixed_proof(
    conn: &Connection,
    failure_id: &FailureId,
) -> Result<Option<FixedProof>, FailureServiceError> {
    let attempt_id = conn
        .query_row(
            r#"
            SELECT attempt_id
            FROM failure_fixed_proofs
            WHERE failure_id = ?1
            ORDER BY fixed_at DESC, id DESC
            LIMIT 1
            "#,
            params![failure_id.as_str()],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(db_error("read_latest_fixed_proof"))?
        .map(VerificationAttemptId::parse)
        .transpose()?;
    attempt_id
        .map(|attempt_id| read_fixed_proof_for_attempt(conn, &attempt_id))
        .transpose()
        .map(Option::flatten)
}

fn result_compatibility(
    result: &OutcomeResult,
) -> Result<VerificationCompatibility, FailureServiceError> {
    let compatibility = result
        .evidence
        .get("compatibility")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "outcome_result",
                result.id.as_str(),
                "compatibility is missing",
            )
        })?;
    VerificationCompatibility::from_stored(compatibility, result.id.as_str())
}

fn regression_recipe_value(recipe: &RegressionRecipeInput) -> Value {
    json!({
        "schema": "debrix.regression-recipe.v1",
        "schemaVersion": 1,
        "executionOwner": recipe.execution_owner.as_str(),
        "provenance": recipe.provenance,
    })
}

fn read_regression_recipe(
    conn: &Connection,
    regression_id: &RegressionId,
    revision: i64,
) -> Result<Option<RegressionRecipeRevision>, FailureServiceError> {
    conn.query_row(
        r#"
        SELECT name, instructions, entrypoint_ref, recipe_json,
               actor_kind, actor_label, created_at
        FROM failure_regression_recipe_revisions
        WHERE regression_id = ?1 AND revision = ?2
        "#,
        params![regression_id.as_str(), revision],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
            ))
        },
    )
    .optional()
    .map_err(db_error("read_regression_recipe"))?
    .map(
        |(name, instructions, entrypoint_ref, recipe_json, actor_kind, actor_label, created_at)| {
            let recipe = decode_json(recipe_json, "regression_recipe", regression_id.as_str())?;
            let object = recipe.as_object().ok_or_else(|| {
                FailureServiceError::evidence_corrupt(
                    "regression_recipe",
                    regression_id.as_str(),
                    "stored recipe is not an object",
                )
            })?;
            if object.len() != 4
                || object.get("schema").and_then(Value::as_str)
                    != Some("debrix.regression-recipe.v1")
                || object.get("schemaVersion").and_then(Value::as_i64) != Some(1)
                || !object.get("provenance").is_some_and(Value::is_object)
            {
                return Err(FailureServiceError::evidence_corrupt(
                    "regression_recipe",
                    regression_id.as_str(),
                    "stored recipe schema is invalid",
                ));
            }
            let execution_owner = object
                .get("executionOwner")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    FailureServiceError::evidence_corrupt(
                        "regression_recipe",
                        regression_id.as_str(),
                        "stored execution owner is missing",
                    )
                })
                .and_then(|value| {
                    ExternalExecutionOwner::from_stored(value, regression_id.as_str())
                })?;
            Ok(RegressionRecipeRevision {
                regression_id: regression_id.clone(),
                revision,
                name,
                instructions,
                entrypoint_ref,
                execution_owner,
                provenance: object["provenance"].clone(),
                actor: actor_from_stored(
                    &actor_kind,
                    actor_label,
                    "regression_recipe",
                    regression_id.as_str(),
                )?,
                created_at,
            })
        },
    )
    .transpose()
}

fn recipe_matches_input(stored: &RegressionRecipeRevision, input: &RegressionRecipeInput) -> bool {
    stored.name == input.name
        && stored.instructions == input.instructions
        && stored.entrypoint_ref == input.entrypoint_ref
        && stored.execution_owner == input.execution_owner
        && stored.provenance == input.provenance
}

fn read_regression(
    conn: &Connection,
    regression_id: &RegressionId,
) -> Result<Option<FailureRegression>, FailureServiceError> {
    let stored = conn
        .query_row(
            r#"
            SELECT failure_id, source_attempt_id, source_outcome_result_id,
                   contract_id, contract_revision, actual_change_id,
                   actual_change_revision, original_snapshot_id,
                   original_snapshot_digest, verification_snapshot_id,
                   current_recipe_revision, status, version, created_at, updated_at
            FROM failure_regressions
            WHERE id = ?1
            "#,
            params![regression_id.as_str()],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, String>(7)?,
                    row.get::<_, String>(8)?,
                    row.get::<_, String>(9)?,
                    row.get::<_, i64>(10)?,
                    row.get::<_, String>(11)?,
                    row.get::<_, i64>(12)?,
                    row.get::<_, String>(13)?,
                    row.get::<_, String>(14)?,
                ))
            },
        )
        .optional()
        .map_err(db_error("read_regression"))?;
    let Some((
        failure_id,
        source_attempt_id,
        source_outcome_result_id,
        contract_id,
        contract_revision,
        actual_change_id,
        actual_change_revision,
        original_snapshot_id,
        original_snapshot_digest,
        verification_snapshot_id,
        current_recipe_revision,
        status,
        version,
        created_at,
        updated_at,
    )) = stored
    else {
        return Ok(None);
    };
    let mut statement = conn
        .prepare(
            r#"
            SELECT revision
            FROM failure_regression_recipe_revisions
            WHERE regression_id = ?1
            ORDER BY revision
            "#,
        )
        .map_err(db_error("list_regression_recipes"))?;
    let revisions = statement
        .query_map(params![regression_id.as_str()], |row| row.get::<_, i64>(0))
        .map_err(db_error("list_regression_recipes"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error("list_regression_recipes"))?;
    drop(statement);
    let recipes = revisions
        .into_iter()
        .map(|revision| {
            read_regression_recipe(conn, regression_id, revision)?.ok_or_else(|| {
                FailureServiceError::evidence_corrupt(
                    "regression",
                    regression_id.as_str(),
                    "a recipe revision is missing",
                )
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    if recipes.is_empty()
        || recipes.last().map(|recipe| recipe.revision) != Some(current_recipe_revision)
    {
        return Err(FailureServiceError::evidence_corrupt(
            "regression",
            regression_id.as_str(),
            "current recipe revision is invalid",
        ));
    }
    Ok(Some(FailureRegression {
        id: regression_id.clone(),
        failure_id: FailureId::parse(failure_id)?,
        source_attempt_id: VerificationAttemptId::parse(source_attempt_id)?,
        source_outcome_result_id: OutcomeResultId::parse(source_outcome_result_id)?,
        contract_id: OutcomeContractId::parse(contract_id)?,
        contract_revision,
        actual_change_id: ActualChangeId::parse(actual_change_id)?,
        actual_change_revision,
        original_snapshot_id,
        original_snapshot_digest,
        verification_snapshot_id: VerificationSnapshotId::parse(verification_snapshot_id)?,
        current_recipe_revision,
        status: RegressionStatus::from_stored(&status, regression_id.as_str())?,
        version,
        created_at,
        updated_at,
        recipes,
    }))
}

fn read_regression_detail(
    conn: &Connection,
    regression_id: &RegressionId,
) -> Result<Option<FailureRegressionDetail>, FailureServiceError> {
    let Some(regression) = read_regression(conn, regression_id)? else {
        return Ok(None);
    };
    let source_outcome_result = read_outcome_result(conn, &regression.source_attempt_id)?
        .ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "regression",
                regression_id.as_str(),
                "source outcome result is missing",
            )
        })?;
    if source_outcome_result.id != regression.source_outcome_result_id {
        return Err(FailureServiceError::evidence_corrupt(
            "regression",
            regression_id.as_str(),
            "source outcome result does not match",
        ));
    }
    let source_fixed_proof = read_fixed_proof_for_attempt(conn, &regression.source_attempt_id)?
        .ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "regression",
                regression_id.as_str(),
                "source Fixed proof is missing",
            )
        })?;
    let mut statement = conn
        .prepare(
            r#"
            SELECT id
            FROM failure_verification_attempts
            WHERE regression_id = ?1
            ORDER BY created_at DESC, id DESC
            "#,
        )
        .map_err(db_error("list_regression_attempts"))?;
    let ids = statement
        .query_map(params![regression_id.as_str()], |row| {
            row.get::<_, String>(0)
        })
        .map_err(db_error("list_regression_attempts"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error("list_regression_attempts"))?;
    drop(statement);
    let mut history = Vec::with_capacity(ids.len());
    for id in ids {
        let id = VerificationAttemptId::parse(id)?;
        let attempt = read_verification_attempt(conn, &id)?.ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "regression",
                regression_id.as_str(),
                "a rerun attempt is missing",
            )
        })?;
        let outcome_result = read_outcome_result(conn, &id)?;
        let compatibility = if outcome_result.is_some() {
            Some(current_verification_compatibility(conn, &attempt)?)
        } else {
            None
        };
        history.push(RegressionRerunHistory {
            current_recipe: attempt.regression_recipe_revision
                == Some(regression.current_recipe_revision),
            attempt,
            outcome_result,
            compatibility,
        });
    }
    let recurrence_state = history
        .iter()
        .find(|item| item.current_recipe)
        .map(|item| match item.attempt.status {
            VerificationAttemptStatus::Armed => RegressionRecurrenceState::Armed,
            VerificationAttemptStatus::Bound => RegressionRecurrenceState::Bound,
            VerificationAttemptStatus::AwaitingResult => RegressionRecurrenceState::AwaitingResult,
            VerificationAttemptStatus::Passed => RegressionRecurrenceState::Passed,
            VerificationAttemptStatus::Failed => {
                if item.compatibility == Some(VerificationCompatibility::Current) {
                    RegressionRecurrenceState::RecurrenceDetected
                } else {
                    RegressionRecurrenceState::FailedHistorical
                }
            }
            VerificationAttemptStatus::Inconclusive => RegressionRecurrenceState::Inconclusive,
            VerificationAttemptStatus::Cancelled => RegressionRecurrenceState::Cancelled,
            VerificationAttemptStatus::ControlFailed => RegressionRecurrenceState::ControlFailed,
        })
        .unwrap_or_else(|| {
            if history
                .iter()
                .any(|item| item.attempt.status == VerificationAttemptStatus::Failed)
            {
                RegressionRecurrenceState::FailedHistorical
            } else {
                RegressionRecurrenceState::NotRun
            }
        });
    Ok(Some(FailureRegressionDetail {
        regression,
        recurrence_state,
        source_fixed_proof,
        source_outcome_result,
        history,
    }))
}

fn read_verification_completion(
    tx: &Transaction<'_>,
    attempt_id: &VerificationAttemptId,
) -> Result<Option<VerificationCompletion>, FailureServiceError> {
    let Some(outcome_result) = read_outcome_result(tx, attempt_id)? else {
        return Ok(None);
    };
    let attempt = read_verification_attempt(tx, attempt_id)?
        .ok_or_else(|| FailureServiceError::internal("read_completion_attempt", false))?;
    if attempt.failure_id != outcome_result.failure_id {
        return Err(FailureServiceError::evidence_corrupt(
            "outcome_result",
            outcome_result.id.as_str(),
            "Failure identity does not match the attempt",
        ));
    }
    let failure = read_failure(tx, &attempt.failure_id)?
        .ok_or_else(|| FailureServiceError::failure_not_found(&attempt.failure_id, None))?;
    let compatibility = result_compatibility(&outcome_result)?;
    let fixed_proof = read_fixed_proof_for_attempt(tx, attempt_id)?;
    Ok(Some(VerificationCompletion {
        attempt,
        outcome_result,
        compatibility,
        fixed_proof,
        failure,
    }))
}

fn current_verification_compatibility(
    conn: &Connection,
    attempt: &VerificationAttempt,
) -> Result<VerificationCompatibility, FailureServiceError> {
    let current = conn
        .query_row(
            r#"
            SELECT contract.id, contract.current_revision,
                   actual_change.id, actual_change.current_revision
            FROM failure_outcome_contracts contract
            JOIN failure_actual_changes actual_change
              ON actual_change.failure_id = contract.failure_id
            WHERE contract.failure_id = ?1
            "#,
            params![attempt.failure_id.as_str()],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            },
        )
        .optional()
        .map_err(db_error("read_current_verification_revisions"))?
        .ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "verification_attempt",
                attempt.id.as_str(),
                "current contract or actual change is missing",
            )
        })?;
    let contract_current =
        current.0 == attempt.contract_id.as_str() && current.1 == attempt.contract_revision;
    let change_current = current.2 == attempt.actual_change_id.as_str()
        && current.3 == attempt.actual_change_revision;
    Ok(match (contract_current, change_current) {
        (true, true) => VerificationCompatibility::Current,
        (false, true) => VerificationCompatibility::StaleContract,
        (true, false) => VerificationCompatibility::StaleActualChange,
        (false, false) => VerificationCompatibility::StaleContractAndActualChange,
    })
}

struct PinnedOutcomeContract {
    kind: OutcomeContractType,
    definition: Value,
}

fn read_pinned_outcome_contract(
    conn: &Connection,
    attempt: &VerificationAttempt,
) -> Result<PinnedOutcomeContract, FailureServiceError> {
    let (contract_type, definition_json) = conn
        .query_row(
            r#"
            SELECT contract_type, definition_json
            FROM failure_outcome_contract_revisions
            WHERE contract_id = ?1 AND revision = ?2
            "#,
            params![attempt.contract_id.as_str(), attempt.contract_revision],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(db_error("read_pinned_human_contract"))?
        .ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "outcome_contract_revision",
                attempt.contract_id.as_str(),
                "the pinned contract revision is missing",
            )
        })?;
    let kind = OutcomeContractType::from_stored(&contract_type, attempt.contract_id.as_str())?;
    let definition = decode_json(
        definition_json,
        "outcome_contract_revision",
        attempt.contract_id.as_str(),
    )?;
    Ok(PinnedOutcomeContract { kind, definition })
}

fn require_validator_kind(
    attempt: &VerificationAttempt,
    pinned: OutcomeContractType,
    submitted: OutcomeContractType,
) -> Result<(), FailureServiceError> {
    if pinned != submitted {
        return Err(FailureServiceError::validator_mismatch(
            attempt.id.as_str(),
            pinned.as_str(),
            submitted.as_str(),
        ));
    }
    Ok(())
}

fn decode_pinned_definition<T: serde::de::DeserializeOwned>(
    attempt: &VerificationAttempt,
    value: Value,
) -> Result<T, FailureServiceError> {
    serde_json::from_value(value).map_err(|_| {
        FailureServiceError::evidence_corrupt(
            "outcome_contract_revision",
            attempt.contract_id.as_str(),
            "the pinned definition does not match definition version 1",
        )
    })
}

struct VerificationEvidenceContext {
    snapshot: VerificationSnapshot,
    audit: Value,
    trace_id: String,
    root_span_id: String,
}

fn read_verified_evidence_context(
    conn: &Connection,
    attempt: &VerificationAttempt,
) -> Result<VerificationEvidenceContext, FailureServiceError> {
    let snapshot = read_verification_snapshot(conn, &attempt.id)?.ok_or_else(|| {
        FailureServiceError::evidence_corrupt(
            "verification_attempt",
            attempt.id.as_str(),
            "immutable verification evidence is missing",
        )
    })?;
    let audit = attempt.no_override_audit.clone().ok_or_else(|| {
        FailureServiceError::evidence_corrupt(
            "verification_attempt",
            attempt.id.as_str(),
            "the no-override audit is missing",
        )
    })?;
    let trace_id = attempt.bound_trace_id.clone().ok_or_else(|| {
        FailureServiceError::evidence_corrupt(
            "verification_attempt",
            attempt.id.as_str(),
            "the bound trace ID is missing",
        )
    })?;
    let root_span_id = attempt.bound_runtime_span_id.clone().ok_or_else(|| {
        FailureServiceError::evidence_corrupt(
            "verification_attempt",
            attempt.id.as_str(),
            "the verification root span ID is missing",
        )
    })?;
    let (_, canonical_digest) = canonical_json_and_digest(&snapshot.canonical)?;
    if snapshot.schema_version != 1
        || snapshot.canonical.get("schema").and_then(Value::as_str)
            != Some("debrix.verification-snapshot.v1")
        || snapshot
            .canonical
            .get("schemaVersion")
            .and_then(Value::as_i64)
            != Some(1)
        || canonical_digest != snapshot.digest_sha256
        || snapshot.failure_id != attempt.failure_id
        || snapshot.attempt_id != attempt.id
        || snapshot.source_trace_id != trace_id
        || snapshot.canonical.pointer("/verification/attemptId")
            != Some(&Value::String(attempt.id.as_str().into()))
        || snapshot.canonical.pointer("/verification/rootSpanId")
            != Some(&Value::String(root_span_id.clone()))
        || snapshot.canonical.pointer("/verification/noOverrideAudit") != Some(&audit)
        || audit.get("matchingVerificationProvenance") != Some(&Value::Bool(true))
    {
        return Err(FailureServiceError::evidence_corrupt(
            "verification_snapshot",
            snapshot.id.as_str(),
            "the immutable snapshot does not match the audited attempt",
        ));
    }
    Ok(VerificationEvidenceContext {
        snapshot,
        audit,
        trace_id,
        root_span_id,
    })
}

fn require_outcome_attempt(
    attempt: &VerificationAttempt,
    expected_version: i64,
) -> Result<(), FailureServiceError> {
    if attempt.status != VerificationAttemptStatus::AwaitingResult {
        return Err(FailureServiceError::verification_conflict(
            attempt.id.as_str(),
            "attempt_is_not_awaiting_result",
        ));
    }
    if attempt.version != expected_version {
        return Err(FailureServiceError::version_conflict(
            "verification_attempt",
            attempt.id.as_str(),
            expected_version,
            attempt.version,
        ));
    }
    Ok(())
}

fn outcome_evidence(
    schema: &str,
    mut specific: serde_json::Map<String, Value>,
    attempt: &VerificationAttempt,
    context: &VerificationEvidenceContext,
    compatibility: VerificationCompatibility,
) -> Value {
    specific.insert("schema".into(), Value::String(schema.into()));
    specific.insert("schemaVersion".into(), Value::from(1));
    specific.insert(
        "verificationSnapshot".into(),
        json!({
            "id": context.snapshot.id.as_str(),
            "digestSha256": context.snapshot.digest_sha256,
        }),
    );
    specific.insert(
        "trace".into(),
        json!({
            "traceId": context.trace_id,
            "rootSpanId": context.root_span_id,
        }),
    );
    specific.insert("noOverrideAudit".into(), context.audit.clone());
    specific.insert(
        "contract".into(),
        json!({
            "id": attempt.contract_id.as_str(),
            "revision": attempt.contract_revision,
        }),
    );
    specific.insert(
        "actualChange".into(),
        json!({
            "id": attempt.actual_change_id.as_str(),
            "revision": attempt.actual_change_revision,
        }),
    );
    specific.insert(
        "compatibility".into(),
        Value::String(compatibility.as_str().into()),
    );
    specific.insert(
        "purpose".into(),
        Value::String(attempt.purpose.as_str().into()),
    );
    specific.insert(
        "regression".into(),
        attempt
            .regression_id
            .as_ref()
            .map(|regression_id| {
                json!({
                    "id": regression_id.as_str(),
                    "recipeRevision": attempt.regression_recipe_revision,
                })
            })
            .unwrap_or(Value::Null),
    );
    Value::Object(specific)
}

#[allow(clippy::too_many_arguments)]
fn complete_outcome_transaction(
    db: &Db,
    tx: &Transaction<'_>,
    before: &VerificationAttempt,
    result: OutcomeResultValue,
    validator_kind: OutcomeContractType,
    validator: Value,
    evidence: Value,
    compatibility: VerificationCompatibility,
    actor: &MutationActor,
    now: &str,
) -> Result<VerificationCompletion, FailureServiceError> {
    let before_failure = read_failure(tx, &before.failure_id)?
        .ok_or_else(|| FailureServiceError::failure_not_found(&before.failure_id, None))?;
    if before.purpose == VerificationPurpose::FixVerification
        && result == OutcomeResultValue::Passed
        && compatibility == VerificationCompatibility::Current
        && before_failure.status == FailureStatus::Fixed
    {
        return Err(FailureServiceError::invalid_transition("fixed", "fixed"));
    }
    let result_id = OutcomeResultId::generate();
    let validator_json = serde_json::to_string(&validator)
        .map_err(|_| FailureServiceError::internal("serialize_outcome_validator", false))?;
    let evidence_json = serde_json::to_string(&evidence)
        .map_err(|_| FailureServiceError::internal("serialize_outcome_evidence", false))?;
    tx.execute(
        r#"
        INSERT INTO failure_outcome_results (
          id, failure_id, attempt_id, contract_id, contract_revision,
          result, validator_kind, validator_json, evidence_json,
          actor_kind, actor_label, evaluated_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
        "#,
        params![
            result_id.as_str(),
            before.failure_id.as_str(),
            before.id.as_str(),
            before.contract_id.as_str(),
            before.contract_revision,
            result.as_str(),
            validator_kind.as_str(),
            validator_json,
            evidence_json,
            actor.kind.as_str(),
            actor.label,
            now,
        ],
    )
    .map_err(db_error("insert_outcome_result"))?;
    let changed = tx
        .execute(
            r#"
            UPDATE failure_verification_attempts
            SET status = ?1, updated_at = ?2, completed_at = ?2,
                version = version + 1
            WHERE id = ?3 AND version = ?4 AND status = 'awaiting_result'
            "#,
            params![result.as_str(), now, before.id.as_str(), before.version],
        )
        .map_err(db_error("complete_outcome_attempt"))?;
    if changed != 1 {
        return Err(FailureServiceError::version_conflict(
            "verification_attempt",
            before.id.as_str(),
            before.version,
            before.version + 1,
        ));
    }
    let outcome_result = read_outcome_result(tx, &before.id)?
        .ok_or_else(|| FailureServiceError::internal("read_outcome_result", false))?;
    let outcome_json = serde_json::to_value(&outcome_result)
        .map_err(|_| FailureServiceError::internal("serialize_outcome_result", false))?;
    append_activity(
        tx,
        &before.failure_id,
        ActivityAppend {
            event_kind: "outcome_result_recorded",
            subject_type: "outcome_result",
            subject_id: result_id.as_str(),
            before: None,
            after: Some(&outcome_json),
            actor,
            occurred_at: now,
        },
    )?;
    let after_attempt = read_verification_attempt(tx, &before.id)?
        .ok_or_else(|| FailureServiceError::internal("read_completed_attempt", false))?;
    let before_attempt_json = serde_json::to_value(before)
        .map_err(|_| FailureServiceError::internal("serialize_verification_attempt", false))?;
    let after_attempt_json = serde_json::to_value(&after_attempt)
        .map_err(|_| FailureServiceError::internal("serialize_verification_attempt", false))?;
    append_activity(
        tx,
        &before.failure_id,
        ActivityAppend {
            event_kind: match result {
                OutcomeResultValue::Passed => "verification_passed",
                OutcomeResultValue::Failed => "verification_failed",
                OutcomeResultValue::Inconclusive => "verification_inconclusive",
            },
            subject_type: "verification_attempt",
            subject_id: before.id.as_str(),
            before: Some(&before_attempt_json),
            after: Some(&after_attempt_json),
            actor,
            occurred_at: now,
        },
    )?;
    if before.purpose == VerificationPurpose::FixVerification
        && result == OutcomeResultValue::Passed
        && compatibility == VerificationCompatibility::Current
    {
        let changed = tx
            .execute(
                r#"
                UPDATE failures
                SET status = 'fixed', version = version + 1,
                    updated_at = ?1, last_activity_at = ?1
                WHERE id = ?2 AND version = ?3 AND status != 'fixed'
                "#,
                params![now, before.failure_id.as_str(), before_failure.version],
            )
            .map_err(db_error("mark_failure_fixed"))?;
        if changed != 1 {
            return Err(FailureServiceError::version_conflict(
                "failure",
                before.failure_id.as_str(),
                before_failure.version,
                before_failure.version + 1,
            ));
        }
        let proof_id = FixedProofId::generate();
        tx.execute(
            r#"
            INSERT INTO failure_fixed_proofs (
              id, failure_id, attempt_id, outcome_result_id,
              failure_version, actor_kind, actor_label, fixed_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            "#,
            params![
                proof_id.as_str(),
                before.failure_id.as_str(),
                before.id.as_str(),
                result_id.as_str(),
                before_failure.version + 1,
                actor.kind.as_str(),
                actor.label,
                now,
            ],
        )
        .map_err(db_error("insert_fixed_proof"))?;
        let fixed_proof = read_fixed_proof_for_attempt(tx, &before.id)?
            .ok_or_else(|| FailureServiceError::internal("read_fixed_proof", false))?;
        let after_failure = read_failure(tx, &before.failure_id)?
            .ok_or_else(|| FailureServiceError::failure_not_found(&before.failure_id, None))?;
        let fixed_json = json!({
            "failure": after_failure,
            "proof": fixed_proof,
        });
        let before_failure_json = serde_json::to_value(&before_failure)
            .map_err(|_| FailureServiceError::internal("serialize_failure", false))?;
        append_activity(
            tx,
            &before.failure_id,
            ActivityAppend {
                event_kind: "failure_fixed",
                subject_type: "fixed_proof",
                subject_id: proof_id.as_str(),
                before: Some(&before_failure_json),
                after: Some(&fixed_json),
                actor,
                occurred_at: now,
            },
        )?;
    } else {
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, before.failure_id.as_str()],
        )
        .map_err(db_error("touch_outcome_failure"))?;
    }
    let analytics_name = if before.purpose == VerificationPurpose::RegressionRerun {
        super::analytics::AnalyticsEventName::RegressionCompleted
    } else {
        super::analytics::AnalyticsEventName::VerificationCompleted
    };
    let mut analytics_event =
        super::analytics::AnalyticsEvent::new(analytics_name, before.id.as_str());
    analytics_event.failure_id = Some(before.failure_id.as_str().to_string());
    analytics_event.outcome = Some(result.as_str());
    analytics_event.duration_bucket = Some(super::analytics::duration_bucket_between(
        &before.created_at,
        now,
    ));
    analytics_event.actor_channel = Some(match actor.kind {
        ActorKind::DesktopUser => "desktop",
        ActorKind::IdeAgent => "mcp",
        ActorKind::System => "system",
    });
    db.enqueue_analytics_tx(tx, &analytics_event)
        .map_err(db_error("enqueue_verification_completed_analytics"))?;
    if before.purpose == VerificationPurpose::FixVerification
        && result == OutcomeResultValue::Passed
        && compatibility == VerificationCompatibility::Current
    {
        let mut resolved = super::analytics::AnalyticsEvent::new(
            super::analytics::AnalyticsEventName::FailureResolved,
            before.id.as_str(),
        );
        resolved.failure_id = Some(before.failure_id.as_str().to_string());
        resolved.outcome = Some("fixed");
        resolved.duration_bucket = analytics_event.duration_bucket;
        resolved.actor_channel = analytics_event.actor_channel;
        db.enqueue_analytics_tx(tx, &resolved)
            .map_err(db_error("enqueue_failure_resolved_analytics"))?;
    }
    read_verification_completion(tx, &before.id)?
        .ok_or_else(|| FailureServiceError::internal("read_outcome_completion", false))
}

struct OutcomeDraft {
    result: OutcomeResultValue,
    validator_kind: OutcomeContractType,
    validator: Value,
    evidence_schema: &'static str,
    evidence_specific: serde_json::Map<String, Value>,
}

fn external_outcome_draft(
    attempt: &VerificationAttempt,
    pinned: PinnedOutcomeContract,
    submission: &ExternalValidatorSubmission,
    semantic_submission: Value,
) -> Result<OutcomeDraft, FailureServiceError> {
    require_validator_kind(attempt, pinned.kind, submission.kind())?;
    match submission {
        ExternalValidatorSubmission::DeterministicTest {
            result,
            test_ref,
            summary,
            assertion_ref,
            exit_code,
            provenance,
        } => {
            let definition: DeterministicTestDefinition =
                decode_pinned_definition(attempt, pinned.definition)?;
            if definition.test_ref != *test_ref {
                return Err(FailureServiceError::validator_mismatch(
                    attempt.id.as_str(),
                    &definition.test_ref,
                    test_ref,
                ));
            }
            let validator = json!({
                "schema": "debrix.deterministic-test-validator.v1",
                "schemaVersion": 1,
                "kind": OutcomeContractType::DeterministicTest.as_str(),
                "label": provenance.producer,
                "version": 1,
                "executionOwner": provenance.execution_owner.as_str(),
                "testRef": definition.test_ref,
                "instructions": definition.instructions,
            });
            let mut evidence_specific = serde_json::Map::new();
            evidence_specific.insert("submission".into(), semantic_submission);
            evidence_specific.insert("testRef".into(), Value::String(test_ref.clone()));
            evidence_specific.insert("summary".into(), Value::String(summary.clone()));
            evidence_specific.insert(
                "assertionRef".into(),
                assertion_ref
                    .as_ref()
                    .map(|value| Value::String(value.clone()))
                    .unwrap_or(Value::Null),
            );
            evidence_specific.insert(
                "exitCode".into(),
                exit_code.map(Value::from).unwrap_or(Value::Null),
            );
            evidence_specific.insert(
                "provenance".into(),
                serde_json::to_value(provenance)
                    .map_err(|_| FailureServiceError::internal("serialize_provenance", false))?,
            );
            Ok(OutcomeDraft {
                result: *result,
                validator_kind: OutcomeContractType::DeterministicTest,
                validator,
                evidence_schema: "debrix.deterministic-test-evidence.v1",
                evidence_specific,
            })
        }
        ExternalValidatorSubmission::StatePredicate {
            result,
            state_ref,
            assertion_ref,
            summary,
            provenance,
        } => {
            let definition: StatePredicateDefinition =
                decode_pinned_definition(attempt, pinned.definition)?;
            if definition.state_ref != *state_ref {
                return Err(FailureServiceError::validator_mismatch(
                    attempt.id.as_str(),
                    &definition.state_ref,
                    state_ref,
                ));
            }
            let validator = json!({
                "schema": "debrix.state-predicate-validator.v1",
                "schemaVersion": 1,
                "kind": OutcomeContractType::StatePredicate.as_str(),
                "label": provenance.producer,
                "version": 1,
                "executionOwner": provenance.execution_owner.as_str(),
                "stateRef": definition.state_ref,
                "expression": definition.expression,
                "instructions": definition.instructions,
            });
            let mut evidence_specific = serde_json::Map::new();
            evidence_specific.insert("submission".into(), semantic_submission);
            evidence_specific.insert("stateRef".into(), Value::String(state_ref.clone()));
            evidence_specific.insert("assertionRef".into(), Value::String(assertion_ref.clone()));
            evidence_specific.insert("summary".into(), Value::String(summary.clone()));
            evidence_specific.insert(
                "provenance".into(),
                serde_json::to_value(provenance)
                    .map_err(|_| FailureServiceError::internal("serialize_provenance", false))?,
            );
            Ok(OutcomeDraft {
                result: *result,
                validator_kind: OutcomeContractType::StatePredicate,
                validator,
                evidence_schema: "debrix.state-predicate-evidence.v1",
                evidence_specific,
            })
        }
        ExternalValidatorSubmission::ProbabilisticJudge {
            model,
            scores,
            inconclusive_reason,
            provenance,
        } => {
            let definition: ProbabilisticJudgeDefinition =
                decode_pinned_definition(attempt, pinned.definition)?;
            if definition.model != *model {
                return Err(FailureServiceError::validator_mismatch(
                    attempt.id.as_str(),
                    &definition.model,
                    model,
                ));
            }
            let expected_samples = usize::try_from(definition.samples).map_err(|_| {
                FailureServiceError::evidence_corrupt(
                    "outcome_contract_revision",
                    attempt.contract_id.as_str(),
                    "the pinned probabilistic sample count is invalid",
                )
            })?;
            let (result, mean) = if let Some(reason) = inconclusive_reason {
                if scores.len() >= expected_samples {
                    return Err(FailureServiceError::validation(
                        "submission.scores",
                        "an inconclusive judge submission must contain fewer than the pinned samples",
                    ));
                }
                if reason.is_empty() {
                    return Err(FailureServiceError::validation(
                        "submission.inconclusiveReason",
                        "must explain why the judge did not complete",
                    ));
                }
                (OutcomeResultValue::Inconclusive, None)
            } else {
                if scores.len() != expected_samples {
                    return Err(FailureServiceError::validation(
                        "submission.scores",
                        "must exactly match the pinned sample count",
                    ));
                }
                let raw_mean = scores.iter().sum::<f64>() / definition.samples as f64;
                let mean = (raw_mean * 1_000_000_000_000.0).round() / 1_000_000_000_000.0;
                (
                    if mean >= definition.threshold {
                        OutcomeResultValue::Passed
                    } else {
                        OutcomeResultValue::Failed
                    },
                    Some(mean),
                )
            };
            let rubric_digest = hex::encode(Sha256::digest(definition.rubric.as_bytes()));
            let validator = json!({
                "schema": "debrix.probabilistic-judge-validator.v1",
                "schemaVersion": 1,
                "kind": OutcomeContractType::ProbabilisticJudge.as_str(),
                "label": provenance.producer,
                "version": 1,
                "executionOwner": provenance.execution_owner.as_str(),
                "probabilistic": true,
                "model": definition.model,
                "rubric": definition.rubric,
                "threshold": definition.threshold,
                "samples": definition.samples,
            });
            let mut evidence_specific = serde_json::Map::new();
            evidence_specific.insert("submission".into(), semantic_submission);
            evidence_specific.insert("model".into(), Value::String(model.clone()));
            evidence_specific.insert("scores".into(), json!(scores));
            evidence_specific.insert("mean".into(), mean.map(Value::from).unwrap_or(Value::Null));
            evidence_specific.insert("threshold".into(), Value::from(definition.threshold));
            evidence_specific.insert("sampleCount".into(), Value::from(scores.len() as i64));
            evidence_specific.insert("pinnedSamples".into(), Value::from(definition.samples));
            evidence_specific.insert("rubricDigestSha256".into(), Value::String(rubric_digest));
            evidence_specific.insert(
                "inconclusiveReason".into(),
                inconclusive_reason
                    .as_ref()
                    .map(|value| Value::String(value.clone()))
                    .unwrap_or(Value::Null),
            );
            evidence_specific.insert(
                "provenance".into(),
                serde_json::to_value(provenance)
                    .map_err(|_| FailureServiceError::internal("serialize_provenance", false))?,
            );
            Ok(OutcomeDraft {
                result,
                validator_kind: OutcomeContractType::ProbabilisticJudge,
                validator,
                evidence_schema: "debrix.probabilistic-judge-evidence.v1",
                evidence_specific,
            })
        }
    }
}

struct SelectedTraceAttribute {
    span_id: String,
    value: String,
}

struct TracePredicateEvaluation {
    result: OutcomeResultValue,
    selected: Vec<SelectedTraceAttribute>,
    evaluation: Option<bool>,
    reason: Option<&'static str>,
}

fn evaluate_trace_predicate_definition(
    snapshot: &VerificationSnapshot,
    definition: &TracePredicateDefinition,
) -> Result<TracePredicateEvaluation, FailureServiceError> {
    if definition.subject != "trace" {
        return Err(FailureServiceError::evidence_corrupt(
            "outcome_contract_revision",
            snapshot.attempt_id.as_str(),
            "trace predicate subject is invalid",
        ));
    }
    let operator = definition.operator.as_str();
    if !matches!(
        operator,
        "eq" | "ne" | "exists" | "not_exists" | "contains" | "gte" | "gt" | "lte" | "lt"
    ) {
        return Err(FailureServiceError::evidence_corrupt(
            "outcome_contract_revision",
            snapshot.attempt_id.as_str(),
            "trace predicate operator is invalid",
        ));
    }
    let expected_valid = match (operator, definition.expected.as_ref()) {
        ("exists" | "not_exists", None) => true,
        ("contains", Some(Value::String(value))) => !value.is_empty(),
        ("gte" | "gt" | "lte" | "lt", Some(Value::Number(value))) => {
            value.as_f64().is_some_and(|value| value.is_finite())
        }
        ("eq" | "ne", Some(Value::String(_) | Value::Bool(_) | Value::Number(_))) => true,
        _ => false,
    };
    if !expected_valid {
        return Err(FailureServiceError::evidence_corrupt(
            "outcome_contract_revision",
            snapshot.attempt_id.as_str(),
            "trace predicate expected value is invalid for its operator",
        ));
    }
    let spans = snapshot
        .canonical
        .get("spans")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "verification_snapshot",
                snapshot.id.as_str(),
                "captured spans are missing",
            )
        })?;
    let mut selected = Vec::new();
    for span in spans {
        let span_id = span.get("spanId").and_then(Value::as_str).ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "verification_snapshot",
                snapshot.id.as_str(),
                "a captured span ID is missing",
            )
        })?;
        if !crate::verification::lowercase_span_id(span_id) {
            return Err(FailureServiceError::evidence_corrupt(
                "verification_snapshot",
                snapshot.id.as_str(),
                "a captured span ID is invalid",
            ));
        }
        let attributes = span
            .get("attributes")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                FailureServiceError::evidence_corrupt(
                    "verification_snapshot",
                    snapshot.id.as_str(),
                    "captured span attributes are missing",
                )
            })?;
        for attribute in attributes {
            let key = attribute
                .get("key")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    FailureServiceError::evidence_corrupt(
                        "verification_snapshot",
                        snapshot.id.as_str(),
                        "a captured attribute key is missing",
                    )
                })?;
            let value = attribute
                .get("value")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    FailureServiceError::evidence_corrupt(
                        "verification_snapshot",
                        snapshot.id.as_str(),
                        "a captured attribute value is invalid",
                    )
                })?;
            if key == definition.selector.attribute {
                selected.push(SelectedTraceAttribute {
                    span_id: span_id.into(),
                    value: value.into(),
                });
            }
        }
    }
    if operator == "exists" {
        let passed = !selected.is_empty();
        return Ok(TracePredicateEvaluation {
            result: if passed {
                OutcomeResultValue::Passed
            } else {
                OutcomeResultValue::Failed
            },
            selected,
            evaluation: Some(passed),
            reason: None,
        });
    }
    if operator == "not_exists" {
        let passed = selected.is_empty();
        return Ok(TracePredicateEvaluation {
            result: if passed {
                OutcomeResultValue::Passed
            } else {
                OutcomeResultValue::Failed
            },
            selected,
            evaluation: Some(passed),
            reason: None,
        });
    }
    if selected.is_empty() {
        return Ok(TracePredicateEvaluation {
            result: OutcomeResultValue::Failed,
            selected,
            evaluation: Some(false),
            reason: Some("selector_matched_no_values"),
        });
    }
    let expected = definition.expected.as_ref().ok_or_else(|| {
        FailureServiceError::evidence_corrupt(
            "outcome_contract_revision",
            snapshot.attempt_id.as_str(),
            "trace predicate expected value is missing",
        )
    })?;
    let mut comparisons = Vec::with_capacity(selected.len());
    let mut incomparable = false;
    for attribute in &selected {
        let comparison = match expected {
            Value::String(expected) => match operator {
                "eq" | "ne" => Some(attribute.value == *expected),
                "contains" => Some(attribute.value.contains(expected)),
                _ => None,
            },
            Value::Bool(expected) if matches!(operator, "eq" | "ne") => {
                match attribute.value.as_str() {
                    "true" => Some(*expected),
                    "false" => Some(!*expected),
                    _ => None,
                }
            }
            Value::Number(expected) => {
                let expected = expected.as_f64().filter(|value| value.is_finite());
                let actual = attribute
                    .value
                    .parse::<f64>()
                    .ok()
                    .filter(|value| value.is_finite());
                match (actual, expected, operator) {
                    (Some(actual), Some(expected), "eq" | "ne") => Some(actual == expected),
                    (Some(actual), Some(expected), "gte") => Some(actual >= expected),
                    (Some(actual), Some(expected), "gt") => Some(actual > expected),
                    (Some(actual), Some(expected), "lte") => Some(actual <= expected),
                    (Some(actual), Some(expected), "lt") => Some(actual < expected),
                    _ => None,
                }
            }
            _ => None,
        };
        if let Some(comparison) = comparison {
            comparisons.push(comparison);
        } else {
            incomparable = true;
        }
    }
    if incomparable {
        return Ok(TracePredicateEvaluation {
            result: OutcomeResultValue::Inconclusive,
            selected,
            evaluation: None,
            reason: Some("selected_values_are_not_comparable"),
        });
    }
    let passed = if operator == "ne" {
        comparisons.iter().all(|equal| !equal)
    } else {
        comparisons.iter().any(|matched| *matched)
    };
    Ok(TracePredicateEvaluation {
        result: if passed {
            OutcomeResultValue::Passed
        } else {
            OutcomeResultValue::Failed
        },
        selected,
        evaluation: Some(passed),
        reason: None,
    })
}

fn insert_regression_recipe_revision(
    tx: &Transaction<'_>,
    regression_id: &RegressionId,
    revision: i64,
    recipe: &RegressionRecipeInput,
    actor: &MutationActor,
    now: &str,
) -> Result<(), FailureServiceError> {
    let recipe_json = serde_json::to_string(&regression_recipe_value(recipe))
        .map_err(|_| FailureServiceError::internal("serialize_regression_recipe", false))?;
    tx.execute(
        r#"
        INSERT INTO failure_regression_recipe_revisions (
          regression_id, revision, name, instructions, entrypoint_ref,
          recipe_json, actor_kind, actor_label, created_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
        "#,
        params![
            regression_id.as_str(),
            revision,
            recipe.name,
            recipe.instructions,
            recipe.entrypoint_ref,
            recipe_json,
            actor.kind.as_str(),
            actor.label,
            now,
        ],
    )
    .map_err(db_error("insert_regression_recipe"))?;
    Ok(())
}

fn active_regression_attempt_id(
    conn: &Connection,
    regression_id: &RegressionId,
) -> Result<Option<String>, FailureServiceError> {
    conn.query_row(
        r#"
        SELECT id
        FROM failure_verification_attempts
        WHERE regression_id = ?1
          AND status IN ('armed', 'bound', 'awaiting_result')
        LIMIT 1
        "#,
        params![regression_id.as_str()],
        |row| row.get(0),
    )
    .optional()
    .map_err(db_error("read_active_regression_attempt"))
}

impl Db {
    pub fn get_outcome_contract_record(
        &self,
        failure_id: &FailureId,
    ) -> Result<Option<OutcomeContract>, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        read_outcome_contract(&conn, failure_id)
    }

    pub fn get_actual_change_record(
        &self,
        failure_id: &FailureId,
    ) -> Result<Option<ActualChange>, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        read_actual_change(&conn, failure_id)
    }

    pub fn get_verification_setup_record(
        &self,
        failure_id: &FailureId,
    ) -> Result<VerificationSetup, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        let exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM failures WHERE id = ?1)",
                params![failure_id.as_str()],
                |row| row.get(0),
            )
            .map_err(db_error("read_verification_setup_failure"))?;
        if !exists {
            return Err(FailureServiceError::failure_not_found(failure_id, None));
        }
        let outcome_contract = read_outcome_contract(&conn, failure_id)?;
        let actual_change = read_actual_change(&conn, failure_id)?;
        Ok(VerificationSetup {
            failure_id: failure_id.clone(),
            ready_to_arm: outcome_contract.is_some() && actual_change.is_some(),
            outcome_contract,
            actual_change,
        })
    }

    pub fn put_outcome_contract_record(
        &self,
        input: PutOutcomeContractInput,
        actor: MutationActor,
    ) -> Result<VerificationMutationResult<OutcomeContract>, FailureServiceError> {
        let input = input.validate()?;
        let actor = actor.validate()?;
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_put_outcome_contract"))?;
        if read_failure_status(&tx, &input.failure_id)? == FailureStatus::Fixed {
            return Err(FailureServiceError::invalid_transition(
                "fixed",
                "edit_outcome_contract",
            ));
        }
        let current = read_outcome_contract(&tx, &input.failure_id)?;
        let now = now_rfc3339_millis();
        let (contract_id, revision, event_kind, before_json) = match current.as_ref() {
            Some(current) => {
                let expected = input.expected_version.unwrap_or(0);
                if expected != current.version {
                    return Err(FailureServiceError::version_conflict(
                        "outcome_contract",
                        current.id.as_str(),
                        expected,
                        current.version,
                    ));
                }
                let latest = current.revisions.last().expect("validated revisions");
                if latest.intended_behavior == input.intended_behavior
                    && latest.contract_type == input.contract_type
                    && latest.definition_version == input.definition_version
                    && latest.definition == input.definition
                    && latest.provenance == input.provenance
                {
                    tx.commit()
                        .map_err(db_error("commit_noop_outcome_contract"))?;
                    return Ok(VerificationMutationResult {
                        value: current.clone(),
                        activity: None,
                    });
                }
                (
                    current.id.clone(),
                    current.current_revision + 1,
                    "outcome_contract_revised",
                    Some(serde_json::to_value(current).map_err(|_| {
                        FailureServiceError::internal("serialize_outcome_contract", false)
                    })?),
                )
            }
            None => {
                if input.expected_version.is_some() {
                    return Err(FailureServiceError::outcome_contract_not_found(
                        &input.failure_id,
                    ));
                }
                let id = OutcomeContractId::generate();
                tx.execute(
                    r#"
                    INSERT INTO failure_outcome_contracts (
                      id, failure_id, current_revision, version, created_at, updated_at
                    ) VALUES (?1, ?2, 1, 1, ?3, ?3)
                    "#,
                    params![id.as_str(), input.failure_id.as_str(), now],
                )
                .map_err(db_error("insert_outcome_contract"))?;
                (id, 1, "outcome_contract_created", None)
            }
        };
        let definition_json = serde_json::to_string(&input.definition)
            .map_err(|_| FailureServiceError::internal("serialize_outcome_definition", false))?;
        let provenance_json = serde_json::to_string(&input.provenance)
            .map_err(|_| FailureServiceError::internal("serialize_outcome_provenance", false))?;
        tx.execute(
            r#"
            INSERT INTO failure_outcome_contract_revisions (
              contract_id, revision, intended_behavior, contract_type, definition_version,
              definition_json, author_kind, author_label, provenance_json, created_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
            "#,
            params![
                contract_id.as_str(),
                revision,
                input.intended_behavior,
                input.contract_type.as_str(),
                input.definition_version,
                definition_json,
                actor.kind.as_str(),
                actor.label,
                provenance_json,
                now,
            ],
        )
        .map_err(db_error("insert_outcome_contract_revision"))?;
        if revision > 1 {
            tx.execute(
                r#"
                UPDATE failure_outcome_contracts
                SET current_revision = ?1, version = version + 1, updated_at = ?2
                WHERE id = ?3 AND version = ?4
                "#,
                params![revision, now, contract_id.as_str(), input.expected_version],
            )
            .map_err(db_error("advance_outcome_contract"))?;
        }
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, input.failure_id.as_str()],
        )
        .map_err(db_error("touch_outcome_contract_failure"))?;
        let after = read_outcome_contract(&tx, &input.failure_id)?.ok_or_else(|| {
            FailureServiceError::internal("read_committed_outcome_contract", false)
        })?;
        let after_json = serde_json::to_value(&after)
            .map_err(|_| FailureServiceError::internal("serialize_outcome_contract", false))?;
        let activity = append_activity(
            &tx,
            &input.failure_id,
            ActivityAppend {
                event_kind,
                subject_type: "outcome_contract",
                subject_id: contract_id.as_str(),
                before: before_json.as_ref(),
                after: Some(&after_json),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        tx.commit().map_err(db_error("commit_outcome_contract"))?;
        Ok(VerificationMutationResult {
            value: after,
            activity: Some(activity),
        })
    }

    pub fn put_actual_change_record(
        &self,
        input: PutActualChangeInput,
        actor: MutationActor,
    ) -> Result<VerificationMutationResult<ActualChange>, FailureServiceError> {
        let input = input.validate()?;
        let actor = actor.validate()?;
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_put_actual_change"))?;
        if read_failure_status(&tx, &input.failure_id)? == FailureStatus::Fixed {
            return Err(FailureServiceError::invalid_transition(
                "fixed",
                "edit_actual_change",
            ));
        }
        let current = read_actual_change(&tx, &input.failure_id)?;
        let now = now_rfc3339_millis();
        let (actual_change_id, revision, event_kind, before_json) = match current.as_ref() {
            Some(current) => {
                let expected = input.expected_version.unwrap_or(0);
                if expected != current.version {
                    return Err(FailureServiceError::version_conflict(
                        "actual_change",
                        current.id.as_str(),
                        expected,
                        current.version,
                    ));
                }
                let latest = current.revisions.last().expect("validated revisions");
                if latest.change_type == input.change_type
                    && latest.summary == input.summary
                    && latest.details == input.details
                    && latest.reference == input.reference
                    && latest.revision_ref == input.revision_ref
                    && latest.digest_sha256 == input.digest_sha256
                    && latest.provenance == input.provenance
                {
                    tx.commit().map_err(db_error("commit_noop_actual_change"))?;
                    return Ok(VerificationMutationResult {
                        value: current.clone(),
                        activity: None,
                    });
                }
                (
                    current.id.clone(),
                    current.current_revision + 1,
                    "actual_change_revised",
                    Some(serde_json::to_value(current).map_err(|_| {
                        FailureServiceError::internal("serialize_actual_change", false)
                    })?),
                )
            }
            None => {
                if input.expected_version.is_some() {
                    return Err(FailureServiceError::actual_change_not_found(
                        &input.failure_id,
                    ));
                }
                let id = ActualChangeId::generate();
                tx.execute(
                    r#"
                    INSERT INTO failure_actual_changes (
                      id, failure_id, current_revision, version, created_at, updated_at
                    ) VALUES (?1, ?2, 1, 1, ?3, ?3)
                    "#,
                    params![id.as_str(), input.failure_id.as_str(), now],
                )
                .map_err(db_error("insert_actual_change"))?;
                (id, 1, "actual_change_created", None)
            }
        };
        let provenance_json = serde_json::to_string(&input.provenance)
            .map_err(|_| FailureServiceError::internal("serialize_actual_provenance", false))?;
        tx.execute(
            r#"
            INSERT INTO failure_actual_change_revisions (
              actual_change_id, revision, change_type, summary, details, reference,
              revision_ref, digest_sha256, author_kind, author_label,
              provenance_json, created_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
            "#,
            params![
                actual_change_id.as_str(),
                revision,
                input.change_type.as_str(),
                input.summary,
                input.details,
                input.reference,
                input.revision_ref,
                input.digest_sha256,
                actor.kind.as_str(),
                actor.label,
                provenance_json,
                now,
            ],
        )
        .map_err(db_error("insert_actual_change_revision"))?;
        if revision > 1 {
            tx.execute(
                r#"
                UPDATE failure_actual_changes
                SET current_revision = ?1, version = version + 1, updated_at = ?2
                WHERE id = ?3 AND version = ?4
                "#,
                params![
                    revision,
                    now,
                    actual_change_id.as_str(),
                    input.expected_version
                ],
            )
            .map_err(db_error("advance_actual_change"))?;
        }
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, input.failure_id.as_str()],
        )
        .map_err(db_error("touch_actual_change_failure"))?;
        let after = read_actual_change(&tx, &input.failure_id)?
            .ok_or_else(|| FailureServiceError::internal("read_committed_actual_change", false))?;
        let after_json = serde_json::to_value(&after)
            .map_err(|_| FailureServiceError::internal("serialize_actual_change", false))?;
        let activity = append_activity(
            &tx,
            &input.failure_id,
            ActivityAppend {
                event_kind,
                subject_type: "actual_change",
                subject_id: actual_change_id.as_str(),
                before: before_json.as_ref(),
                after: Some(&after_json),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        tx.commit().map_err(db_error("commit_actual_change"))?;
        Ok(VerificationMutationResult {
            value: after,
            activity: Some(activity),
        })
    }

    pub fn generate_regression_record(
        &self,
        input: GenerateRegressionInput,
        actor: MutationActor,
    ) -> Result<FailureRegressionDetail, FailureServiceError> {
        let input = input.validate()?;
        let actor = actor.validate()?;
        let now = now_rfc3339_millis();
        let regression_id = RegressionId::generate();
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_generate_regression"))?;
        let source_attempt =
            read_verification_attempt(&tx, &input.source_attempt_id)?.ok_or_else(|| {
                FailureServiceError::verification_conflict(
                    input.source_attempt_id.as_str(),
                    "source_attempt_not_found",
                )
            })?;
        if let Some(existing_id) = tx
            .query_row(
                "SELECT id FROM failure_regressions WHERE source_attempt_id = ?1",
                params![source_attempt.id.as_str()],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(db_error("read_existing_source_regression"))?
        {
            let existing_id = RegressionId::parse(existing_id)?;
            let existing = read_regression_detail(&tx, &existing_id)?.ok_or_else(|| {
                FailureServiceError::internal("read_existing_source_regression", false)
            })?;
            if existing
                .regression
                .recipes
                .first()
                .is_some_and(|recipe| recipe_matches_input(recipe, &input.recipe))
            {
                tx.commit()
                    .map_err(db_error("commit_idempotent_generate_regression"))?;
                return Ok(existing);
            }
            return Err(FailureServiceError::verification_conflict(
                existing_id.as_str(),
                "regression_already_generated",
            ));
        }
        if source_attempt.purpose != VerificationPurpose::FixVerification
            || source_attempt.status != VerificationAttemptStatus::Passed
        {
            return Err(FailureServiceError::verification_conflict(
                source_attempt.id.as_str(),
                "source_is_not_a_passed_fix_verification",
            ));
        }
        let source_result = read_outcome_result(&tx, &source_attempt.id)?.ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "verification_attempt",
                source_attempt.id.as_str(),
                "source outcome result is missing",
            )
        })?;
        if source_result.result != OutcomeResultValue::Passed
            || result_compatibility(&source_result)? != VerificationCompatibility::Current
        {
            return Err(FailureServiceError::stale_verification(
                source_attempt.id.as_str(),
                "source outcome is not a current-compatible pass",
            ));
        }
        let source_proof =
            read_fixed_proof_for_attempt(&tx, &source_attempt.id)?.ok_or_else(|| {
                FailureServiceError::evidence_corrupt(
                    "verification_attempt",
                    source_attempt.id.as_str(),
                    "source Fixed proof is missing",
                )
            })?;
        if source_proof.outcome_result_id != source_result.id {
            return Err(FailureServiceError::evidence_corrupt(
                "fixed_proof",
                source_proof.id.as_str(),
                "source outcome result does not match",
            ));
        }
        let evidence = read_verified_evidence_context(&tx, &source_attempt)?;
        let original_digest = tx
            .query_row(
                "SELECT digest_sha256 FROM failure_evidence_snapshots WHERE id = ?1 AND failure_id = ?2",
                params![
                    source_attempt.original_snapshot_id,
                    source_attempt.failure_id.as_str()
                ],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(db_error("read_regression_original_snapshot"))?
            .ok_or_else(|| {
                FailureServiceError::evidence_corrupt(
                    "verification_attempt",
                    source_attempt.id.as_str(),
                    "source original snapshot is missing",
                )
            })?;
        if original_digest != source_attempt.original_snapshot_digest {
            return Err(FailureServiceError::evidence_corrupt(
                "verification_attempt",
                source_attempt.id.as_str(),
                "source original snapshot digest does not match",
            ));
        }
        tx.execute(
            r#"
            INSERT INTO failure_regressions (
              id, failure_id, source_attempt_id, source_outcome_result_id,
              contract_id, contract_revision, actual_change_id,
              actual_change_revision, original_snapshot_id,
              original_snapshot_digest, verification_snapshot_id,
              current_recipe_revision, status, version, created_at, updated_at
            ) VALUES (
              ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11,
              1, 'active', 1, ?12, ?12
            )
            "#,
            params![
                regression_id.as_str(),
                source_attempt.failure_id.as_str(),
                source_attempt.id.as_str(),
                source_result.id.as_str(),
                source_attempt.contract_id.as_str(),
                source_attempt.contract_revision,
                source_attempt.actual_change_id.as_str(),
                source_attempt.actual_change_revision,
                source_attempt.original_snapshot_id,
                source_attempt.original_snapshot_digest,
                evidence.snapshot.id.as_str(),
                now,
            ],
        )
        .map_err(db_error("insert_regression"))?;
        insert_regression_recipe_revision(&tx, &regression_id, 1, &input.recipe, &actor, &now)?;
        let after = read_regression(&tx, &regression_id)?
            .ok_or_else(|| FailureServiceError::internal("read_generated_regression", false))?;
        let after_json = serde_json::to_value(&after)
            .map_err(|_| FailureServiceError::internal("serialize_regression", false))?;
        append_activity(
            &tx,
            &source_attempt.failure_id,
            ActivityAppend {
                event_kind: "regression_created",
                subject_type: "regression",
                subject_id: regression_id.as_str(),
                before: None,
                after: Some(&after_json),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, source_attempt.failure_id.as_str()],
        )
        .map_err(db_error("touch_generated_regression_failure"))?;
        let detail = read_regression_detail(&tx, &regression_id)?
            .ok_or_else(|| FailureServiceError::internal("read_generated_regression", false))?;
        tx.commit()
            .map_err(db_error("commit_generate_regression"))?;
        Ok(detail)
    }

    pub fn revise_regression_recipe_record(
        &self,
        input: ReviseRegressionRecipeInput,
        actor: MutationActor,
    ) -> Result<FailureRegressionDetail, FailureServiceError> {
        let input = input.validate()?;
        let actor = actor.validate()?;
        let now = now_rfc3339_millis();
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_revise_regression"))?;
        let before = read_regression(&tx, &input.regression_id)?.ok_or_else(|| {
            FailureServiceError::regression_not_found(input.regression_id.as_str())
        })?;
        let current = before.recipes.last().ok_or_else(|| {
            FailureServiceError::internal("read_current_regression_recipe", false)
        })?;
        if recipe_matches_input(current, &input.recipe) {
            let detail = read_regression_detail(&tx, &input.regression_id)?
                .ok_or_else(|| FailureServiceError::internal("read_regression_noop", false))?;
            tx.commit()
                .map_err(db_error("commit_noop_regression_recipe"))?;
            return Ok(detail);
        }
        if before.version != input.expected_version {
            return Err(FailureServiceError::version_conflict(
                "regression",
                input.regression_id.as_str(),
                input.expected_version,
                before.version,
            ));
        }
        if before.status != RegressionStatus::Active {
            return Err(FailureServiceError::invalid_transition(
                "archived",
                "revise_regression",
            ));
        }
        if let Some(attempt_id) = active_regression_attempt_id(&tx, &input.regression_id)? {
            return Err(FailureServiceError::verification_conflict(
                &attempt_id,
                "regression_rerun_active",
            ));
        }
        let next_revision = before.current_recipe_revision + 1;
        insert_regression_recipe_revision(
            &tx,
            &input.regression_id,
            next_revision,
            &input.recipe,
            &actor,
            &now,
        )?;
        let changed = tx
            .execute(
                r#"
                UPDATE failure_regressions
                SET current_recipe_revision = ?1, version = version + 1,
                    updated_at = ?2
                WHERE id = ?3 AND version = ?4 AND status = 'active'
                "#,
                params![
                    next_revision,
                    now,
                    input.regression_id.as_str(),
                    input.expected_version
                ],
            )
            .map_err(db_error("advance_regression_recipe"))?;
        if changed != 1 {
            return Err(FailureServiceError::version_conflict(
                "regression",
                input.regression_id.as_str(),
                input.expected_version,
                before.version + 1,
            ));
        }
        let after = read_regression(&tx, &input.regression_id)?
            .ok_or_else(|| FailureServiceError::internal("read_revised_regression", false))?;
        let before_json = serde_json::to_value(current)
            .map_err(|_| FailureServiceError::internal("serialize_regression_recipe", false))?;
        let after_json = serde_json::to_value(after.recipes.last())
            .map_err(|_| FailureServiceError::internal("serialize_regression_recipe", false))?;
        append_activity(
            &tx,
            &after.failure_id,
            ActivityAppend {
                event_kind: "regression_revised",
                subject_type: "regression_recipe",
                subject_id: input.regression_id.as_str(),
                before: Some(&before_json),
                after: Some(&after_json),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, after.failure_id.as_str()],
        )
        .map_err(db_error("touch_revised_regression_failure"))?;
        let detail = read_regression_detail(&tx, &input.regression_id)?
            .ok_or_else(|| FailureServiceError::internal("read_revised_regression", false))?;
        tx.commit().map_err(db_error("commit_revise_regression"))?;
        Ok(detail)
    }

    pub fn archive_regression_record(
        &self,
        input: ArchiveRegressionInput,
        actor: MutationActor,
    ) -> Result<FailureRegressionDetail, FailureServiceError> {
        let input = input.validate()?;
        let actor = actor.validate()?;
        let now = now_rfc3339_millis();
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_archive_regression"))?;
        let before = read_regression(&tx, &input.regression_id)?.ok_or_else(|| {
            FailureServiceError::regression_not_found(input.regression_id.as_str())
        })?;
        if before.status == RegressionStatus::Archived {
            let detail = read_regression_detail(&tx, &input.regression_id)?
                .ok_or_else(|| FailureServiceError::internal("read_archived_regression", false))?;
            tx.commit()
                .map_err(db_error("commit_idempotent_archive_regression"))?;
            return Ok(detail);
        }
        if before.version != input.expected_version {
            return Err(FailureServiceError::version_conflict(
                "regression",
                input.regression_id.as_str(),
                input.expected_version,
                before.version,
            ));
        }
        if let Some(attempt_id) = active_regression_attempt_id(&tx, &input.regression_id)? {
            return Err(FailureServiceError::verification_conflict(
                &attempt_id,
                "regression_rerun_active",
            ));
        }
        let changed = tx
            .execute(
                r#"
                UPDATE failure_regressions
                SET status = 'archived', version = version + 1, updated_at = ?1
                WHERE id = ?2 AND version = ?3 AND status = 'active'
                "#,
                params![now, input.regression_id.as_str(), input.expected_version],
            )
            .map_err(db_error("archive_regression"))?;
        if changed != 1 {
            return Err(FailureServiceError::version_conflict(
                "regression",
                input.regression_id.as_str(),
                input.expected_version,
                before.version + 1,
            ));
        }
        let after = read_regression(&tx, &input.regression_id)?
            .ok_or_else(|| FailureServiceError::internal("read_archived_regression", false))?;
        let before_json = serde_json::to_value(&before)
            .map_err(|_| FailureServiceError::internal("serialize_regression", false))?;
        let after_json = serde_json::to_value(&after)
            .map_err(|_| FailureServiceError::internal("serialize_regression", false))?;
        append_activity(
            &tx,
            &after.failure_id,
            ActivityAppend {
                event_kind: "regression_archived",
                subject_type: "regression",
                subject_id: input.regression_id.as_str(),
                before: Some(&before_json),
                after: Some(&after_json),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, after.failure_id.as_str()],
        )
        .map_err(db_error("touch_archived_regression_failure"))?;
        let detail = read_regression_detail(&tx, &input.regression_id)?
            .ok_or_else(|| FailureServiceError::internal("read_archived_regression", false))?;
        tx.commit().map_err(db_error("commit_archive_regression"))?;
        Ok(detail)
    }

    pub fn start_regression_rerun_record(
        &self,
        input: StartRegressionRerunInput,
        actor: MutationActor,
    ) -> Result<RegressionLaunch, FailureServiceError> {
        let input = input.validate()?;
        let actor = actor.validate()?;
        let (run_token, run_token_digest) = verification_token()?;
        let now_value = Utc::now();
        let now = now_value.to_rfc3339_opts(SecondsFormat::Millis, true);
        let expires_at = (now_value + Duration::minutes(VERIFICATION_TOKEN_TTL_MINUTES))
            .to_rfc3339_opts(SecondsFormat::Millis, true);
        let attempt_id = VerificationAttemptId::generate();
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_start_regression_rerun"))?;
        expire_armed_attempts(&tx, &actor, &now)?;
        let regression = read_regression(&tx, &input.regression_id)?.ok_or_else(|| {
            FailureServiceError::regression_not_found(input.regression_id.as_str())
        })?;
        if regression.version != input.expected_version {
            return Err(FailureServiceError::version_conflict(
                "regression",
                input.regression_id.as_str(),
                input.expected_version,
                regression.version,
            ));
        }
        if regression.status != RegressionStatus::Active {
            return Err(FailureServiceError::invalid_transition(
                "archived",
                "start_regression_rerun",
            ));
        }
        if let Some(reason) = active_controller_reason(&tx)? {
            return Err(FailureServiceError::verification_conflict(
                attempt_id.as_str(),
                reason,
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
            .map_err(db_error("read_active_regression_verification"))?
        {
            return Err(FailureServiceError::verification_conflict(
                &active_id,
                "verification_already_active",
            ));
        }
        let failure_version = tx
            .query_row(
                "SELECT version FROM failures WHERE id = ?1",
                params![regression.failure_id.as_str()],
                |row| row.get::<_, i64>(0),
            )
            .optional()
            .map_err(db_error("read_regression_failure"))?
            .ok_or_else(|| FailureServiceError::failure_not_found(&regression.failure_id, None))?;
        let source_attempt = read_verification_attempt(&tx, &regression.source_attempt_id)?
            .ok_or_else(|| {
                FailureServiceError::evidence_corrupt(
                    "regression",
                    regression.id.as_str(),
                    "source attempt is missing",
                )
            })?;
        let source_result = read_outcome_result(&tx, &source_attempt.id)?.ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "regression",
                regression.id.as_str(),
                "source result is missing",
            )
        })?;
        let source_proof =
            read_fixed_proof_for_attempt(&tx, &source_attempt.id)?.ok_or_else(|| {
                FailureServiceError::evidence_corrupt(
                    "regression",
                    regression.id.as_str(),
                    "source Fixed proof is missing",
                )
            })?;
        let source_context = read_verified_evidence_context(&tx, &source_attempt)?;
        let original_digest = tx
            .query_row(
                "SELECT digest_sha256 FROM failure_evidence_snapshots WHERE id = ?1 AND failure_id = ?2",
                params![regression.original_snapshot_id, regression.failure_id.as_str()],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(db_error("read_rerun_original_snapshot"))?
            .ok_or_else(|| {
                FailureServiceError::evidence_corrupt(
                    "regression",
                    regression.id.as_str(),
                    "original snapshot is missing",
                )
            })?;
        if source_attempt.purpose != VerificationPurpose::FixVerification
            || source_attempt.status != VerificationAttemptStatus::Passed
            || source_result.id != regression.source_outcome_result_id
            || source_result.result != OutcomeResultValue::Passed
            || source_proof.outcome_result_id != source_result.id
            || source_context.snapshot.id != regression.verification_snapshot_id
            || source_attempt.contract_id != regression.contract_id
            || source_attempt.contract_revision != regression.contract_revision
            || source_attempt.actual_change_id != regression.actual_change_id
            || source_attempt.actual_change_revision != regression.actual_change_revision
            || source_attempt.original_snapshot_id != regression.original_snapshot_id
            || source_attempt.original_snapshot_digest != regression.original_snapshot_digest
            || original_digest != regression.original_snapshot_digest
        {
            return Err(FailureServiceError::evidence_corrupt(
                "regression",
                regression.id.as_str(),
                "source pins do not match immutable verification evidence",
            ));
        }
        let recipe = regression.recipes.last().cloned().ok_or_else(|| {
            FailureServiceError::internal("read_current_regression_recipe", false)
        })?;
        tx.execute(
            r#"
            INSERT INTO failure_verification_attempts (
              id, failure_id, failure_version, contract_id, contract_revision,
              actual_change_id, actual_change_revision, purpose, regression_id,
              original_snapshot_id, original_snapshot_digest, status,
              protocol_version, run_token_digest, run_token_expires_at,
              version, created_at, updated_at, regression_recipe_revision
            ) VALUES (
              ?1, ?2, ?3, ?4, ?5, ?6, ?7, 'regression_rerun', ?8,
              ?9, ?10, 'armed', ?11, ?12, ?13, 1, ?14, ?14, ?15
            )
            "#,
            params![
                attempt_id.as_str(),
                regression.failure_id.as_str(),
                failure_version,
                regression.contract_id.as_str(),
                regression.contract_revision,
                regression.actual_change_id.as_str(),
                regression.actual_change_revision,
                regression.id.as_str(),
                regression.original_snapshot_id,
                regression.original_snapshot_digest,
                VERIFICATION_PROTOCOL_VERSION,
                run_token_digest,
                expires_at,
                now,
                regression.current_recipe_revision,
            ],
        )
        .map_err(db_error("insert_regression_rerun_attempt"))?;
        let attempt = read_verification_attempt(&tx, &attempt_id)?
            .ok_or_else(|| FailureServiceError::internal("read_started_regression_rerun", false))?;
        let attempt_json = serde_json::to_value(&attempt)
            .map_err(|_| FailureServiceError::internal("serialize_verification_attempt", false))?;
        append_activity(
            &tx,
            &regression.failure_id,
            ActivityAppend {
                event_kind: "regression_rerun_started",
                subject_type: "regression",
                subject_id: regression.id.as_str(),
                before: None,
                after: Some(&attempt_json),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        append_activity(
            &tx,
            &regression.failure_id,
            ActivityAppend {
                event_kind: "verification_armed",
                subject_type: "verification_attempt",
                subject_id: attempt.id.as_str(),
                before: None,
                after: Some(&attempt_json),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        let mut analytics_event = super::analytics::AnalyticsEvent::new(
            super::analytics::AnalyticsEventName::RegressionStarted,
            attempt_id.as_str(),
        );
        analytics_event.failure_id = Some(regression.failure_id.as_str().to_string());
        analytics_event.actor_channel = Some(match actor.kind {
            ActorKind::DesktopUser => "desktop",
            ActorKind::IdeAgent => "mcp",
            ActorKind::System => "system",
        });
        self.enqueue_analytics_tx(&tx, &analytics_event)
            .map_err(db_error("enqueue_regression_started_analytics"))?;
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, regression.failure_id.as_str()],
        )
        .map_err(db_error("touch_started_regression_failure"))?;
        tx.commit()
            .map_err(db_error("commit_start_regression_rerun"))?;
        Ok(RegressionLaunch {
            regression,
            recipe,
            launch: VerificationLaunch {
                attempt,
                environment: json!({
                    "DEBRIX_VERIFICATION_ATTEMPT_ID": attempt_id.as_str(),
                    "DEBRIX_VERIFICATION_TOKEN": run_token,
                }),
                run_token,
            },
        })
    }

    pub fn get_regression_record(
        &self,
        regression_id: &RegressionId,
    ) -> Result<Option<FailureRegressionDetail>, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        read_regression_detail(&conn, regression_id)
    }

    pub fn list_regressions_record(
        &self,
        failure_id: &FailureId,
    ) -> Result<Vec<FailureRegressionDetail>, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        let exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM failures WHERE id = ?1)",
                params![failure_id.as_str()],
                |row| row.get(0),
            )
            .map_err(db_error("read_regression_history_failure"))?;
        if !exists {
            return Err(FailureServiceError::failure_not_found(failure_id, None));
        }
        let mut statement = conn
            .prepare(
                r#"
                SELECT id
                FROM failure_regressions
                WHERE failure_id = ?1
                ORDER BY created_at DESC, id DESC
                "#,
            )
            .map_err(db_error("list_regressions"))?;
        let ids = statement
            .query_map(params![failure_id.as_str()], |row| row.get::<_, String>(0))
            .map_err(db_error("list_regressions"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error("list_regressions"))?;
        drop(statement);
        ids.into_iter()
            .map(|id| {
                let id = RegressionId::parse(id)?;
                read_regression_detail(&conn, &id)?
                    .ok_or_else(|| FailureServiceError::internal("read_regression_history", false))
            })
            .collect()
    }

    pub fn arm_fix_verification_record(
        &self,
        input: ArmFixVerificationInput,
        actor: MutationActor,
    ) -> Result<VerificationLaunch, FailureServiceError> {
        if input.expected_failure_version < 1 {
            return Err(FailureServiceError::validation(
                "expectedFailureVersion",
                "must be at least 1",
            ));
        }
        let actor = actor.validate()?;
        let (run_token, run_token_digest) = verification_token()?;
        let now_value = Utc::now();
        let now = now_value.to_rfc3339_opts(SecondsFormat::Millis, true);
        let expires_at = (now_value + Duration::minutes(VERIFICATION_TOKEN_TTL_MINUTES))
            .to_rfc3339_opts(SecondsFormat::Millis, true);
        let attempt_id = VerificationAttemptId::generate();
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_arm_fix_verification"))?;
        expire_armed_attempts(&tx, &actor, &now)?;
        let (failure_version, stored_status) = tx
            .query_row(
                "SELECT version, status FROM failures WHERE id = ?1",
                params![input.failure_id.as_str()],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()
            .map_err(db_error("read_arm_verification_failure"))?
            .ok_or_else(|| FailureServiceError::failure_not_found(&input.failure_id, None))?;
        if failure_version != input.expected_failure_version {
            return Err(FailureServiceError::version_conflict(
                "failure",
                input.failure_id.as_str(),
                input.expected_failure_version,
                failure_version,
            ));
        }
        if FailureStatus::from_stored(&stored_status)? == FailureStatus::Fixed {
            return Err(FailureServiceError::invalid_transition(
                "fixed",
                "arm_verification",
            ));
        }
        if let Some(reason) = active_controller_reason(&tx)? {
            return Err(FailureServiceError::verification_conflict(
                attempt_id.as_str(),
                reason,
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
            .map_err(db_error("read_active_verification"))?
        {
            return Err(FailureServiceError::verification_conflict(
                &active_id,
                "verification_already_active",
            ));
        }
        let outcome = read_outcome_contract(&tx, &input.failure_id)?
            .ok_or_else(|| FailureServiceError::outcome_contract_not_found(&input.failure_id))?;
        let actual_change = read_actual_change(&tx, &input.failure_id)?
            .ok_or_else(|| FailureServiceError::actual_change_not_found(&input.failure_id))?;
        let (original_snapshot_id, original_snapshot_digest) = tx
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
            .map_err(db_error("read_verification_original_snapshot"))?
            .ok_or_else(|| {
                FailureServiceError::evidence_corrupt(
                    "failure",
                    input.failure_id.as_str(),
                    "original evidence snapshot is missing",
                )
            })?;
        tx.execute(
            r#"
            INSERT INTO failure_verification_attempts (
              id, failure_id, failure_version, contract_id, contract_revision,
              actual_change_id, actual_change_revision, purpose, regression_id,
              original_snapshot_id, original_snapshot_digest, status,
              protocol_version, run_token_digest, run_token_expires_at,
              version, created_at, updated_at
            ) VALUES (
              ?1, ?2, ?3, ?4, ?5, ?6, ?7, 'fix_verification', NULL,
              ?8, ?9, 'armed', ?10, ?11, ?12, 1, ?13, ?13
            )
            "#,
            params![
                attempt_id.as_str(),
                input.failure_id.as_str(),
                failure_version,
                outcome.id.as_str(),
                outcome.current_revision,
                actual_change.id.as_str(),
                actual_change.current_revision,
                original_snapshot_id,
                original_snapshot_digest,
                VERIFICATION_PROTOCOL_VERSION,
                run_token_digest,
                expires_at,
                now,
            ],
        )
        .map_err(db_error("insert_verification_attempt"))?;
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, input.failure_id.as_str()],
        )
        .map_err(db_error("touch_armed_verification"))?;
        let attempt = read_verification_attempt(&tx, &attempt_id)?
            .ok_or_else(|| FailureServiceError::internal("read_armed_verification", false))?;
        let after_json = serde_json::to_value(&attempt)
            .map_err(|_| FailureServiceError::internal("serialize_verification_attempt", false))?;
        append_activity(
            &tx,
            &input.failure_id,
            ActivityAppend {
                event_kind: "verification_armed",
                subject_type: "verification_attempt",
                subject_id: attempt_id.as_str(),
                before: None,
                after: Some(&after_json),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        let mut analytics_event = super::analytics::AnalyticsEvent::new(
            super::analytics::AnalyticsEventName::VerificationStarted,
            attempt_id.as_str(),
        );
        analytics_event.failure_id = Some(input.failure_id.as_str().to_string());
        analytics_event.actor_channel = Some(match actor.kind {
            ActorKind::DesktopUser => "desktop",
            ActorKind::IdeAgent => "mcp",
            ActorKind::System => "system",
        });
        self.enqueue_analytics_tx(&tx, &analytics_event)
            .map_err(db_error("enqueue_verification_started_analytics"))?;
        tx.commit()
            .map_err(db_error("commit_arm_fix_verification"))?;
        Ok(VerificationLaunch {
            attempt,
            environment: json!({
                "DEBRIX_VERIFICATION_ATTEMPT_ID": attempt_id.as_str(),
                "DEBRIX_VERIFICATION_TOKEN": run_token,
            }),
            run_token,
        })
    }

    pub fn get_verification_attempt_record(
        &self,
        attempt_id: &VerificationAttemptId,
    ) -> Result<Option<VerificationAttempt>, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        read_verification_attempt(&conn, attempt_id)
    }

    pub fn list_verification_attempts_record(
        &self,
        failure_id: &FailureId,
    ) -> Result<Vec<VerificationAttempt>, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        let exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM failures WHERE id = ?1)",
                params![failure_id.as_str()],
                |row| row.get(0),
            )
            .map_err(db_error("read_verification_history_failure"))?;
        if !exists {
            return Err(FailureServiceError::failure_not_found(failure_id, None));
        }
        let mut statement = conn
            .prepare(
                r#"
                SELECT id FROM failure_verification_attempts
                WHERE failure_id = ?1
                ORDER BY created_at DESC, id DESC
                "#,
            )
            .map_err(db_error("list_verification_attempts"))?;
        let ids = statement
            .query_map(params![failure_id.as_str()], |row| row.get::<_, String>(0))
            .map_err(db_error("list_verification_attempts"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error("list_verification_attempts"))?;
        drop(statement);
        ids.into_iter()
            .map(|id| {
                let id = VerificationAttemptId::parse(id)?;
                read_verification_attempt(&conn, &id)?.ok_or_else(|| {
                    FailureServiceError::internal("read_verification_history", false)
                })
            })
            .collect()
    }

    pub fn get_active_verification_attempt_record(
        &self,
    ) -> Result<Option<VerificationAttempt>, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        let id = conn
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
            .map_err(db_error("read_active_verification"))?;
        id.map(VerificationAttemptId::parse)
            .transpose()?
            .map(|id| {
                read_verification_attempt(&conn, &id)?
                    .ok_or_else(|| FailureServiceError::internal("read_active_verification", false))
            })
            .transpose()
    }

    pub fn bind_verification_record(
        &self,
        request: VerificationBindRequest,
        actor: MutationActor,
    ) -> Result<VerificationBindReceipt, FailureServiceError> {
        let request = request.validate()?;
        let actor = actor.validate()?;
        let now = now_rfc3339_millis();
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_bind_verification"))?;
        expire_armed_attempts(&tx, &actor, &now)?;
        let before = read_verification_attempt(&tx, &request.attempt_id)?.ok_or_else(|| {
            FailureServiceError::verification_conflict(
                request.attempt_id.as_str(),
                "attempt_not_found",
            )
        })?;
        let sdk_value = json!({
            "name": request.sdk.name,
            "version": request.sdk.version,
            "executionModel": request.sdk.execution_model.as_str(),
            "bindRequestId": request.request_id,
        });
        if before.status == VerificationAttemptStatus::Bound {
            let private_sdk = read_private_verification_sdk(&tx, &before.id)?;
            let same_request = before.bound_trace_id.as_deref() == Some(request.trace_id.as_str())
                && before.bound_runtime_span_id.as_deref()
                    == Some(request.runtime_span_id.as_str())
                && private_sdk.as_ref() == Some(&sdk_value);
            if same_request {
                let receipt = bind_receipt(&before)?;
                tx.commit()
                    .map_err(db_error("commit_idempotent_verification_bind"))?;
                return Ok(receipt);
            }
            return Err(FailureServiceError::verification_conflict(
                before.id.as_str(),
                "attempt_already_bound",
            ));
        }
        if before.status != VerificationAttemptStatus::Armed {
            let error = FailureServiceError::verification_control_lost(
                before.id.as_str(),
                before
                    .failure_code
                    .as_deref()
                    .unwrap_or("attempt_is_not_bindable"),
            );
            tx.commit()
                .map_err(db_error("commit_unbindable_verification"))?;
            return Err(error);
        }
        if let Some(reason) = active_controller_reason(&tx)? {
            return Err(FailureServiceError::verification_conflict(
                before.id.as_str(),
                reason,
            ));
        }
        let stored_digest = tx
            .query_row(
                "SELECT run_token_digest FROM failure_verification_attempts WHERE id = ?1",
                params![before.id.as_str()],
                |row| row.get::<_, Option<String>>(0),
            )
            .map_err(db_error("read_verification_token_digest"))?
            .ok_or_else(|| {
                FailureServiceError::verification_conflict(
                    before.id.as_str(),
                    "run_token_unavailable",
                )
            })?;
        if !constant_time_token_matches(&request.run_token, &stored_digest) {
            return Err(FailureServiceError::verification_conflict(
                before.id.as_str(),
                "run_token_invalid",
            ));
        }
        let sdk_json = serde_json::to_string(&sdk_value)
            .map_err(|_| FailureServiceError::internal("serialize_verification_sdk", false))?;
        let changed = tx
            .execute(
                r#"
                UPDATE failure_verification_attempts
                SET status = 'bound', run_token_digest = NULL,
                    run_token_expires_at = NULL, bound_trace_id = ?1,
                    bound_runtime_span_id = ?2, sdk_json = ?3, bound_at = ?4,
                    updated_at = ?4, version = version + 1
                WHERE id = ?5 AND version = ?6 AND status = 'armed'
                "#,
                params![
                    request.trace_id,
                    request.runtime_span_id,
                    sdk_json,
                    now,
                    before.id.as_str(),
                    before.version,
                ],
            )
            .map_err(db_error("bind_verification_attempt"))?;
        if changed != 1 {
            return Err(FailureServiceError::version_conflict(
                "verification_attempt",
                before.id.as_str(),
                before.version,
                before.version + 1,
            ));
        }
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, before.failure_id.as_str()],
        )
        .map_err(db_error("touch_bound_verification"))?;
        let after = read_verification_attempt(&tx, &before.id)?
            .ok_or_else(|| FailureServiceError::internal("read_bound_verification", false))?;
        let before_json = serde_json::to_value(&before)
            .map_err(|_| FailureServiceError::internal("serialize_verification_attempt", false))?;
        let after_json = serde_json::to_value(&after)
            .map_err(|_| FailureServiceError::internal("serialize_verification_attempt", false))?;
        append_activity(
            &tx,
            &before.failure_id,
            ActivityAppend {
                event_kind: "verification_bound",
                subject_type: "verification_attempt",
                subject_id: before.id.as_str(),
                before: Some(&before_json),
                after: Some(&after_json),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        let receipt = bind_receipt(&after)?;
        tx.commit().map_err(db_error("commit_bind_verification"))?;
        Ok(receipt)
    }

    pub fn check_verification_record(
        &self,
        request: VerificationCheckRequest,
    ) -> Result<VerificationCheckReceipt, FailureServiceError> {
        let request = request.validate()?;
        let conn = self.conn.lock().expect("db lock");
        let attempt = read_verification_attempt(&conn, &request.attempt_id)?.ok_or_else(|| {
            FailureServiceError::verification_control_lost(
                request.attempt_id.as_str(),
                "attempt_not_found",
            )
        })?;
        if attempt.status != VerificationAttemptStatus::Bound {
            return Err(FailureServiceError::verification_control_lost(
                attempt.id.as_str(),
                attempt
                    .failure_code
                    .as_deref()
                    .unwrap_or("attempt_is_not_bound"),
            ));
        }
        if attempt.bound_trace_id.as_deref() != Some(request.trace_id.as_str()) {
            return Err(FailureServiceError::verification_control_lost(
                attempt.id.as_str(),
                "trace_mismatch",
            ));
        }
        Ok(VerificationCheckReceipt {
            protocol_version: attempt.protocol_version,
            mode: "managed".into(),
            attempt_id: attempt.id,
            purpose: attempt.purpose,
            status: attempt.status,
            trace_id: request.trace_id,
        })
    }

    pub fn cancel_verification_attempt_record(
        &self,
        input: CancelVerificationAttemptInput,
        actor: MutationActor,
    ) -> Result<VerificationAttempt, FailureServiceError> {
        if input.expected_version < 1 {
            return Err(FailureServiceError::validation(
                "expectedVersion",
                "must be at least 1",
            ));
        }
        let actor = actor.validate()?;
        let reason = input
            .reason
            .map(|value| crate::failures::normalize_required(&value, 500, "reason"))
            .transpose()?;
        let now = now_rfc3339_millis();
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_cancel_verification"))?;
        let before = read_verification_attempt(&tx, &input.attempt_id)?.ok_or_else(|| {
            FailureServiceError::verification_conflict(
                input.attempt_id.as_str(),
                "attempt_not_found",
            )
        })?;
        if before.version != input.expected_version {
            return Err(FailureServiceError::version_conflict(
                "verification_attempt",
                before.id.as_str(),
                input.expected_version,
                before.version,
            ));
        }
        if before.status == VerificationAttemptStatus::Cancelled {
            tx.commit()
                .map_err(db_error("commit_idempotent_cancel_verification"))?;
            return Ok(before);
        }
        if !before.status.is_active() {
            return Err(FailureServiceError::verification_conflict(
                before.id.as_str(),
                "attempt_is_terminal",
            ));
        }
        let changed = tx
            .execute(
                r#"
                UPDATE failure_verification_attempts
                SET status = 'cancelled', run_token_digest = NULL,
                    run_token_expires_at = NULL, failure_message = ?1,
                    completed_at = ?2, updated_at = ?2, version = version + 1
                WHERE id = ?3 AND version = ?4
                  AND status IN ('armed', 'bound', 'awaiting_result')
                "#,
                params![reason, now, before.id.as_str(), before.version],
            )
            .map_err(db_error("cancel_verification_attempt"))?;
        if changed != 1 {
            return Err(FailureServiceError::version_conflict(
                "verification_attempt",
                before.id.as_str(),
                before.version,
                before.version + 1,
            ));
        }
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, before.failure_id.as_str()],
        )
        .map_err(db_error("touch_cancelled_verification"))?;
        let after = read_verification_attempt(&tx, &before.id)?
            .ok_or_else(|| FailureServiceError::internal("read_cancelled_verification", false))?;
        let before_json = serde_json::to_value(&before)
            .map_err(|_| FailureServiceError::internal("serialize_verification_attempt", false))?;
        let after_json = serde_json::to_value(&after)
            .map_err(|_| FailureServiceError::internal("serialize_verification_attempt", false))?;
        append_activity(
            &tx,
            &before.failure_id,
            ActivityAppend {
                event_kind: "verification_cancelled",
                subject_type: "verification_attempt",
                subject_id: before.id.as_str(),
                before: Some(&before_json),
                after: Some(&after_json),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        tx.commit()
            .map_err(db_error("commit_cancel_verification"))?;
        Ok(after)
    }

    fn finalize_verification_attempt_record(
        &self,
        blobs: &BlobStore,
        attempt_id: &VerificationAttemptId,
        actor: MutationActor,
    ) -> Result<bool, FailureServiceError> {
        let actor = actor.validate()?;
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_finalize_verification"))?;
        let before = read_verification_attempt(&tx, attempt_id)?.ok_or_else(|| {
            FailureServiceError::verification_conflict(attempt_id.as_str(), "attempt_not_found")
        })?;
        if before.status == VerificationAttemptStatus::AwaitingResult {
            tx.commit()
                .map_err(db_error("commit_idempotent_finalize_verification"))?;
            return Ok(false);
        }
        if before.status != VerificationAttemptStatus::Bound {
            tx.commit()
                .map_err(db_error("commit_terminal_finalize_verification"))?;
            return Ok(false);
        }
        let trace_id = before.bound_trace_id.as_deref().ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "verification_attempt",
                before.id.as_str(),
                "bound trace is missing",
            )
        })?;
        let running_branch: bool = tx
            .query_row(
                r#"
                SELECT EXISTS(
                  SELECT 1 FROM branch_attempts
                  WHERE status = 'running_live' AND bound_trace_id = ?1
                )
                "#,
                params![trace_id],
                |row| row.get(0),
            )
            .map_err(db_error("read_verification_branch_trace"))?;
        if running_branch {
            let now = now_rfc3339_millis();
            terminally_fail_attempt(
                &tx,
                &before,
                "no_override_violation",
                "The bound trace belongs to a running controlled branch.",
                &actor,
                &now,
            )?;
            tx.commit()
                .map_err(db_error("commit_branch_verification_failure"))?;
            return Ok(false);
        }
        let captured =
            super::branches::capture_trace_evidence(&tx, blobs, trace_id, before.id.as_str());
        let (mut canonical, payloads) = match captured {
            Ok(value) => value,
            Err(error) => {
                let now = now_rfc3339_millis();
                terminally_fail_attempt(
                    &tx,
                    &before,
                    "verification_evidence_capture_failed",
                    &error.message,
                    &actor,
                    &now,
                )?;
                tx.commit()
                    .map_err(db_error("commit_verification_capture_failure"))?;
                return Ok(false);
            }
        };
        match verification_payloads_pending(&canonical) {
            Ok(true) => {
                tx.commit()
                    .map_err(db_error("commit_pending_verification_payloads"))?;
                return Ok(false);
            }
            Ok(false) => {}
            Err(error) => {
                let now = now_rfc3339_millis();
                terminally_fail_attempt(
                    &tx,
                    &before,
                    "verification_evidence_corrupt",
                    &error.message,
                    &actor,
                    &now,
                )?;
                tx.commit()
                    .map_err(db_error("commit_verification_payload_failure"))?;
                return Ok(false);
            }
        }
        let audit = match audit_no_override_trace(&before, &canonical) {
            Ok(value) => value,
            Err(error) => {
                let now = now_rfc3339_millis();
                terminally_fail_attempt(
                    &tx,
                    &before,
                    if error.code == crate::failures::FailureErrorCode::NoOverrideViolation {
                        "no_override_violation"
                    } else {
                        "verification_evidence_corrupt"
                    },
                    &error.message,
                    &actor,
                    &now,
                )?;
                tx.commit()
                    .map_err(db_error("commit_verification_audit_failure"))?;
                return Ok(false);
            }
        };
        let Some(object) = canonical.as_object_mut() else {
            return Err(FailureServiceError::internal(
                "shape_verification_snapshot",
                false,
            ));
        };
        object.insert(
            "schema".into(),
            Value::String("debrix.verification-snapshot.v1".into()),
        );
        object.insert("schemaVersion".into(), Value::from(1));
        object.insert(
            "verification".into(),
            json!({
                "attemptId": before.id.as_str(),
                "purpose": before.purpose.as_str(),
                "protocolVersion": before.protocol_version,
                "rootSpanId": before.bound_runtime_span_id,
                "contractId": before.contract_id.as_str(),
                "contractRevision": before.contract_revision,
                "actualChangeId": before.actual_change_id.as_str(),
                "actualChangeRevision": before.actual_change_revision,
                "originalSnapshotId": before.original_snapshot_id,
                "originalSnapshotDigest": before.original_snapshot_digest,
                "noOverrideAudit": audit,
            }),
        );
        let span_count = canonical
            .get("spans")
            .and_then(Value::as_array)
            .map(|spans| spans.len() as i64)
            .unwrap_or_default();
        let payload_count = payloads.len() as i64;
        let (canonical_json, digest_sha256) = canonical_json_and_digest(&canonical)?;
        let audit_json = serde_json::to_string(&audit)
            .map_err(|_| FailureServiceError::internal("serialize_verification_audit", false))?;
        let snapshot_id = VerificationSnapshotId::generate();
        let now = now_rfc3339_millis();
        tx.execute(
            r#"
            INSERT INTO failure_verification_snapshots (
              id, failure_id, attempt_id, source_trace_id, schema_version,
              captured_at, canonical_json, digest_sha256, span_count, payload_count
            ) VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6, ?7, ?8, ?9)
            "#,
            params![
                snapshot_id.as_str(),
                before.failure_id.as_str(),
                before.id.as_str(),
                trace_id,
                now,
                canonical_json,
                digest_sha256,
                span_count,
                payload_count,
            ],
        )
        .map_err(db_error("insert_verification_snapshot"))?;
        for payload in &payloads {
            tx.execute(
                r#"
                INSERT INTO failure_verification_payload_pins (
                  snapshot_id, sha256, kind, service_name, agent_name,
                  bytes, original_bytes, truncated
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                "#,
                params![
                    snapshot_id.as_str(),
                    payload.sha256,
                    payload.kind,
                    payload.service_name,
                    payload.agent_name,
                    payload.bytes,
                    payload.original_bytes,
                    i64::from(payload.truncated),
                ],
            )
            .map_err(db_error("insert_verification_payload_pin"))?;
        }
        let changed = tx
            .execute(
                r#"
                UPDATE failure_verification_attempts
                SET status = 'awaiting_result', no_override_audit_json = ?1,
                    evidence_ready_at = ?2, updated_at = ?2,
                    version = version + 1
                WHERE id = ?3 AND version = ?4 AND status = 'bound'
                "#,
                params![audit_json, now, before.id.as_str(), before.version],
            )
            .map_err(db_error("mark_verification_evidence_ready"))?;
        if changed != 1 {
            return Err(FailureServiceError::version_conflict(
                "verification_attempt",
                before.id.as_str(),
                before.version,
                before.version + 1,
            ));
        }
        tx.execute(
            "UPDATE failures SET last_activity_at = ?1 WHERE id = ?2",
            params![now, before.failure_id.as_str()],
        )
        .map_err(db_error("touch_verification_evidence_ready"))?;
        let snapshot_summary = json!({
            "id": snapshot_id.as_str(),
            "attemptId": before.id.as_str(),
            "sourceTraceId": trace_id,
            "schemaVersion": 1,
            "capturedAt": now,
            "digestSha256": digest_sha256,
            "spanCount": span_count,
            "payloadCount": payload_count,
        });
        append_activity(
            &tx,
            &before.failure_id,
            ActivityAppend {
                event_kind: "verification_snapshot_created",
                subject_type: "verification_snapshot",
                subject_id: snapshot_id.as_str(),
                before: None,
                after: Some(&snapshot_summary),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        let after = read_verification_attempt(&tx, &before.id)?
            .ok_or_else(|| FailureServiceError::internal("read_evidence_ready_attempt", false))?;
        let before_json = serde_json::to_value(&before)
            .map_err(|_| FailureServiceError::internal("serialize_verification_attempt", false))?;
        let after_json = serde_json::to_value(&after)
            .map_err(|_| FailureServiceError::internal("serialize_verification_attempt", false))?;
        append_activity(
            &tx,
            &before.failure_id,
            ActivityAppend {
                event_kind: "verification_evidence_ready",
                subject_type: "verification_attempt",
                subject_id: before.id.as_str(),
                before: Some(&before_json),
                after: Some(&after_json),
                actor: &actor,
                occurred_at: &now,
            },
        )?;
        tx.commit()
            .map_err(db_error("commit_finalize_verification"))?;
        Ok(true)
    }

    pub fn finalize_ready_verification_attempts_record(
        &self,
        blobs: &BlobStore,
        actor: MutationActor,
    ) -> Result<usize, FailureServiceError> {
        let ids = {
            let conn = self.conn.lock().expect("db lock");
            let mut statement = conn
                .prepare(
                    r#"
                    SELECT attempt.id
                    FROM failure_verification_attempts attempt
                    JOIN spans root
                      ON root.span_id = attempt.bound_runtime_span_id
                     AND root.trace_id = attempt.bound_trace_id
                    WHERE attempt.status = 'bound'
                      AND root.end_time_unix_nano > 0
                    ORDER BY attempt.created_at, attempt.id
                    "#,
                )
                .map_err(db_error("list_ready_verification_attempts"))?;
            let values = statement
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(db_error("list_ready_verification_attempts"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(db_error("list_ready_verification_attempts"))?;
            values
        };
        let mut finalized = 0;
        for id in ids {
            let id = VerificationAttemptId::parse(id)?;
            if self.finalize_verification_attempt_record(blobs, &id, actor.clone())? {
                finalized += 1;
            }
        }
        Ok(finalized)
    }

    pub fn get_verification_snapshot_record(
        &self,
        attempt_id: &VerificationAttemptId,
    ) -> Result<Option<VerificationSnapshot>, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        read_verification_snapshot(&conn, attempt_id)
    }

    pub fn get_outcome_result_record(
        &self,
        attempt_id: &VerificationAttemptId,
    ) -> Result<Option<OutcomeResult>, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        read_outcome_result(&conn, attempt_id)
    }

    pub fn get_latest_fixed_proof_record(
        &self,
        failure_id: &FailureId,
    ) -> Result<Option<FixedProof>, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        read_latest_fixed_proof(&conn, failure_id)
    }

    pub fn get_verification_completion_record(
        &self,
        attempt_id: &VerificationAttemptId,
    ) -> Result<Option<VerificationCompletion>, FailureServiceError> {
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction()
            .map_err(db_error("begin_read_verification_completion"))?;
        let completion = read_verification_completion(&tx, attempt_id)?;
        tx.commit()
            .map_err(db_error("commit_read_verification_completion"))?;
        Ok(completion)
    }

    pub fn submit_human_verdict_record(
        &self,
        input: SubmitHumanVerdictInput,
        actor: MutationActor,
    ) -> Result<VerificationCompletion, FailureServiceError> {
        let input = input.validate()?;
        let actor = actor.validate()?;
        let now = now_rfc3339_millis();
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_submit_human_verdict"))?;
        let before = read_verification_attempt(&tx, &input.attempt_id)?.ok_or_else(|| {
            FailureServiceError::verification_conflict(
                input.attempt_id.as_str(),
                "attempt_not_found",
            )
        })?;
        if let Some(existing) = read_outcome_result(&tx, &before.id)? {
            let existing_notes = existing.evidence.get("notes").and_then(Value::as_str);
            if existing.validator_kind == OutcomeContractType::HumanVerdict
                && existing.result == input.verdict
                && existing_notes == input.notes.as_deref()
            {
                let completion =
                    read_verification_completion(&tx, &before.id)?.ok_or_else(|| {
                        FailureServiceError::internal(
                            "read_idempotent_verification_completion",
                            false,
                        )
                    })?;
                tx.commit()
                    .map_err(db_error("commit_idempotent_human_verdict"))?;
                return Ok(completion);
            }
            return Err(FailureServiceError::verification_conflict(
                before.id.as_str(),
                "outcome_already_recorded",
            ));
        }
        require_outcome_attempt(&before, input.expected_attempt_version)?;
        let pinned = read_pinned_outcome_contract(&tx, &before)?;
        require_validator_kind(&before, pinned.kind, OutcomeContractType::HumanVerdict)?;
        let definition: HumanVerdictDefinition =
            decode_pinned_definition(&before, pinned.definition)?;
        let context = read_verified_evidence_context(&tx, &before)?;
        let compatibility = current_verification_compatibility(&tx, &before)?;
        let validator = json!({
            "schema": "debrix.human-verdict-validator.v1",
            "schemaVersion": 1,
            "kind": OutcomeContractType::HumanVerdict.as_str(),
            "label": "Engineer verdict",
            "version": 1,
            "executionOwner": "engineer",
            "instructions": definition.instructions,
        });
        let mut specific = serde_json::Map::new();
        specific.insert(
            "verdict".into(),
            Value::String(input.verdict.as_str().into()),
        );
        specific.insert(
            "notes".into(),
            input.notes.map(Value::String).unwrap_or(Value::Null),
        );
        let evidence = outcome_evidence(
            "debrix.human-verdict-evidence.v1",
            specific,
            &before,
            &context,
            compatibility,
        );
        let completion = complete_outcome_transaction(
            self,
            &tx,
            &before,
            input.verdict,
            OutcomeContractType::HumanVerdict,
            validator,
            evidence,
            compatibility,
            &actor,
            &now,
        )?;
        tx.commit().map_err(db_error("commit_human_verdict"))?;
        Ok(completion)
    }

    pub fn submit_external_validator_result_record(
        &self,
        input: SubmitExternalValidatorResultInput,
        actor: MutationActor,
    ) -> Result<VerificationCompletion, FailureServiceError> {
        let input = input.validate()?;
        let actor = actor.validate()?;
        let semantic_submission = serde_json::to_value(&input.submission)
            .map_err(|_| FailureServiceError::internal("serialize_external_submission", false))?;
        let now = now_rfc3339_millis();
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_submit_external_validator"))?;
        let before = read_verification_attempt(&tx, &input.attempt_id)?.ok_or_else(|| {
            FailureServiceError::verification_conflict(
                input.attempt_id.as_str(),
                "attempt_not_found",
            )
        })?;
        if let Some(existing) = read_outcome_result(&tx, &before.id)? {
            if existing.validator_kind == input.submission.kind()
                && existing.evidence.get("submission") == Some(&semantic_submission)
            {
                let completion =
                    read_verification_completion(&tx, &before.id)?.ok_or_else(|| {
                        FailureServiceError::internal(
                            "read_idempotent_verification_completion",
                            false,
                        )
                    })?;
                tx.commit()
                    .map_err(db_error("commit_idempotent_external_validator"))?;
                return Ok(completion);
            }
            return Err(FailureServiceError::verification_conflict(
                before.id.as_str(),
                "outcome_already_recorded",
            ));
        }
        require_outcome_attempt(&before, input.expected_attempt_version)?;
        let pinned = read_pinned_outcome_contract(&tx, &before)?;
        let context = read_verified_evidence_context(&tx, &before)?;
        let compatibility = current_verification_compatibility(&tx, &before)?;
        let draft =
            external_outcome_draft(&before, pinned, &input.submission, semantic_submission)?;
        let evidence = outcome_evidence(
            draft.evidence_schema,
            draft.evidence_specific,
            &before,
            &context,
            compatibility,
        );
        let completion = complete_outcome_transaction(
            self,
            &tx,
            &before,
            draft.result,
            draft.validator_kind,
            draft.validator,
            evidence,
            compatibility,
            &actor,
            &now,
        )?;
        tx.commit()
            .map_err(db_error("commit_external_validator_result"))?;
        Ok(completion)
    }

    pub fn evaluate_trace_predicate_record(
        &self,
        input: EvaluateTracePredicateInput,
        actor: MutationActor,
    ) -> Result<VerificationCompletion, FailureServiceError> {
        let input = input.validate()?;
        let actor = actor.validate()?;
        let now = now_rfc3339_millis();
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_evaluate_trace_predicate"))?;
        let before = read_verification_attempt(&tx, &input.attempt_id)?.ok_or_else(|| {
            FailureServiceError::verification_conflict(
                input.attempt_id.as_str(),
                "attempt_not_found",
            )
        })?;
        if let Some(existing) = read_outcome_result(&tx, &before.id)? {
            if existing.validator_kind == OutcomeContractType::TracePredicate {
                let completion =
                    read_verification_completion(&tx, &before.id)?.ok_or_else(|| {
                        FailureServiceError::internal(
                            "read_idempotent_verification_completion",
                            false,
                        )
                    })?;
                tx.commit()
                    .map_err(db_error("commit_idempotent_trace_predicate"))?;
                return Ok(completion);
            }
            return Err(FailureServiceError::verification_conflict(
                before.id.as_str(),
                "outcome_already_recorded",
            ));
        }
        require_outcome_attempt(&before, input.expected_attempt_version)?;
        let pinned = read_pinned_outcome_contract(&tx, &before)?;
        require_validator_kind(&before, pinned.kind, OutcomeContractType::TracePredicate)?;
        let definition: TracePredicateDefinition =
            decode_pinned_definition(&before, pinned.definition)?;
        let context = read_verified_evidence_context(&tx, &before)?;
        let evaluated = evaluate_trace_predicate_definition(&context.snapshot, &definition)?;
        let compatibility = current_verification_compatibility(&tx, &before)?;
        let validator = json!({
            "schema": "debrix.trace-predicate-validator.v1",
            "schemaVersion": 1,
            "kind": OutcomeContractType::TracePredicate.as_str(),
            "label": "Debrix trace predicate",
            "version": 1,
            "executionOwner": "debrix",
            "definition": definition,
        });
        let selected_count = evaluated.selected.len();
        let selected_sample = evaluated
            .selected
            .iter()
            .take(20)
            .map(|attribute| {
                json!({
                    "spanId": attribute.span_id,
                    "value": attribute.value,
                })
            })
            .collect::<Vec<_>>();
        let mut specific = serde_json::Map::new();
        specific.insert("evaluatorVersion".into(), Value::from(1));
        specific.insert(
            "selector".into(),
            json!({"attribute": definition.selector.attribute}),
        );
        specific.insert(
            "operator".into(),
            Value::String(definition.operator.clone()),
        );
        specific.insert(
            "expected".into(),
            definition.expected.clone().unwrap_or(Value::Null),
        );
        specific.insert("selectedCount".into(), Value::from(selected_count as i64));
        specific.insert("selectedSample".into(), Value::Array(selected_sample));
        specific.insert("sampleTruncated".into(), Value::Bool(selected_count > 20));
        specific.insert(
            "evaluation".into(),
            evaluated.evaluation.map(Value::Bool).unwrap_or(Value::Null),
        );
        specific.insert(
            "reason".into(),
            evaluated
                .reason
                .map(|reason| Value::String(reason.into()))
                .unwrap_or(Value::Null),
        );
        let evidence = outcome_evidence(
            "debrix.trace-predicate-evidence.v1",
            specific,
            &before,
            &context,
            compatibility,
        );
        let completion = complete_outcome_transaction(
            self,
            &tx,
            &before,
            evaluated.result,
            OutcomeContractType::TracePredicate,
            validator,
            evidence,
            compatibility,
            &actor,
            &now,
        )?;
        tx.commit()
            .map_err(db_error("commit_trace_predicate_result"))?;
        Ok(completion)
    }

    #[cfg(test)]
    pub(crate) fn seed_verification_http_test(&self) -> VerificationLaunch {
        let failure_id = self.seed_branch_failure_for_control_test();
        let actor = MutationActor {
            kind: ActorKind::DesktopUser,
            label: "Desktop user".into(),
        };
        self.put_outcome_contract_record(
            PutOutcomeContractInput {
                failure_id: failure_id.clone(),
                expected_version: None,
                intended_behavior: "The real path succeeds".into(),
                contract_type: crate::verification::OutcomeContractType::HumanVerdict,
                definition_version: 1,
                definition: json!({"instructions":"Confirm the result is correct"}),
                provenance: json!({"source":"test"}),
            },
            actor.clone(),
        )
        .unwrap();
        self.put_actual_change_record(
            PutActualChangeInput {
                failure_id: failure_id.clone(),
                expected_version: None,
                change_type: crate::verification::ActualChangeType::Source,
                summary: "Apply the real source fix".into(),
                details: None,
                reference: "src/agent.py".into(),
                revision_ref: None,
                digest_sha256: None,
                provenance: json!({"source":"test"}),
            },
            actor.clone(),
        )
        .unwrap();
        self.arm_fix_verification_record(
            ArmFixVerificationInput {
                failure_id,
                expected_failure_version: 1,
            },
            actor,
        )
        .unwrap()
    }

    pub fn recover_verification_attempts_record(
        &self,
        actor: MutationActor,
    ) -> Result<usize, FailureServiceError> {
        let actor = actor.validate()?;
        let now = now_rfc3339_millis();
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_recover_verification"))?;
        let mut recovered = expire_armed_attempts(&tx, &actor, &now)?;
        let mut statement = tx
            .prepare(
                r#"
                SELECT id FROM failure_verification_attempts
                WHERE status = 'bound'
                ORDER BY created_at, id
                "#,
            )
            .map_err(db_error("list_bound_verification_attempts"))?;
        let ids = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(db_error("list_bound_verification_attempts"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error("list_bound_verification_attempts"))?;
        drop(statement);
        for id in ids {
            let id = VerificationAttemptId::parse(id)?;
            let Some(before) = read_verification_attempt(&tx, &id)? else {
                continue;
            };
            terminally_fail_attempt(
                &tx,
                &before,
                "verification_service_restarted",
                "The Debrix verification service restarted after the trace bound.",
                &actor,
                &now,
            )?;
            recovered += 1;
        }
        tx.commit()
            .map_err(db_error("commit_recover_verification"))?;
        Ok(recovered)
    }
}

#[cfg(test)]
mod tests {
    use opentelemetry_proto::tonic::collector::trace::v1::ExportTraceServiceRequest;
    use opentelemetry_proto::tonic::common::v1::any_value::Value as OtlpValue;
    use opentelemetry_proto::tonic::common::v1::{AnyValue, KeyValue};
    use opentelemetry_proto::tonic::resource::v1::Resource;
    use opentelemetry_proto::tonic::trace::v1::{ResourceSpans, ScopeSpans, Span};
    use rusqlite::params;
    use serde_json::json;

    use super::*;
    use crate::branches::{
        ArmBranchInput, BoundaryKind, BoundaryRole, CreateBoundaryRuleInput, CreateBranchInput,
        OperationKind,
    };
    use crate::failures::{
        FailureErrorCode, FailurePatch, ListFailuresInput, OwnerLabelFilter, UpdateFailureInput,
    };
    use crate::payloads::DEFAULT_MAX_PAYLOAD_BYTES;
    use crate::verification::{
        ActualChangeType, EvaluateTracePredicateInput, ExternalExecutionOwner,
        ExternalValidatorProvenance, ExternalValidatorSubmission, OutcomeContractType,
        SubmitExternalValidatorResultInput, VerificationBindRequest, VerificationCheckRequest,
        VerificationExecutionModel,
    };

    fn actor() -> MutationActor {
        MutationActor {
            kind: ActorKind::DesktopUser,
            label: "Desktop user".into(),
        }
    }

    fn seed_failure(db: &Db) -> FailureId {
        db.seed_branch_failure_for_control_test()
    }

    fn contract_input(
        failure_id: FailureId,
        expected_version: Option<i64>,
        behavior: &str,
    ) -> PutOutcomeContractInput {
        PutOutcomeContractInput {
            failure_id,
            expected_version,
            intended_behavior: behavior.into(),
            contract_type: OutcomeContractType::HumanVerdict,
            definition_version: 1,
            definition: json!({"instructions":"Confirm the result is correct"}),
            provenance: json!({"source":"desktop"}),
        }
    }

    fn change_input(
        failure_id: FailureId,
        expected_version: Option<i64>,
        summary: &str,
    ) -> PutActualChangeInput {
        PutActualChangeInput {
            failure_id,
            expected_version,
            change_type: ActualChangeType::Schema,
            summary: summary.into(),
            details: None,
            reference: "schema/destination.json".into(),
            revision_ref: Some("commit-123".into()),
            digest_sha256: None,
            provenance: json!({"source":"desktop"}),
        }
    }

    fn ready_failure(db: &Db) -> FailureId {
        let failure_id = seed_failure(db);
        db.put_outcome_contract_record(
            contract_input(failure_id.clone(), None, "The real path succeeds"),
            actor(),
        )
        .unwrap();
        db.put_actual_change_record(
            change_input(failure_id.clone(), None, "Apply the real schema fix"),
            actor(),
        )
        .unwrap();
        failure_id
    }

    fn bind_request(
        launch: &VerificationLaunch,
        trace_id: &str,
        root_span_id: &str,
    ) -> VerificationBindRequest {
        VerificationBindRequest {
            protocol_version: VERIFICATION_PROTOCOL_VERSION,
            request_id: "verification_bind_request_0123456789abcdef".into(),
            attempt_id: launch.attempt.id.clone(),
            run_token: launch.run_token.clone(),
            trace_id: trace_id.into(),
            runtime_span_id: root_span_id.into(),
            sdk: crate::verification::VerificationSdkIdentity {
                name: "debrix-python".into(),
                version: "0.1.0a4".into(),
                execution_model: VerificationExecutionModel::Sync,
            },
        }
    }

    fn otlp_attribute(key: &str, value: OtlpValue) -> KeyValue {
        KeyValue {
            key: key.into(),
            value: Some(AnyValue { value: Some(value) }),
            key_strindex: 0,
        }
    }

    fn verification_export(
        attempt_id: &VerificationAttemptId,
        trace_id: &str,
        root_span_id: &str,
        include_stub: bool,
    ) -> ExportTraceServiceRequest {
        verification_export_for_purpose(
            attempt_id,
            trace_id,
            root_span_id,
            include_stub,
            VerificationPurpose::FixVerification,
        )
    }

    fn verification_export_for_purpose(
        attempt_id: &VerificationAttemptId,
        trace_id: &str,
        root_span_id: &str,
        include_stub: bool,
        purpose: VerificationPurpose,
    ) -> ExportTraceServiceRequest {
        let trace_bytes = hex::decode(trace_id).unwrap();
        let root_bytes = hex::decode(root_span_id).unwrap();
        let child_span_id = if root_span_id == "1111111111111111" {
            "2222222222222222".to_owned()
        } else {
            let mut bytes = root_bytes.clone();
            *bytes.last_mut().unwrap() ^= 1;
            hex::encode(bytes)
        };
        let attributes = |extra_stub: bool| {
            let mut values = vec![
                otlp_attribute(
                    semconv::attr::SPAN_KIND,
                    OtlpValue::StringValue("agent".into()),
                ),
                otlp_attribute(
                    semconv::attr::VERIFICATION_ATTEMPT_ID,
                    OtlpValue::StringValue(attempt_id.as_str().into()),
                ),
                otlp_attribute(
                    semconv::attr::VERIFICATION_PURPOSE,
                    OtlpValue::StringValue(purpose.as_str().into()),
                ),
                otlp_attribute(
                    semconv::attr::VERIFICATION_PROTOCOL_VERSION,
                    OtlpValue::IntValue(1),
                ),
                otlp_attribute(
                    semconv::attr::VERIFICATION_ROOT_SPAN_ID,
                    OtlpValue::StringValue(root_span_id.into()),
                ),
                otlp_attribute(
                    semconv::attr::VERIFICATION_NO_OVERRIDES,
                    OtlpValue::BoolValue(true),
                ),
            ];
            if extra_stub {
                values.push(otlp_attribute(
                    semconv::attr::STUB,
                    OtlpValue::StringValue("mock".into()),
                ));
            }
            values
        };
        ExportTraceServiceRequest {
            resource_spans: vec![ResourceSpans {
                resource: Some(Resource {
                    attributes: vec![otlp_attribute(
                        "service.name",
                        OtlpValue::StringValue("verification-test".into()),
                    )],
                    ..Default::default()
                }),
                scope_spans: vec![ScopeSpans {
                    spans: vec![
                        Span {
                            trace_id: trace_bytes.clone(),
                            span_id: root_bytes.clone(),
                            name: "verification-root".into(),
                            start_time_unix_nano: 10,
                            end_time_unix_nano: 40,
                            attributes: attributes(false),
                            ..Default::default()
                        },
                        Span {
                            trace_id: trace_bytes,
                            span_id: hex::decode(&child_span_id).unwrap(),
                            parent_span_id: root_bytes,
                            name: "verification-child".into(),
                            start_time_unix_nano: 20,
                            end_time_unix_nano: 30,
                            attributes: attributes(include_stub),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }],
                ..Default::default()
            }],
        }
    }

    fn test_blob_store(label: &str) -> BlobStore {
        let dir = std::env::temp_dir().join(format!(
            "debrix-verification-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        BlobStore::open(dir, DEFAULT_MAX_PAYLOAD_BYTES).unwrap()
    }

    fn awaiting_verdict_for_contract_with_attributes(
        db: &Db,
        label: &str,
        contract_type: OutcomeContractType,
        definition: Value,
        attributes: Vec<KeyValue>,
    ) -> (FailureId, VerificationAttempt) {
        let failure_id = seed_failure(db);
        db.put_outcome_contract_record(
            PutOutcomeContractInput {
                failure_id: failure_id.clone(),
                expected_version: None,
                intended_behavior: "The real path succeeds".into(),
                contract_type,
                definition_version: 1,
                definition,
                provenance: json!({"source":"desktop"}),
            },
            actor(),
        )
        .unwrap();
        db.put_actual_change_record(
            change_input(failure_id.clone(), None, "Apply the real schema fix"),
            actor(),
        )
        .unwrap();
        let launch = db
            .arm_fix_verification_record(
                ArmFixVerificationInput {
                    failure_id: failure_id.clone(),
                    expected_failure_version: 1,
                },
                actor(),
            )
            .unwrap();
        let trace_id = "11111111111111111111111111111111";
        let root_span_id = "1111111111111111";
        db.bind_verification_record(bind_request(&launch, trace_id, root_span_id), actor())
            .unwrap();
        let mut export = verification_export(&launch.attempt.id, trace_id, root_span_id, false);
        export.resource_spans[0].scope_spans[0].spans[1]
            .attributes
            .extend(attributes);
        db.ingest_export(&export).unwrap();
        let blobs = test_blob_store(label);
        assert_eq!(
            db.finalize_ready_verification_attempts_record(&blobs, actor())
                .unwrap(),
            1
        );
        let attempt = db
            .get_verification_attempt_record(&launch.attempt.id)
            .unwrap()
            .unwrap();
        assert_eq!(attempt.status, VerificationAttemptStatus::AwaitingResult);
        (failure_id, attempt)
    }

    fn awaiting_verdict_for_contract(
        db: &Db,
        label: &str,
        contract_type: OutcomeContractType,
        definition: Value,
    ) -> (FailureId, VerificationAttempt) {
        awaiting_verdict_for_contract_with_attributes(
            db,
            label,
            contract_type,
            definition,
            Vec::new(),
        )
    }

    fn awaiting_human_verdict(db: &Db, label: &str) -> (FailureId, VerificationAttempt) {
        awaiting_verdict_for_contract(
            db,
            label,
            OutcomeContractType::HumanVerdict,
            json!({"instructions":"Confirm the result is correct"}),
        )
    }

    fn external_provenance(producer: &str) -> ExternalValidatorProvenance {
        ExternalValidatorProvenance {
            execution_owner: ExternalExecutionOwner::CodingAgent,
            producer: producer.into(),
            run_id: "run-123".into(),
            artifact_ref: "artifacts/result.json".into(),
            observed_at: Some("2026-07-26T06:30:00.000Z".into()),
            metadata: json!({"workflow":"project-owned"}),
        }
    }

    fn regression_recipe(name: &str) -> RegressionRecipeInput {
        RegressionRecipeInput {
            name: name.into(),
            instructions: "Invoke the original project-owned scenario with these bindings.".into(),
            entrypoint_ref: Some("tests/test_destination.py::test_result".into()),
            execution_owner: ExternalExecutionOwner::CodingAgent,
            provenance: json!({"source":"desktop"}),
        }
    }

    fn fixed_human_source(db: &Db, label: &str) -> VerificationCompletion {
        let (_, attempt) = awaiting_human_verdict(db, label);
        db.submit_human_verdict_record(
            SubmitHumanVerdictInput {
                attempt_id: attempt.id,
                expected_attempt_version: attempt.version,
                verdict: OutcomeResultValue::Passed,
                notes: Some("The real path passed.".into()),
            },
            actor(),
        )
        .unwrap()
    }

    fn generated_regression(db: &Db, label: &str) -> FailureRegressionDetail {
        let fixed = fixed_human_source(db, label);
        db.generate_regression_record(
            GenerateRegressionInput {
                source_attempt_id: fixed.attempt.id,
                recipe: regression_recipe("Destination result regression"),
            },
            actor(),
        )
        .unwrap()
    }

    fn validator_definition(contract_type: OutcomeContractType) -> (Value, Vec<KeyValue>) {
        match contract_type {
            OutcomeContractType::HumanVerdict => (
                json!({"instructions":"Confirm the project-owned result"}),
                Vec::new(),
            ),
            OutcomeContractType::DeterministicTest => (
                json!({
                    "testRef":"tests/test_fix.py::test_fixed",
                    "instructions":"Run the project test"
                }),
                Vec::new(),
            ),
            OutcomeContractType::StatePredicate => (
                json!({
                    "stateRef":"orders/latest",
                    "expression":"status == 'confirmed'",
                    "instructions":"Use the project state adapter"
                }),
                Vec::new(),
            ),
            OutcomeContractType::ProbabilisticJudge => (
                json!({
                    "model":"provider/model",
                    "rubric":"Score usefulness",
                    "threshold":0.8,
                    "samples":3
                }),
                Vec::new(),
            ),
            OutcomeContractType::TracePredicate => (
                json!({
                    "subject":"trace",
                    "selector":{"attribute":"app.regression_pass"},
                    "operator":"eq",
                    "expected":true
                }),
                vec![otlp_attribute(
                    "app.regression_pass",
                    OtlpValue::BoolValue(true),
                )],
            ),
        }
    }

    fn complete_validator_as_pass(
        db: &Db,
        attempt: VerificationAttempt,
        contract_type: OutcomeContractType,
    ) -> VerificationCompletion {
        match contract_type {
            OutcomeContractType::HumanVerdict => db
                .submit_human_verdict_record(
                    SubmitHumanVerdictInput {
                        attempt_id: attempt.id,
                        expected_attempt_version: attempt.version,
                        verdict: OutcomeResultValue::Passed,
                        notes: Some("The project-owned scenario passed.".into()),
                    },
                    actor(),
                )
                .unwrap(),
            OutcomeContractType::DeterministicTest => db
                .submit_external_validator_result_record(
                    SubmitExternalValidatorResultInput {
                        attempt_id: attempt.id,
                        expected_attempt_version: attempt.version,
                        submission: ExternalValidatorSubmission::DeterministicTest {
                            result: OutcomeResultValue::Passed,
                            test_ref: "tests/test_fix.py::test_fixed".into(),
                            summary: "The project test passed.".into(),
                            assertion_ref: Some("artifact://junit/test_fixed".into()),
                            exit_code: Some(0),
                            provenance: external_provenance("pytest"),
                        },
                    },
                    actor(),
                )
                .unwrap(),
            OutcomeContractType::StatePredicate => db
                .submit_external_validator_result_record(
                    SubmitExternalValidatorResultInput {
                        attempt_id: attempt.id,
                        expected_attempt_version: attempt.version,
                        submission: ExternalValidatorSubmission::StatePredicate {
                            result: OutcomeResultValue::Passed,
                            state_ref: "orders/latest".into(),
                            assertion_ref: "artifact://state/orders/latest".into(),
                            summary: "The project state matched.".into(),
                            provenance: external_provenance("state-adapter"),
                        },
                    },
                    actor(),
                )
                .unwrap(),
            OutcomeContractType::ProbabilisticJudge => db
                .submit_external_validator_result_record(
                    SubmitExternalValidatorResultInput {
                        attempt_id: attempt.id,
                        expected_attempt_version: attempt.version,
                        submission: ExternalValidatorSubmission::ProbabilisticJudge {
                            model: "provider/model".into(),
                            scores: vec![0.8, 0.9, 0.85],
                            inconclusive_reason: None,
                            provenance: external_provenance("judge-harness"),
                        },
                    },
                    actor(),
                )
                .unwrap(),
            OutcomeContractType::TracePredicate => db
                .evaluate_trace_predicate_record(
                    EvaluateTracePredicateInput {
                        attempt_id: attempt.id,
                        expected_attempt_version: attempt.version,
                    },
                    actor(),
                )
                .unwrap(),
        }
    }

    fn fixed_source_for_validator(
        db: &Db,
        label: &str,
        contract_type: OutcomeContractType,
    ) -> VerificationCompletion {
        let (definition, attributes) = validator_definition(contract_type);
        let (_, attempt) = awaiting_verdict_for_contract_with_attributes(
            db,
            label,
            contract_type,
            definition,
            attributes,
        );
        complete_validator_as_pass(db, attempt, contract_type)
    }

    #[test]
    fn migration_v11_installs_complete_envelope_and_preserves_foreign_keys() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn.lock().unwrap();
        let applied: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM schema_migrations WHERE version = 11",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(applied, 1);
        for table in [
            "failure_outcome_contracts",
            "failure_outcome_contract_revisions",
            "failure_actual_changes",
            "failure_actual_change_revisions",
            "failure_verification_attempts",
            "failure_verification_snapshots",
            "failure_verification_payload_pins",
            "failure_outcome_results",
            "failure_fixed_proofs",
            "failure_regressions",
            "failure_regression_recipe_revisions",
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
        let violations: i64 = conn
            .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(violations, 0);
        let foreign_keys: i64 = conn
            .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
            .unwrap();
        assert_eq!(foreign_keys, 1);
    }

    #[test]
    fn migration_v12_pins_regression_recipe_identity_and_is_atomic() {
        let db = Db::open_in_memory().unwrap();
        let detail = generated_regression(&db, "migration-v12-pin");
        let conn = db.conn.lock().unwrap();
        let applied: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM schema_migrations WHERE version = 12",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(applied, 1);
        let column: i64 = conn
            .query_row(
                r#"
                SELECT COUNT(*)
                FROM pragma_table_info('failure_verification_attempts')
                WHERE name = 'regression_recipe_revision'
                "#,
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(column, 1);
        let attempt_id = VerificationAttemptId::generate();
        let invalid = conn.execute(
            r#"
            INSERT INTO failure_verification_attempts (
              id, failure_id, failure_version, contract_id, contract_revision,
              actual_change_id, actual_change_revision, purpose, regression_id,
              original_snapshot_id, original_snapshot_digest, status,
              protocol_version, run_token_digest, run_token_expires_at,
              version, created_at, updated_at, regression_recipe_revision
            ) VALUES (
              ?1, ?2, 1, ?3, ?4, ?5, ?6, 'regression_rerun', ?7,
              ?8, ?9, 'armed', 1, ?10, '2099-01-01T00:00:00.000Z',
              1, '2026-07-26T00:00:00.000Z', '2026-07-26T00:00:00.000Z', 999
            )
            "#,
            params![
                attempt_id.as_str(),
                detail.regression.failure_id.as_str(),
                detail.regression.contract_id.as_str(),
                detail.regression.contract_revision,
                detail.regression.actual_change_id.as_str(),
                detail.regression.actual_change_revision,
                detail.regression.id.as_str(),
                detail.regression.original_snapshot_id,
                detail.regression.original_snapshot_digest,
                "a".repeat(64),
            ],
        );
        assert!(invalid.is_err());
        let stored: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM failure_verification_attempts WHERE id = ?1",
                params![attempt_id.as_str()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(stored, 0);
    }

    #[test]
    fn migration_v12_rolls_back_every_schema_change_after_an_injected_failure() {
        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        for migration in [
            super::super::MIGRATION_V1,
            super::super::MIGRATION_V2,
            super::super::MIGRATION_V3,
            super::super::MIGRATION_V4,
            super::super::MIGRATION_V5,
            super::super::MIGRATION_V6,
            super::super::MIGRATION_V7,
            super::super::failures::MIGRATION_V8,
            super::super::reproductions::MIGRATION_V9,
            super::super::branches::MIGRATION_V10,
        ] {
            conn.execute_batch(migration).unwrap();
        }
        conn.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
        conn.execute_batch(MIGRATION_V11).unwrap();
        conn.execute("INSERT INTO schema_migrations (version) VALUES (11)", [])
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();

        {
            let tx = conn.transaction().unwrap();
            let injected = format!(
                "{}\nINSERT INTO intentionally_missing_v12_table(value) VALUES (1);",
                MIGRATION_V12
            );
            assert!(tx.execute_batch(&injected).is_err());
        }

        let column: i64 = conn
            .query_row(
                r#"
                SELECT COUNT(*)
                FROM pragma_table_info('failure_verification_attempts')
                WHERE name = 'regression_recipe_revision'
                "#,
                [],
                |row| row.get(0),
            )
            .unwrap();
        let triggers: i64 = conn
            .query_row(
                r#"
                SELECT COUNT(*) FROM sqlite_master
                WHERE type = 'trigger'
                  AND name IN (
                    'failure_verification_attempts_recipe_pin_insert',
                    'failure_verification_attempts_recipe_pin_no_update'
                  )
                "#,
                [],
                |row| row.get(0),
            )
            .unwrap();
        let index: i64 = conn
            .query_row(
                r#"
                SELECT COUNT(*) FROM sqlite_master
                WHERE type = 'index'
                  AND name = 'idx_failure_regression_attempt_history'
                "#,
                [],
                |row| row.get(0),
            )
            .unwrap();
        let applied: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM schema_migrations WHERE version = 12",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!((column, triggers, index, applied), (0, 0, 0, 0));
    }

    #[test]
    fn migration_v11_rolls_back_a_real_v10_rebuild_and_restores_foreign_keys() {
        let db = Db::from_connection(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
        {
            let conn = db.conn.lock().unwrap();
            for migration in [
                super::super::MIGRATION_V1,
                super::super::MIGRATION_V2,
                super::super::MIGRATION_V3,
                super::super::MIGRATION_V4,
                super::super::MIGRATION_V5,
                super::super::MIGRATION_V6,
                super::super::MIGRATION_V7,
                super::super::failures::MIGRATION_V8,
                super::super::reproductions::MIGRATION_V9,
                super::super::branches::MIGRATION_V10,
            ] {
                conn.execute_batch(migration).unwrap();
            }
            let failure_id = FailureId::generate();
            conn.execute(
                r#"
                INSERT INTO failures (
                  id, title, status, version, created_at, updated_at, last_activity_at
                ) VALUES (?1, 'v10 failure', 'investigating', 1, ?2, ?2, ?2)
                "#,
                params![failure_id.as_str(), "2026-07-26T00:00:00.000Z"],
            )
            .unwrap();
            conn.execute(
                r#"
                INSERT INTO failure_branches (
                  id, failure_id, parent_branch_id, depth, baseline_kind,
                  baseline_snapshot_id, baseline_digest, title, hypothesis,
                  change_summary, constants_json, version, created_at, updated_at
                ) VALUES (
                  'branch_v10', ?1, NULL, 1, 'original', 'snapshot_v10', ?2,
                  'Existing branch', 'Existing hypothesis', NULL, '{}', 1, ?3, ?3
                )
                "#,
                params![
                    failure_id.as_str(),
                    "a".repeat(64),
                    "2026-07-26T00:00:00.000Z"
                ],
            )
            .unwrap();
            conn.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
        }
        let invalid = format!("{MIGRATION_V11}\nTHIS IS NOT SQL;");
        let migration = {
            let mut conn = db.conn.lock().unwrap();
            let result = (|| -> Result<(), rusqlite::Error> {
                let tx = conn.transaction()?;
                tx.execute_batch(&invalid)?;
                tx.commit()
            })();
            conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
            result
        };
        assert!(migration.is_err());
        let conn = db.conn.lock().unwrap();
        let v10_failure: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM failures WHERE title = 'v10 failure'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let v10_branch: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM failure_branches WHERE id = 'branch_v10'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let outcome_table: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'failure_outcome_contracts')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!((v10_failure, v10_branch, outcome_table), (1, 1, false));
        assert!(conn
            .execute(
                "UPDATE failures SET status = 'fixed' WHERE title = 'v10 failure'",
                [],
            )
            .is_err());
        let foreign_keys: i64 = conn
            .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
            .unwrap();
        assert_eq!(foreign_keys, 1);
    }

    #[test]
    fn contract_and_change_revisions_are_immutable_restart_safe_and_idempotent() {
        let db = Db::open_in_memory().unwrap();
        let failure_id = seed_failure(&db);
        let first = db
            .put_outcome_contract_record(
                contract_input(failure_id.clone(), None, "Useful destination"),
                actor(),
            )
            .unwrap();
        assert_eq!(first.value.current_revision, 1);
        assert!(first.activity.is_some());
        let noop = db
            .put_outcome_contract_record(
                contract_input(failure_id.clone(), Some(1), "Useful destination"),
                actor(),
            )
            .unwrap();
        assert_eq!(noop.value.version, 1);
        assert!(noop.activity.is_none());
        let revised = db
            .put_outcome_contract_record(
                contract_input(failure_id.clone(), Some(1), "Non-empty destination"),
                actor(),
            )
            .unwrap();
        assert_eq!(revised.value.current_revision, 2);
        assert_eq!(
            revised.value.revisions[0].intended_behavior,
            "Useful destination"
        );

        let change = db
            .put_actual_change_record(
                change_input(failure_id.clone(), None, "Require country_code"),
                actor(),
            )
            .unwrap();
        assert_eq!(change.value.current_revision, 1);
        let setup = db.get_verification_setup_record(&failure_id).unwrap();
        assert!(setup.ready_to_arm);
        assert_eq!(
            read_outcome_contract_state(&db.conn.lock().unwrap(), &failure_id).unwrap(),
            OutcomeContractState::Defined
        );
        let stale = db
            .put_actual_change_record(
                change_input(failure_id.clone(), Some(2), "Wrong version"),
                actor(),
            )
            .unwrap_err();
        assert_eq!(stale.code, FailureErrorCode::VersionConflict);
    }

    #[test]
    fn contract_and_change_history_survive_database_restart() {
        let path = std::env::temp_dir().join(format!(
            "debrix-fw31-restart-{}-{}.sqlite",
            std::process::id(),
            crate::failures::generate_prefixed_id("test")
        ));
        let _ = std::fs::remove_file(&path);
        let db = Db::open(&path).unwrap();
        let failure_id = seed_failure(&db);
        let contract = db
            .put_outcome_contract_record(
                contract_input(failure_id.clone(), None, "Restart-safe success"),
                actor(),
            )
            .unwrap()
            .value;
        let change = db
            .put_actual_change_record(
                change_input(failure_id.clone(), None, "Restart-safe change"),
                actor(),
            )
            .unwrap()
            .value;
        drop(db);

        let reopened = Db::open(&path).unwrap();
        let setup = reopened.get_verification_setup_record(&failure_id).unwrap();
        assert_eq!(setup.outcome_contract.as_ref().unwrap().id, contract.id);
        assert_eq!(setup.actual_change.as_ref().unwrap().id, change.id);
        assert!(setup.ready_to_arm);
        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn concurrent_contract_revisions_have_one_optimistic_winner() {
        use std::sync::{Arc, Barrier};
        use std::thread;

        let path = std::env::temp_dir().join(format!(
            "debrix-fw31-concurrency-{}-{}.sqlite",
            std::process::id(),
            crate::failures::generate_prefixed_id("test")
        ));
        let _ = std::fs::remove_file(&path);
        let first_db = Db::open(&path).unwrap();
        let failure_id = seed_failure(&first_db);
        first_db
            .put_outcome_contract_record(
                contract_input(failure_id.clone(), None, "Initial success"),
                actor(),
            )
            .unwrap();
        let second_db = Db::open(&path).unwrap();
        let barrier = Arc::new(Barrier::new(3));
        let first_barrier = barrier.clone();
        let second_barrier = barrier.clone();
        let first_failure_id = failure_id.clone();
        let second_failure_id = failure_id.clone();
        let first = thread::spawn(move || {
            first_barrier.wait();
            first_db.put_outcome_contract_record(
                contract_input(first_failure_id, Some(1), "First writer"),
                actor(),
            )
        });
        let second = thread::spawn(move || {
            second_barrier.wait();
            second_db.put_outcome_contract_record(
                contract_input(second_failure_id, Some(1), "Second writer"),
                actor(),
            )
        });
        barrier.wait();
        let results = [first.join().unwrap(), second.join().unwrap()];
        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
        assert_eq!(
            results
                .iter()
                .filter_map(|result| result.as_ref().err())
                .filter(|error| error.code == FailureErrorCode::VersionConflict)
                .count(),
            1
        );
        let reopened = Db::open(&path).unwrap();
        assert_eq!(
            reopened
                .get_outcome_contract_record(&failure_id)
                .unwrap()
                .unwrap()
                .current_revision,
            2
        );
        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn fixed_blocks_definition_edits_and_only_reopens_to_investigating() {
        let db = Db::open_in_memory().unwrap();
        let failure_id = seed_failure(&db);
        db.conn
            .lock()
            .unwrap()
            .execute(
                "UPDATE failures SET status = 'fixed' WHERE id = ?1",
                params![failure_id.as_str()],
            )
            .unwrap();
        let blocked = db
            .put_outcome_contract_record(
                contract_input(failure_id.clone(), None, "Cannot edit"),
                actor(),
            )
            .unwrap_err();
        assert_eq!(blocked.code, FailureErrorCode::InvalidTransition);

        let reopened = db
            .update_failure_record(
                UpdateFailureInput {
                    failure_id: failure_id.clone(),
                    expected_version: 1,
                    patch: FailurePatch {
                        title: None,
                        status: Some("investigating".into()),
                        owner_label: None,
                    },
                },
                actor(),
            )
            .unwrap();
        assert_eq!(reopened.value.status, FailureStatus::Investigating);
        assert!(db
            .put_outcome_contract_record(contract_input(failure_id, None, "Now editable"), actor(),)
            .is_ok());
    }

    #[test]
    fn failure_lists_include_fixed_and_derive_defined_state() {
        let db = Db::open_in_memory().unwrap();
        let failure_id = seed_failure(&db);
        db.put_outcome_contract_record(
            contract_input(failure_id.clone(), None, "Defined success"),
            actor(),
        )
        .unwrap();
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                r#"
                INSERT INTO failure_trace_links (
                  id, failure_id, role, trace_id, replay_session_id, created_at
                ) VALUES ('trace_link_fixed', ?1, 'source', 'source-trace', NULL, ?2)
                "#,
                params![failure_id.as_str(), "2026-07-26T00:00:00.000Z"],
            )
            .unwrap();
            conn.execute(
                "UPDATE failures SET status = 'fixed' WHERE id = ?1",
                params![failure_id.as_str()],
            )
            .unwrap();
        }
        let fixed = db
            .list_failure_summaries(ListFailuresInput {
                statuses: vec!["fixed".into()],
                owner_label: OwnerLabelFilter::Any,
                limit: Some(10),
                after: None,
            })
            .unwrap();
        assert_eq!(fixed.items.len(), 1);
        assert_eq!(fixed.items[0].failure.status, FailureStatus::Fixed);
        assert_eq!(
            fixed.items[0].failure.outcome_contract_state,
            OutcomeContractState::Defined
        );
        let all = db
            .list_failure_summaries(ListFailuresInput {
                statuses: vec![],
                owner_label: OwnerLabelFilter::Any,
                limit: Some(10),
                after: None,
            })
            .unwrap();
        assert_eq!(all.items.len(), 1);
    }

    #[test]
    fn aggregate_deletion_removes_every_v11_record() {
        let db = Db::open_in_memory().unwrap();
        let failure_id = seed_failure(&db);
        db.put_outcome_contract_record(
            contract_input(failure_id.clone(), None, "Success"),
            actor(),
        )
        .unwrap();
        db.put_actual_change_record(
            change_input(failure_id.clone(), None, "Real change"),
            actor(),
        )
        .unwrap();
        let (version, display_number): (i64, i64) = db
            .conn
            .lock()
            .unwrap()
            .query_row(
                "SELECT version, display_number FROM failures WHERE id = ?1",
                params![failure_id.as_str()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        db.delete_failure_aggregate(crate::failures::DeleteFailureInput {
            failure_id,
            expected_version: version,
            confirm_display_number: display_number,
        })
        .unwrap();
        let conn = db.conn.lock().unwrap();
        let contracts: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM failure_outcome_contracts",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let changes: i64 = conn
            .query_row("SELECT COUNT(*) FROM failure_actual_changes", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!((contracts, changes), (0, 0));
    }

    #[test]
    fn delete_everything_removes_v12_regression_aggregate_rows() {
        let db = Db::open_in_memory().unwrap();
        let failure_id = seed_failure(&db);
        db.put_outcome_contract_record(
            contract_input(failure_id.clone(), None, "Success"),
            actor(),
        )
        .unwrap();
        db.put_actual_change_record(change_input(failure_id, None, "Real change"), actor())
            .unwrap();
        let generated = generated_regression(&db, "delete-everything-regression");
        let launch = db
            .start_regression_rerun_record(
                StartRegressionRerunInput {
                    regression_id: generated.regression.id,
                    expected_version: generated.regression.version,
                },
                actor(),
            )
            .unwrap();
        db.cancel_verification_attempt_record(
            CancelVerificationAttemptInput {
                attempt_id: launch.launch.attempt.id,
                expected_version: launch.launch.attempt.version,
                reason: Some("Delete everything test".into()),
            },
            actor(),
        )
        .unwrap();
        db.delete_everything().unwrap();
        let conn = db.conn.lock().unwrap();
        let counts: (i64, i64, i64, i64, i64, i64) = conn
            .query_row(
                r#"
                SELECT
                  (SELECT COUNT(*) FROM failures),
                  (SELECT COUNT(*) FROM failure_outcome_contracts),
                  (SELECT COUNT(*) FROM failure_actual_changes),
                  (SELECT COUNT(*) FROM failure_regressions),
                  (SELECT COUNT(*) FROM failure_regression_recipe_revisions),
                  (SELECT COUNT(*) FROM failure_verification_attempts)
                "#,
                [],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                    ))
                },
            )
            .unwrap();
        assert_eq!(counts, (0, 0, 0, 0, 0, 0));
    }

    #[test]
    fn verification_arm_bind_check_is_one_trace_and_secret_safe() {
        let db = Db::open_in_memory().unwrap();
        let failure_id = ready_failure(&db);
        let failure_version = db
            .conn
            .lock()
            .unwrap()
            .query_row(
                "SELECT version FROM failures WHERE id = ?1",
                params![failure_id.as_str()],
                |row| row.get(0),
            )
            .unwrap();
        let launch = db
            .arm_fix_verification_record(
                ArmFixVerificationInput {
                    failure_id,
                    expected_failure_version: failure_version,
                },
                actor(),
            )
            .unwrap();
        assert_eq!(launch.run_token.len(), 43);
        assert_eq!(
            launch.environment["DEBRIX_VERIFICATION_TOKEN"],
            launch.run_token
        );
        let (stored_digest, activity): (String, String) = db
            .conn
            .lock()
            .unwrap()
            .query_row(
                r#"
                SELECT attempt.run_token_digest, activity.after_json
                FROM failure_verification_attempts attempt
                JOIN failure_activity activity
                  ON activity.subject_id = attempt.id
                 AND activity.event_kind = 'verification_armed'
                WHERE attempt.id = ?1
                "#,
                params![launch.attempt.id.as_str()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(stored_digest.len(), 64);
        assert!(!activity.contains(&launch.run_token));
        assert!(!activity.contains(&stored_digest));

        let trace_id = "11111111111111111111111111111111";
        let root_span_id = "1111111111111111";
        let request = bind_request(&launch, trace_id, root_span_id);
        let receipt = db
            .bind_verification_record(request.clone(), actor())
            .unwrap();
        assert_eq!(receipt.trace_id, trace_id);
        assert_eq!(receipt.root_span_id, root_span_id);
        assert_eq!(
            db.bind_verification_record(request, actor()).unwrap(),
            receipt
        );
        let bound_attempt = db
            .get_verification_attempt_record(&launch.attempt.id)
            .unwrap()
            .unwrap();
        assert_eq!(bound_attempt.sdk.as_ref().unwrap()["name"], "debrix-python");
        assert!(bound_attempt.sdk.as_ref().unwrap()["bindRequestId"].is_null());
        let bound_activity: String = db
            .conn
            .lock()
            .unwrap()
            .query_row(
                r#"
                SELECT after_json
                FROM failure_activity
                WHERE subject_id = ?1 AND event_kind = 'verification_bound'
                "#,
                params![launch.attempt.id.as_str()],
                |row| row.get(0),
            )
            .unwrap();
        assert!(!bound_activity.contains("bindRequestId"));
        assert!(!bound_activity.contains("verification_bind_request_0123456789abcdef"));
        let stored_token: Option<String> = db
            .conn
            .lock()
            .unwrap()
            .query_row(
                "SELECT run_token_digest FROM failure_verification_attempts WHERE id = ?1",
                params![launch.attempt.id.as_str()],
                |row| row.get(0),
            )
            .unwrap();
        assert!(stored_token.is_none());
        let check = db
            .check_verification_record(VerificationCheckRequest {
                protocol_version: VERIFICATION_PROTOCOL_VERSION,
                attempt_id: launch.attempt.id.clone(),
                trace_id: trace_id.into(),
                runtime_span_id: "2222222222222222".into(),
                execution_model: VerificationExecutionModel::Sync,
            })
            .unwrap();
        assert_eq!(check.status, VerificationAttemptStatus::Bound);

        let mut second = bind_request(
            &launch,
            "33333333333333333333333333333333",
            "3333333333333333",
        );
        second.request_id = "verification_bind_request_fedcba9876543210".into();
        assert_eq!(
            db.bind_verification_record(second, actor())
                .unwrap_err()
                .code,
            crate::failures::FailureErrorCode::VerificationConflict
        );
    }

    #[test]
    fn expired_and_restarted_verification_attempts_fail_closed() {
        let db = Db::open_in_memory().unwrap();
        let failure_id = ready_failure(&db);
        let launch = db
            .arm_fix_verification_record(
                ArmFixVerificationInput {
                    failure_id,
                    expected_failure_version: 1,
                },
                actor(),
            )
            .unwrap();
        db.conn
            .lock()
            .unwrap()
            .execute(
                r#"
                UPDATE failure_verification_attempts
                SET run_token_expires_at = '2020-01-01T00:00:00.000Z'
                WHERE id = ?1
                "#,
                params![launch.attempt.id.as_str()],
            )
            .unwrap();
        assert_eq!(
            db.bind_verification_record(
                bind_request(
                    &launch,
                    "11111111111111111111111111111111",
                    "1111111111111111",
                ),
                actor(),
            )
            .unwrap_err()
            .code,
            crate::failures::FailureErrorCode::VerificationControlLost
        );
        let expired = db
            .get_verification_attempt_record(&launch.attempt.id)
            .unwrap()
            .unwrap();
        assert_eq!(expired.status, VerificationAttemptStatus::ControlFailed);
        assert_eq!(
            expired.failure_code.as_deref(),
            Some("verification_token_expired")
        );

        let second = db
            .arm_fix_verification_record(
                ArmFixVerificationInput {
                    failure_id: expired.failure_id,
                    expected_failure_version: 1,
                },
                actor(),
            )
            .unwrap();
        db.bind_verification_record(
            bind_request(
                &second,
                "22222222222222222222222222222222",
                "2222222222222222",
            ),
            actor(),
        )
        .unwrap();
        assert_eq!(db.recover_verification_attempts_record(actor()).unwrap(), 1);
        let recovered = db
            .get_verification_attempt_record(&second.attempt.id)
            .unwrap()
            .unwrap();
        assert_eq!(recovered.status, VerificationAttemptStatus::ControlFailed);
        assert_eq!(
            recovered.failure_code.as_deref(),
            Some("verification_service_restarted")
        );
    }

    #[test]
    fn clean_verification_trace_freezes_immutable_awaiting_result_evidence() {
        let db = Db::open_in_memory().unwrap();
        let failure_id = ready_failure(&db);
        let launch = db
            .arm_fix_verification_record(
                ArmFixVerificationInput {
                    failure_id: failure_id.clone(),
                    expected_failure_version: 1,
                },
                actor(),
            )
            .unwrap();
        let trace_id = "11111111111111111111111111111111";
        let root_span_id = "1111111111111111";
        db.bind_verification_record(bind_request(&launch, trace_id, root_span_id), actor())
            .unwrap();
        db.ingest_export(&verification_export(
            &launch.attempt.id,
            trace_id,
            root_span_id,
            false,
        ))
        .unwrap();
        let blobs = test_blob_store("clean");
        assert_eq!(
            db.finalize_ready_verification_attempts_record(&blobs, actor())
                .unwrap(),
            1
        );
        let attempt = db
            .get_verification_attempt_record(&launch.attempt.id)
            .unwrap()
            .unwrap();
        assert_eq!(attempt.status, VerificationAttemptStatus::AwaitingResult);
        assert_eq!(
            attempt.no_override_audit.as_ref().unwrap()["matchingVerificationProvenance"],
            true
        );
        let audit = db.get_failure_audit_report(&failure_id).unwrap();
        assert!(audit.facts.iter().any(|fact| {
            fact.event_kind == "verification_evidence_ready"
                && fact.no_override_verified == Some(true)
        }));
        let snapshot = db
            .get_verification_snapshot_record(&launch.attempt.id)
            .unwrap()
            .unwrap();
        assert_eq!(
            snapshot.canonical["schema"],
            "debrix.verification-snapshot.v1"
        );
        assert_eq!(snapshot.span_count, 2);
        assert_eq!(snapshot.payload_count, 0);
        assert_eq!(
            db.finalize_ready_verification_attempts_record(&blobs, actor())
                .unwrap(),
            0
        );
        assert!(db
            .conn
            .lock()
            .unwrap()
            .execute(
                "UPDATE failure_verification_snapshots SET span_count = 3 WHERE id = ?1",
                params![snapshot.id.as_str()],
            )
            .is_err());
    }

    #[test]
    fn verification_waits_for_a_referenced_payload_before_freezing_evidence() {
        let db = Db::open_in_memory().unwrap();
        let failure_id = ready_failure(&db);
        let launch = db
            .arm_fix_verification_record(
                ArmFixVerificationInput {
                    failure_id,
                    expected_failure_version: 1,
                },
                actor(),
            )
            .unwrap();
        let trace_id = "11111111111111111111111111111111";
        let root_span_id = "1111111111111111";
        db.bind_verification_record(bind_request(&launch, trace_id, root_span_id), actor())
            .unwrap();
        let body = br#"{"content":"verification payload"}"#;
        let sha = hex::encode(Sha256::digest(body));
        let mut export = verification_export(&launch.attempt.id, trace_id, root_span_id, false);
        export.resource_spans[0].scope_spans[0].spans[1]
            .attributes
            .push(otlp_attribute(
                semconv::attr::MESSAGES_BLOB_REF,
                OtlpValue::StringValue(format!("sha256:{sha}")),
            ));
        db.ingest_export(&export).unwrap();
        let blobs = test_blob_store("payload-wait");
        assert_eq!(
            db.finalize_ready_verification_attempts_record(&blobs, actor())
                .unwrap(),
            0
        );
        assert_eq!(
            db.get_verification_attempt_record(&launch.attempt.id)
                .unwrap()
                .unwrap()
                .status,
            VerificationAttemptStatus::Bound
        );
        assert!(db
            .get_verification_snapshot_record(&launch.attempt.id)
            .unwrap()
            .is_none());

        let (stored_sha, bytes) = blobs.put_uncompressed(body).unwrap();
        assert_eq!(stored_sha, sha);
        let path = blobs.path_for_sha(&sha).to_string_lossy().to_string();
        db.upsert_payload(crate::db::PayloadUpsert {
            sha256: &sha,
            path: &path,
            bytes: bytes as i64,
            kind: Some("messages"),
            service_name: Some("verification-test"),
            agent_name: None,
            trace_id: Some(trace_id),
        })
        .unwrap();
        assert_eq!(
            db.finalize_ready_verification_attempts_record(&blobs, actor())
                .unwrap(),
            1
        );
        let snapshot = db
            .get_verification_snapshot_record(&launch.attempt.id)
            .unwrap()
            .unwrap();
        assert_eq!(snapshot.payload_count, 1);
        assert_eq!(snapshot.canonical["payloads"][0]["sha256"], sha);
    }

    #[test]
    fn verification_waits_for_the_bound_root_across_otlp_batches() {
        let db = Db::open_in_memory().unwrap();
        let failure_id = ready_failure(&db);
        let launch = db
            .arm_fix_verification_record(
                ArmFixVerificationInput {
                    failure_id,
                    expected_failure_version: 1,
                },
                actor(),
            )
            .unwrap();
        let trace_id = "11111111111111111111111111111111";
        let root_span_id = "1111111111111111";
        db.bind_verification_record(bind_request(&launch, trace_id, root_span_id), actor())
            .unwrap();
        let complete = verification_export(&launch.attempt.id, trace_id, root_span_id, false);
        let mut child_batch = complete.clone();
        child_batch.resource_spans[0].scope_spans[0].spans =
            vec![complete.resource_spans[0].scope_spans[0].spans[1].clone()];
        db.ingest_export(&child_batch).unwrap();
        let blobs = test_blob_store("split-batch");
        assert_eq!(
            db.finalize_ready_verification_attempts_record(&blobs, actor())
                .unwrap(),
            0
        );
        assert_eq!(
            db.get_verification_attempt_record(&launch.attempt.id)
                .unwrap()
                .unwrap()
                .status,
            VerificationAttemptStatus::Bound
        );

        let mut root_batch = complete.clone();
        root_batch.resource_spans[0].scope_spans[0].spans =
            vec![complete.resource_spans[0].scope_spans[0].spans[0].clone()];
        db.ingest_export(&root_batch).unwrap();
        assert_eq!(
            db.finalize_ready_verification_attempts_record(&blobs, actor())
                .unwrap(),
            1
        );
        let first = db
            .get_verification_snapshot_record(&launch.attempt.id)
            .unwrap()
            .unwrap();
        assert_eq!(first.span_count, 2);

        db.ingest_export(&root_batch).unwrap();
        assert_eq!(
            db.finalize_ready_verification_attempts_record(&blobs, actor())
                .unwrap(),
            0
        );
        let second = db
            .get_verification_snapshot_record(&launch.attempt.id)
            .unwrap()
            .unwrap();
        assert_eq!(second.id, first.id);
        assert_eq!(second.digest_sha256, first.digest_sha256);
    }

    #[test]
    fn current_human_pass_atomically_fixes_and_is_semantically_idempotent() {
        let db = Db::open_in_memory().unwrap();
        let (failure_id, attempt) = awaiting_human_verdict(&db, "human-pass");
        let input = SubmitHumanVerdictInput {
            attempt_id: attempt.id.clone(),
            expected_attempt_version: attempt.version,
            verdict: OutcomeResultValue::Passed,
            notes: Some("The original workflow now returns a useful result.".into()),
        };
        let completion = db
            .submit_human_verdict_record(input.clone(), actor())
            .unwrap();
        assert_eq!(completion.compatibility, VerificationCompatibility::Current);
        assert_eq!(completion.attempt.status, VerificationAttemptStatus::Passed);
        assert_eq!(completion.outcome_result.result, OutcomeResultValue::Passed);
        assert_eq!(completion.failure.status, FailureStatus::Fixed);
        let proof = completion.fixed_proof.clone().unwrap();
        assert_eq!(proof.failure_version, completion.failure.version);
        assert_eq!(
            completion.outcome_result.evidence["verificationSnapshot"]["digestSha256"],
            db.get_verification_snapshot_record(&attempt.id)
                .unwrap()
                .unwrap()
                .digest_sha256
        );
        assert_eq!(
            read_outcome_contract_state(&db.conn.lock().unwrap(), &failure_id).unwrap(),
            OutcomeContractState::Passed
        );
        db.conn
            .lock()
            .unwrap()
            .execute(
                r#"
                INSERT INTO failure_trace_links (
                  id, failure_id, role, trace_id, replay_session_id, created_at
                ) VALUES ('trace_link_human_pass', ?1, 'source', 'source-trace', NULL, ?2)
                "#,
                params![failure_id.as_str(), "2026-07-26T00:00:00.000Z"],
            )
            .unwrap();
        let listed = db
            .list_failure_summaries(ListFailuresInput {
                statuses: vec!["fixed".into()],
                owner_label: OwnerLabelFilter::Any,
                limit: Some(10),
                after: None,
            })
            .unwrap();
        assert_eq!(
            listed.items[0].failure.outcome_contract_state,
            OutcomeContractState::Passed
        );

        let retry = db.submit_human_verdict_record(input, actor()).unwrap();
        assert_eq!(retry.outcome_result.id, completion.outcome_result.id);
        assert_eq!(retry.fixed_proof, completion.fixed_proof);
        let changed = db
            .submit_human_verdict_record(
                SubmitHumanVerdictInput {
                    attempt_id: attempt.id.clone(),
                    expected_attempt_version: attempt.version,
                    verdict: OutcomeResultValue::Failed,
                    notes: Some("A different verdict".into()),
                },
                actor(),
            )
            .unwrap_err();
        assert_eq!(changed.code, FailureErrorCode::VerificationConflict);

        let activity: Vec<String> = db
            .conn
            .lock()
            .unwrap()
            .prepare(
                r#"
                SELECT event_kind FROM failure_activity
                WHERE failure_id = ?1
                  AND event_kind IN (
                    'outcome_result_recorded', 'verification_passed', 'failure_fixed'
                  )
                ORDER BY sequence
                "#,
            )
            .unwrap()
            .query_map(params![failure_id.as_str()], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            activity,
            vec![
                "outcome_result_recorded",
                "verification_passed",
                "failure_fixed"
            ]
        );
        assert!(db
            .conn
            .lock()
            .unwrap()
            .execute(
                "UPDATE failure_outcome_results SET result = 'failed' WHERE id = ?1",
                params![completion.outcome_result.id.as_str()],
            )
            .is_err());
        assert!(db
            .conn
            .lock()
            .unwrap()
            .execute(
                "UPDATE failure_fixed_proofs SET failure_version = 99 WHERE id = ?1",
                params![proof.id.as_str()],
            )
            .is_err());
    }

    #[test]
    fn rejected_human_verdicts_leave_attempt_result_and_failure_unchanged() {
        let mismatch_db = Db::open_in_memory().unwrap();
        let (_, mismatch_attempt) = awaiting_verdict_for_contract(
            &mismatch_db,
            "human-validator-mismatch",
            OutcomeContractType::DeterministicTest,
            json!({
                "testRef": "tests/test_destination.py::test_result",
                "instructions": "Run the project-owned test"
            }),
        );
        let mismatch = mismatch_db
            .submit_human_verdict_record(
                SubmitHumanVerdictInput {
                    attempt_id: mismatch_attempt.id.clone(),
                    expected_attempt_version: mismatch_attempt.version,
                    verdict: OutcomeResultValue::Passed,
                    notes: None,
                },
                actor(),
            )
            .unwrap_err();
        assert_eq!(mismatch.code, FailureErrorCode::ValidatorMismatch);
        assert_eq!(
            mismatch_db
                .get_verification_attempt_record(&mismatch_attempt.id)
                .unwrap()
                .unwrap(),
            mismatch_attempt
        );
        assert!(mismatch_db
            .get_outcome_result_record(&mismatch_attempt.id)
            .unwrap()
            .is_none());

        let wrong_status_db = Db::open_in_memory().unwrap();
        let failure_id = ready_failure(&wrong_status_db);
        let armed = wrong_status_db
            .arm_fix_verification_record(
                ArmFixVerificationInput {
                    failure_id: failure_id.clone(),
                    expected_failure_version: 1,
                },
                actor(),
            )
            .unwrap()
            .attempt;
        let wrong_status = wrong_status_db
            .submit_human_verdict_record(
                SubmitHumanVerdictInput {
                    attempt_id: armed.id.clone(),
                    expected_attempt_version: armed.version,
                    verdict: OutcomeResultValue::Passed,
                    notes: None,
                },
                actor(),
            )
            .unwrap_err();
        assert_eq!(wrong_status.code, FailureErrorCode::VerificationConflict);
        assert_eq!(
            wrong_status_db
                .get_verification_attempt_record(&armed.id)
                .unwrap()
                .unwrap(),
            armed
        );
        assert!(wrong_status_db
            .get_outcome_result_record(&armed.id)
            .unwrap()
            .is_none());
        let status: String = wrong_status_db
            .conn
            .lock()
            .unwrap()
            .query_row(
                "SELECT status FROM failures WHERE id = ?1",
                params![failure_id.as_str()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(status, FailureStatus::Investigating.as_str());
    }

    #[test]
    fn deterministic_external_pass_uses_the_shared_fixed_transaction_and_is_idempotent() {
        let db = Db::open_in_memory().unwrap();
        let (_, attempt) = awaiting_verdict_for_contract(
            &db,
            "deterministic-pass",
            OutcomeContractType::DeterministicTest,
            json!({
                "testRef": "tests/test_destination.py::test_result",
                "instructions": "Run the project-owned suite"
            }),
        );
        let input = SubmitExternalValidatorResultInput {
            attempt_id: attempt.id.clone(),
            expected_attempt_version: attempt.version,
            submission: ExternalValidatorSubmission::DeterministicTest {
                result: OutcomeResultValue::Passed,
                test_ref: "tests/test_destination.py::test_result".into(),
                summary: "The original project test passed.".into(),
                assertion_ref: Some("junit:test_destination.test_result".into()),
                exit_code: Some(0),
                provenance: external_provenance("pytest"),
            },
        };
        let completion = db
            .submit_external_validator_result_record(input.clone(), actor())
            .unwrap();
        assert_eq!(completion.failure.status, FailureStatus::Fixed);
        assert!(completion.fixed_proof.is_some());
        assert_eq!(
            completion.outcome_result.validator_kind,
            OutcomeContractType::DeterministicTest
        );
        assert_eq!(
            completion.outcome_result.validator["schema"],
            "debrix.deterministic-test-validator.v1"
        );
        assert_eq!(
            completion.outcome_result.evidence["provenance"]["producer"],
            "pytest"
        );
        let retry = db
            .submit_external_validator_result_record(input, actor())
            .unwrap();
        assert_eq!(retry.outcome_result.id, completion.outcome_result.id);

        let conflict = db
            .submit_external_validator_result_record(
                SubmitExternalValidatorResultInput {
                    attempt_id: attempt.id,
                    expected_attempt_version: attempt.version,
                    submission: ExternalValidatorSubmission::DeterministicTest {
                        result: OutcomeResultValue::Failed,
                        test_ref: "tests/test_destination.py::test_result".into(),
                        summary: "A changed second submission.".into(),
                        assertion_ref: None,
                        exit_code: Some(1),
                        provenance: external_provenance("pytest"),
                    },
                },
                actor(),
            )
            .unwrap_err();
        assert_eq!(conflict.code, FailureErrorCode::VerificationConflict);
    }

    #[test]
    fn external_mismatch_and_invalid_incomplete_judge_leave_no_partial_outcome() {
        let deterministic_db = Db::open_in_memory().unwrap();
        let (_, deterministic_attempt) = awaiting_verdict_for_contract(
            &deterministic_db,
            "deterministic-mismatch",
            OutcomeContractType::DeterministicTest,
            json!({"testRef":"tests/test_expected.py","instructions":null}),
        );
        let mismatch = deterministic_db
            .submit_external_validator_result_record(
                SubmitExternalValidatorResultInput {
                    attempt_id: deterministic_attempt.id.clone(),
                    expected_attempt_version: deterministic_attempt.version,
                    submission: ExternalValidatorSubmission::DeterministicTest {
                        result: OutcomeResultValue::Passed,
                        test_ref: "tests/test_other.py".into(),
                        summary: "A different test passed.".into(),
                        assertion_ref: None,
                        exit_code: Some(0),
                        provenance: external_provenance("pytest"),
                    },
                },
                actor(),
            )
            .unwrap_err();
        assert_eq!(mismatch.code, FailureErrorCode::ValidatorMismatch);
        assert_eq!(
            deterministic_db
                .get_verification_attempt_record(&deterministic_attempt.id)
                .unwrap()
                .unwrap(),
            deterministic_attempt
        );
        assert!(deterministic_db
            .get_outcome_result_record(&deterministic_attempt.id)
            .unwrap()
            .is_none());

        let judge_db = Db::open_in_memory().unwrap();
        let (_, judge_attempt) = awaiting_verdict_for_contract(
            &judge_db,
            "judge-invalid-incomplete",
            OutcomeContractType::ProbabilisticJudge,
            json!({
                "model":"provider/model",
                "rubric":"Score usefulness",
                "threshold":0.8,
                "samples":3
            }),
        );
        let invalid = judge_db
            .submit_external_validator_result_record(
                SubmitExternalValidatorResultInput {
                    attempt_id: judge_attempt.id.clone(),
                    expected_attempt_version: judge_attempt.version,
                    submission: ExternalValidatorSubmission::ProbabilisticJudge {
                        model: "provider/model".into(),
                        scores: vec![0.9, 0.8, 0.7],
                        inconclusive_reason: Some("Claimed incomplete despite all samples.".into()),
                        provenance: external_provenance("judge-harness"),
                    },
                },
                actor(),
            )
            .unwrap_err();
        assert_eq!(invalid.code, FailureErrorCode::ValidationError);
        assert_eq!(
            judge_db
                .get_verification_attempt_record(&judge_attempt.id)
                .unwrap()
                .unwrap(),
            judge_attempt
        );
        assert!(judge_db
            .get_outcome_result_record(&judge_attempt.id)
            .unwrap()
            .is_none());
    }

    #[test]
    fn stale_external_pass_is_durable_but_cannot_create_fixed_proof() {
        let db = Db::open_in_memory().unwrap();
        let (failure_id, attempt) = awaiting_verdict_for_contract(
            &db,
            "deterministic-stale",
            OutcomeContractType::DeterministicTest,
            json!({"testRef":"tests/test_expected.py","instructions":null}),
        );
        db.put_outcome_contract_record(
            PutOutcomeContractInput {
                failure_id,
                expected_version: Some(1),
                intended_behavior: "A revised behavior is current".into(),
                contract_type: OutcomeContractType::DeterministicTest,
                definition_version: 1,
                definition: json!({
                    "testRef":"tests/test_revised.py",
                    "instructions":null
                }),
                provenance: json!({"source":"desktop"}),
            },
            actor(),
        )
        .unwrap();
        let completion = db
            .submit_external_validator_result_record(
                SubmitExternalValidatorResultInput {
                    attempt_id: attempt.id,
                    expected_attempt_version: attempt.version,
                    submission: ExternalValidatorSubmission::DeterministicTest {
                        result: OutcomeResultValue::Passed,
                        test_ref: "tests/test_expected.py".into(),
                        summary: "The pinned original test passed.".into(),
                        assertion_ref: None,
                        exit_code: Some(0),
                        provenance: external_provenance("pytest"),
                    },
                },
                actor(),
            )
            .unwrap();
        assert_eq!(
            completion.compatibility,
            VerificationCompatibility::StaleContract
        );
        assert_eq!(completion.failure.status, FailureStatus::Investigating);
        assert!(completion.fixed_proof.is_none());
    }

    #[test]
    fn state_external_failed_and_inconclusive_preserve_failure_lifecycle() {
        for (label, result) in [
            ("state-failed", OutcomeResultValue::Failed),
            ("state-inconclusive", OutcomeResultValue::Inconclusive),
        ] {
            let db = Db::open_in_memory().unwrap();
            let (_, attempt) = awaiting_verdict_for_contract(
                &db,
                label,
                OutcomeContractType::StatePredicate,
                json!({
                    "stateRef": "orders/latest",
                    "expression": "status == 'confirmed'",
                    "instructions": "Evaluate in the project-owned state adapter"
                }),
            );
            let completion = db
                .submit_external_validator_result_record(
                    SubmitExternalValidatorResultInput {
                        attempt_id: attempt.id,
                        expected_attempt_version: attempt.version,
                        submission: ExternalValidatorSubmission::StatePredicate {
                            result,
                            state_ref: "orders/latest".into(),
                            assertion_ref: "state-run://orders/latest".into(),
                            summary: "The external state adapter recorded its assertion.".into(),
                            provenance: external_provenance("project-state-adapter"),
                        },
                    },
                    actor(),
                )
                .unwrap();
            assert_eq!(completion.outcome_result.result, result);
            assert_eq!(completion.failure.status, FailureStatus::Investigating);
            assert!(completion.fixed_proof.is_none());
            assert_eq!(
                completion.outcome_result.validator["executionOwner"],
                "coding_agent"
            );
        }
    }

    #[test]
    fn probabilistic_result_is_derived_from_pinned_scores_and_threshold() {
        let db = Db::open_in_memory().unwrap();
        let (_, attempt) = awaiting_verdict_for_contract(
            &db,
            "judge-pass",
            OutcomeContractType::ProbabilisticJudge,
            json!({
                "model": "provider/model",
                "rubric": "Score usefulness",
                "threshold": 0.8,
                "samples": 3
            }),
        );
        let completion = db
            .submit_external_validator_result_record(
                SubmitExternalValidatorResultInput {
                    attempt_id: attempt.id,
                    expected_attempt_version: attempt.version,
                    submission: ExternalValidatorSubmission::ProbabilisticJudge {
                        model: "provider/model".into(),
                        scores: vec![0.7, 0.8, 0.9],
                        inconclusive_reason: None,
                        provenance: external_provenance("judge-harness"),
                    },
                },
                actor(),
            )
            .unwrap();
        assert_eq!(completion.outcome_result.result, OutcomeResultValue::Passed);
        assert_eq!(completion.outcome_result.validator["probabilistic"], true);
        assert_eq!(completion.outcome_result.evidence["mean"], 0.8);
        assert!(completion.fixed_proof.is_some());

        let incomplete_db = Db::open_in_memory().unwrap();
        let (_, incomplete_attempt) = awaiting_verdict_for_contract(
            &incomplete_db,
            "judge-inconclusive",
            OutcomeContractType::ProbabilisticJudge,
            json!({
                "model": "provider/model",
                "rubric": "Score usefulness",
                "threshold": 0.8,
                "samples": 3
            }),
        );
        let incomplete = incomplete_db
            .submit_external_validator_result_record(
                SubmitExternalValidatorResultInput {
                    attempt_id: incomplete_attempt.id,
                    expected_attempt_version: incomplete_attempt.version,
                    submission: ExternalValidatorSubmission::ProbabilisticJudge {
                        model: "provider/model".into(),
                        scores: vec![0.9, 0.8],
                        inconclusive_reason: Some("The third provider call timed out.".into()),
                        provenance: external_provenance("judge-harness"),
                    },
                },
                actor(),
            )
            .unwrap();
        assert_eq!(
            incomplete.outcome_result.result,
            OutcomeResultValue::Inconclusive
        );
        assert!(incomplete.fixed_proof.is_none());
        assert_eq!(incomplete.outcome_result.evidence["mean"], Value::Null);
    }

    fn trace_predicate_snapshot(attributes: Vec<(&str, &str)>) -> VerificationSnapshot {
        VerificationSnapshot {
            id: VerificationSnapshotId::generate(),
            failure_id: FailureId::generate(),
            attempt_id: VerificationAttemptId::generate(),
            source_trace_id: "11111111111111111111111111111111".into(),
            schema_version: 1,
            captured_at: "2026-07-26T00:00:00.000Z".into(),
            canonical: json!({
                "spans": [{
                    "spanId": "1111111111111111",
                    "attributes": attributes
                        .into_iter()
                        .map(|(key, value)| json!({"key":key,"value":value}))
                        .collect::<Vec<_>>()
                }]
            }),
            digest_sha256: "a".repeat(64),
            span_count: 1,
            payload_count: 0,
        }
    }

    fn predicate(operator: &str, expected: Option<Value>) -> TracePredicateDefinition {
        TracePredicateDefinition {
            subject: "trace".into(),
            selector: crate::verification::TracePredicateSelector {
                attribute: "app.value".into(),
            },
            operator: operator.into(),
            expected,
        }
    }

    #[test]
    fn closed_trace_predicate_operators_are_typed_deterministic_and_bounded() {
        let cases = [
            (
                vec![("app.value", "2")],
                predicate("gte", Some(json!(2))),
                OutcomeResultValue::Passed,
            ),
            (
                vec![("app.value", "false")],
                predicate("eq", Some(json!(false))),
                OutcomeResultValue::Passed,
            ),
            (
                vec![("app.value", "destination result")],
                predicate("contains", Some(json!("result"))),
                OutcomeResultValue::Passed,
            ),
            (
                vec![("other", "value")],
                predicate("not_exists", None),
                OutcomeResultValue::Passed,
            ),
            (
                vec![("app.value", "one"), ("app.value", "two")],
                predicate("ne", Some(json!("three"))),
                OutcomeResultValue::Passed,
            ),
            (
                vec![("app.value", "2"), ("app.value", "not-a-number")],
                predicate("gte", Some(json!(1))),
                OutcomeResultValue::Inconclusive,
            ),
        ];
        for (attributes, definition, expected) in cases {
            let snapshot = trace_predicate_snapshot(attributes);
            let evaluated = evaluate_trace_predicate_definition(&snapshot, &definition).unwrap();
            assert_eq!(evaluated.result, expected);
        }

        let many = (0..25).map(|_| ("app.value", "same")).collect::<Vec<_>>();
        let evaluated = evaluate_trace_predicate_definition(
            &trace_predicate_snapshot(many),
            &predicate("eq", Some(json!("same"))),
        )
        .unwrap();
        assert_eq!(evaluated.selected.len(), 25);
    }

    #[test]
    fn trace_predicate_evaluation_completes_the_same_atomic_fixed_path() {
        let db = Db::open_in_memory().unwrap();
        let attributes = (0..25)
            .map(|_| otlp_attribute("app.count", OtlpValue::IntValue(2)))
            .collect();
        let (_, attempt) = awaiting_verdict_for_contract_with_attributes(
            &db,
            "trace-predicate-pass",
            OutcomeContractType::TracePredicate,
            json!({
                "subject": "trace",
                "selector": {"attribute": "app.count"},
                "operator": "gte",
                "expected": 2
            }),
            attributes,
        );
        let input = EvaluateTracePredicateInput {
            attempt_id: attempt.id,
            expected_attempt_version: attempt.version,
        };
        let completion = db
            .evaluate_trace_predicate_record(input.clone(), actor())
            .unwrap();
        assert_eq!(completion.outcome_result.result, OutcomeResultValue::Passed);
        assert_eq!(completion.failure.status, FailureStatus::Fixed);
        assert_eq!(
            completion.outcome_result.evidence["selectedCount"],
            Value::from(25)
        );
        assert_eq!(
            completion.outcome_result.evidence["selectedSample"]
                .as_array()
                .unwrap()
                .len(),
            20
        );
        assert_eq!(
            completion.outcome_result.evidence["sampleTruncated"],
            Value::Bool(true)
        );
        assert_eq!(
            completion.outcome_result.validator["schema"],
            "debrix.trace-predicate-validator.v1"
        );
        let retry = db.evaluate_trace_predicate_record(input, actor()).unwrap();
        assert_eq!(retry.outcome_result.id, completion.outcome_result.id);
    }

    #[test]
    fn corrupt_trace_snapshot_digest_fails_closed_without_writes() {
        let db = Db::open_in_memory().unwrap();
        let (_, attempt) = awaiting_verdict_for_contract_with_attributes(
            &db,
            "trace-corrupt-digest",
            OutcomeContractType::TracePredicate,
            json!({
                "subject":"trace",
                "selector":{"attribute":"app.count"},
                "operator":"gte",
                "expected":2
            }),
            vec![otlp_attribute("app.count", OtlpValue::IntValue(2))],
        );
        {
            let conn = db.conn.lock().unwrap();
            conn.execute_batch("DROP TRIGGER failure_verification_snapshots_no_update;")
                .unwrap();
            conn.execute(
                "UPDATE failure_verification_snapshots SET digest_sha256 = ?1 WHERE attempt_id = ?2",
                params!["b".repeat(64), attempt.id.as_str()],
            )
            .unwrap();
        }
        let error = db
            .evaluate_trace_predicate_record(
                EvaluateTracePredicateInput {
                    attempt_id: attempt.id.clone(),
                    expected_attempt_version: attempt.version,
                },
                actor(),
            )
            .unwrap_err();
        assert_eq!(error.code, FailureErrorCode::EvidenceCorrupt);
        assert_eq!(
            db.get_verification_attempt_record(&attempt.id)
                .unwrap()
                .unwrap(),
            attempt
        );
        assert!(db.get_outcome_result_record(&attempt.id).unwrap().is_none());
    }

    #[test]
    fn regression_generation_revision_and_archive_are_immutable_and_idempotent() {
        let db = Db::open_in_memory().unwrap();
        let fixed = fixed_human_source(&db, "regression-lifecycle");
        let input = GenerateRegressionInput {
            source_attempt_id: fixed.attempt.id.clone(),
            recipe: regression_recipe("Destination regression"),
        };
        let generated = db
            .generate_regression_record(input.clone(), actor())
            .unwrap();
        assert_eq!(generated.regression.current_recipe_revision, 1);
        assert_eq!(generated.regression.status, RegressionStatus::Active);
        assert_eq!(
            generated.regression.source_outcome_result_id,
            fixed.outcome_result.id
        );
        assert_eq!(
            generated.regression.verification_snapshot_id,
            db.get_verification_snapshot_record(&fixed.attempt.id)
                .unwrap()
                .unwrap()
                .id
        );
        let retry = db.generate_regression_record(input, actor()).unwrap();
        assert_eq!(retry.regression.id, generated.regression.id);
        let changed_generate = db
            .generate_regression_record(
                GenerateRegressionInput {
                    source_attempt_id: fixed.attempt.id,
                    recipe: regression_recipe("Changed initial recipe"),
                },
                actor(),
            )
            .unwrap_err();
        assert_eq!(
            changed_generate.code,
            FailureErrorCode::VerificationConflict
        );

        let revised = db
            .revise_regression_recipe_record(
                ReviseRegressionRecipeInput {
                    regression_id: generated.regression.id.clone(),
                    expected_version: generated.regression.version,
                    recipe: regression_recipe("Destination regression r2"),
                },
                actor(),
            )
            .unwrap();
        assert_eq!(revised.regression.current_recipe_revision, 2);
        assert_eq!(revised.regression.recipes.len(), 2);
        assert_eq!(revised.recurrence_state, RegressionRecurrenceState::NotRun);
        let stale_revision = db
            .revise_regression_recipe_record(
                ReviseRegressionRecipeInput {
                    regression_id: revised.regression.id.clone(),
                    expected_version: generated.regression.version,
                    recipe: regression_recipe("Conflicting recipe revision"),
                },
                actor(),
            )
            .unwrap_err();
        assert_eq!(stale_revision.code, FailureErrorCode::VersionConflict);
        let stale_archive = db
            .archive_regression_record(
                ArchiveRegressionInput {
                    regression_id: revised.regression.id.clone(),
                    expected_version: generated.regression.version,
                },
                actor(),
            )
            .unwrap_err();
        assert_eq!(stale_archive.code, FailureErrorCode::VersionConflict);
        let noop = db
            .revise_regression_recipe_record(
                ReviseRegressionRecipeInput {
                    regression_id: revised.regression.id.clone(),
                    expected_version: 1,
                    recipe: regression_recipe("Destination regression r2"),
                },
                actor(),
            )
            .unwrap();
        assert_eq!(noop.regression.version, revised.regression.version);
        assert_eq!(noop.regression.recipes.len(), 2);

        let archived = db
            .archive_regression_record(
                ArchiveRegressionInput {
                    regression_id: revised.regression.id.clone(),
                    expected_version: revised.regression.version,
                },
                actor(),
            )
            .unwrap();
        assert_eq!(archived.regression.status, RegressionStatus::Archived);
        let archive_retry = db
            .archive_regression_record(
                ArchiveRegressionInput {
                    regression_id: revised.regression.id.clone(),
                    expected_version: revised.regression.version,
                },
                actor(),
            )
            .unwrap();
        assert_eq!(
            archive_retry.regression.version,
            archived.regression.version
        );
        let rerun_error = db
            .start_regression_rerun_record(
                StartRegressionRerunInput {
                    regression_id: revised.regression.id,
                    expected_version: archived.regression.version,
                },
                actor(),
            )
            .unwrap_err();
        assert_eq!(rerun_error.code, FailureErrorCode::InvalidTransition);
    }

    #[test]
    fn active_regression_rerun_blocks_mutations_and_derives_terminal_control_states() {
        let db = Db::open_in_memory().unwrap();
        let generated = generated_regression(&db, "regression-active-conflicts");
        let launch = db
            .start_regression_rerun_record(
                StartRegressionRerunInput {
                    regression_id: generated.regression.id.clone(),
                    expected_version: generated.regression.version,
                },
                actor(),
            )
            .unwrap();
        let activity_json: String = db
            .conn
            .lock()
            .unwrap()
            .query_row(
                r#"
                SELECT after_json FROM failure_activity
                WHERE subject_id = ?1 AND event_kind = 'verification_armed'
                "#,
                params![launch.launch.attempt.id.as_str()],
                |row| row.get(0),
            )
            .unwrap();
        assert!(!activity_json.contains(&launch.launch.run_token));
        assert!(!activity_json.contains("run_token_digest"));

        let revise_error = db
            .revise_regression_recipe_record(
                ReviseRegressionRecipeInput {
                    regression_id: generated.regression.id.clone(),
                    expected_version: generated.regression.version,
                    recipe: regression_recipe("Blocked while active"),
                },
                actor(),
            )
            .unwrap_err();
        assert_eq!(revise_error.code, FailureErrorCode::VerificationConflict);
        let archive_error = db
            .archive_regression_record(
                ArchiveRegressionInput {
                    regression_id: generated.regression.id.clone(),
                    expected_version: generated.regression.version,
                },
                actor(),
            )
            .unwrap_err();
        assert_eq!(archive_error.code, FailureErrorCode::VerificationConflict);
        let second_error = db
            .start_regression_rerun_record(
                StartRegressionRerunInput {
                    regression_id: generated.regression.id.clone(),
                    expected_version: generated.regression.version,
                },
                actor(),
            )
            .unwrap_err();
        assert_eq!(second_error.code, FailureErrorCode::VerificationConflict);

        let cancelled = db
            .cancel_verification_attempt_record(
                CancelVerificationAttemptInput {
                    attempt_id: launch.launch.attempt.id,
                    expected_version: launch.launch.attempt.version,
                    reason: Some("User cancelled the rerun".into()),
                },
                actor(),
            )
            .unwrap();
        assert_eq!(cancelled.status, VerificationAttemptStatus::Cancelled);
        assert_eq!(
            db.get_regression_record(&generated.regression.id)
                .unwrap()
                .unwrap()
                .recurrence_state,
            RegressionRecurrenceState::Cancelled
        );

        let expired = db
            .start_regression_rerun_record(
                StartRegressionRerunInput {
                    regression_id: generated.regression.id.clone(),
                    expected_version: generated.regression.version,
                },
                actor(),
            )
            .unwrap();
        db.conn
            .lock()
            .unwrap()
            .execute(
                r#"
                UPDATE failure_verification_attempts
                SET run_token_expires_at = '2020-01-01T00:00:00.000Z'
                WHERE id = ?1
                "#,
                params![expired.launch.attempt.id.as_str()],
            )
            .unwrap();
        let bind_error = db
            .bind_verification_record(
                bind_request(
                    &expired.launch,
                    "55555555555555555555555555555555",
                    "5555555555555555",
                ),
                actor(),
            )
            .unwrap_err();
        assert_eq!(bind_error.code, FailureErrorCode::VerificationControlLost);
        assert_eq!(
            db.get_regression_record(&generated.regression.id)
                .unwrap()
                .unwrap()
                .recurrence_state,
            RegressionRecurrenceState::ControlFailed
        );
    }

    #[test]
    fn regression_reruns_reuse_no_override_and_never_rewrite_fixed_proof() {
        let db = Db::open_in_memory().unwrap();
        let generated = generated_regression(&db, "regression-rerun");
        let source_proof = generated.source_fixed_proof.clone();
        let launch = db
            .start_regression_rerun_record(
                StartRegressionRerunInput {
                    regression_id: generated.regression.id.clone(),
                    expected_version: generated.regression.version,
                },
                actor(),
            )
            .unwrap();
        assert_eq!(
            launch.launch.attempt.purpose,
            VerificationPurpose::RegressionRerun
        );
        assert_eq!(
            launch.launch.attempt.regression_recipe_revision,
            Some(generated.regression.current_recipe_revision)
        );
        let trace_id = "33333333333333333333333333333333";
        let root_span_id = "3333333333333333";
        let receipt = db
            .bind_verification_record(
                bind_request(&launch.launch, trace_id, root_span_id),
                actor(),
            )
            .unwrap();
        assert_eq!(receipt.purpose, VerificationPurpose::RegressionRerun);
        db.ingest_export(&verification_export_for_purpose(
            &launch.launch.attempt.id,
            trace_id,
            root_span_id,
            false,
            VerificationPurpose::RegressionRerun,
        ))
        .unwrap();
        let blobs = test_blob_store("regression-rerun-pass");
        assert_eq!(
            db.finalize_ready_verification_attempts_record(&blobs, actor())
                .unwrap(),
            1
        );
        let awaiting = db
            .get_verification_attempt_record(&launch.launch.attempt.id)
            .unwrap()
            .unwrap();
        let passed = db
            .submit_human_verdict_record(
                SubmitHumanVerdictInput {
                    attempt_id: awaiting.id,
                    expected_attempt_version: awaiting.version,
                    verdict: OutcomeResultValue::Passed,
                    notes: Some("Regression remains green.".into()),
                },
                actor(),
            )
            .unwrap();
        assert!(passed.fixed_proof.is_none());
        assert_eq!(passed.failure.status, FailureStatus::Fixed);
        assert_eq!(
            passed.outcome_result.evidence["purpose"],
            "regression_rerun"
        );
        assert_eq!(
            passed.outcome_result.evidence["regression"]["recipeRevision"],
            generated.regression.current_recipe_revision
        );
        let after_pass = db
            .get_regression_record(&generated.regression.id)
            .unwrap()
            .unwrap();
        assert_eq!(
            after_pass.recurrence_state,
            RegressionRecurrenceState::Passed
        );

        let second = db
            .start_regression_rerun_record(
                StartRegressionRerunInput {
                    regression_id: generated.regression.id.clone(),
                    expected_version: generated.regression.version,
                },
                actor(),
            )
            .unwrap();
        let trace_id = "44444444444444444444444444444444";
        let root_span_id = "4444444444444444";
        db.bind_verification_record(
            bind_request(&second.launch, trace_id, root_span_id),
            actor(),
        )
        .unwrap();
        db.ingest_export(&verification_export_for_purpose(
            &second.launch.attempt.id,
            trace_id,
            root_span_id,
            false,
            VerificationPurpose::RegressionRerun,
        ))
        .unwrap();
        let blobs = test_blob_store("regression-rerun-fail");
        assert_eq!(
            db.finalize_ready_verification_attempts_record(&blobs, actor())
                .unwrap(),
            1
        );
        let awaiting = db
            .get_verification_attempt_record(&second.launch.attempt.id)
            .unwrap()
            .unwrap();
        let failed = db
            .submit_human_verdict_record(
                SubmitHumanVerdictInput {
                    attempt_id: awaiting.id,
                    expected_attempt_version: awaiting.version,
                    verdict: OutcomeResultValue::Failed,
                    notes: Some("The regression recurred.".into()),
                },
                actor(),
            )
            .unwrap();
        assert!(failed.fixed_proof.is_none());
        assert_eq!(failed.failure.status, FailureStatus::Fixed);
        let after_fail = db
            .get_regression_record(&generated.regression.id)
            .unwrap()
            .unwrap();
        assert_eq!(
            after_fail.recurrence_state,
            RegressionRecurrenceState::RecurrenceDetected
        );
        assert_eq!(after_fail.source_fixed_proof, source_proof);
        assert_eq!(
            read_outcome_contract_state(&db.conn.lock().unwrap(), &generated.regression.failure_id)
                .unwrap(),
            OutcomeContractState::Passed
        );
        let revised_after_failure = db
            .revise_regression_recipe_record(
                ReviseRegressionRecipeInput {
                    regression_id: generated.regression.id,
                    expected_version: generated.regression.version,
                    recipe: regression_recipe("Destination result regression r2"),
                },
                actor(),
            )
            .unwrap();
        assert_eq!(
            revised_after_failure.recurrence_state,
            RegressionRecurrenceState::FailedHistorical
        );
    }

    #[test]
    fn every_validator_type_finishes_a_regression_through_the_shared_kernel() {
        for contract_type in [
            OutcomeContractType::HumanVerdict,
            OutcomeContractType::DeterministicTest,
            OutcomeContractType::TracePredicate,
            OutcomeContractType::StatePredicate,
            OutcomeContractType::ProbabilisticJudge,
        ] {
            let db = Db::open_in_memory().unwrap();
            let label = format!("regression-validator-{}", contract_type.as_str());
            let fixed = fixed_source_for_validator(&db, &label, contract_type);
            let source_proof = fixed.fixed_proof.clone().unwrap();
            let generated = db
                .generate_regression_record(
                    GenerateRegressionInput {
                        source_attempt_id: fixed.attempt.id,
                        recipe: regression_recipe(&format!(
                            "{} regression",
                            contract_type.as_str()
                        )),
                    },
                    actor(),
                )
                .unwrap();
            let launch = db
                .start_regression_rerun_record(
                    StartRegressionRerunInput {
                        regression_id: generated.regression.id.clone(),
                        expected_version: generated.regression.version,
                    },
                    actor(),
                )
                .unwrap();
            let trace_id = "33333333333333333333333333333333";
            let root_span_id = "3333333333333333";
            db.bind_verification_record(
                bind_request(&launch.launch, trace_id, root_span_id),
                actor(),
            )
            .unwrap();
            let mut export = verification_export_for_purpose(
                &launch.launch.attempt.id,
                trace_id,
                root_span_id,
                false,
                VerificationPurpose::RegressionRerun,
            );
            if contract_type == OutcomeContractType::TracePredicate {
                export.resource_spans[0].scope_spans[0].spans[1]
                    .attributes
                    .push(otlp_attribute(
                        "app.regression_pass",
                        OtlpValue::BoolValue(true),
                    ));
            }
            db.ingest_export(&export).unwrap();
            let blobs = test_blob_store(&label);
            assert_eq!(
                db.finalize_ready_verification_attempts_record(&blobs, actor())
                    .unwrap(),
                1
            );
            let awaiting = db
                .get_verification_attempt_record(&launch.launch.attempt.id)
                .unwrap()
                .unwrap();
            let completed = complete_validator_as_pass(&db, awaiting, contract_type);
            assert_eq!(completed.outcome_result.validator_kind, contract_type);
            assert_eq!(
                completed.outcome_result.result,
                OutcomeResultValue::Passed,
                "{} rerun did not pass: {}",
                contract_type.as_str(),
                completed.outcome_result.evidence
            );
            assert_eq!(
                completed.outcome_result.evidence["purpose"],
                "regression_rerun"
            );
            assert!(completed.fixed_proof.is_none());
            assert_eq!(completed.failure.status, FailureStatus::Fixed);

            let detail = db
                .get_regression_record(&generated.regression.id)
                .unwrap()
                .unwrap();
            assert_eq!(detail.recurrence_state, RegressionRecurrenceState::Passed);
            assert_eq!(detail.source_fixed_proof, source_proof);
            assert_eq!(detail.history.len(), 1);
            assert_eq!(
                detail.history[0].attempt.regression_recipe_revision,
                Some(generated.regression.current_recipe_revision)
            );
        }
    }

    #[test]
    fn regression_recipe_and_history_survive_restart_trace_cleanup_and_aggregate_delete() {
        let path = std::env::temp_dir().join(format!(
            "debrix-fw35-restart-{}-{}.sqlite",
            std::process::id(),
            crate::failures::generate_prefixed_id("test")
        ));
        let _ = std::fs::remove_file(&path);
        let db = Db::open(&path).unwrap();
        let generated = generated_regression(&db, "regression-restart");
        let regression_id = generated.regression.id.clone();
        let failure_id = generated.regression.failure_id.clone();
        let source_trace_id = generated.source_outcome_result.evidence["trace"]["traceId"]
            .as_str()
            .unwrap()
            .to_owned();
        let launch = db
            .start_regression_rerun_record(
                StartRegressionRerunInput {
                    regression_id: regression_id.clone(),
                    expected_version: generated.regression.version,
                },
                actor(),
            )
            .unwrap();
        db.cancel_verification_attempt_record(
            CancelVerificationAttemptInput {
                attempt_id: launch.launch.attempt.id,
                expected_version: launch.launch.attempt.version,
                reason: Some("Persist cancellation history".into()),
            },
            actor(),
        )
        .unwrap();
        drop(db);

        let reopened = Db::open(&path).unwrap();
        let restored = reopened
            .get_regression_record(&regression_id)
            .unwrap()
            .unwrap();
        assert_eq!(restored.regression.recipes.len(), 1);
        assert_eq!(restored.history.len(), 1);
        assert_eq!(
            restored.recurrence_state,
            RegressionRecurrenceState::Cancelled
        );
        reopened.delete_trace(&source_trace_id).unwrap();
        assert_eq!(
            reopened
                .get_regression_record(&regression_id)
                .unwrap()
                .unwrap()
                .source_fixed_proof,
            restored.source_fixed_proof
        );

        let (failure_version, display_number): (i64, i64) = reopened
            .conn
            .lock()
            .unwrap()
            .query_row(
                "SELECT version, display_number FROM failures WHERE id = ?1",
                params![failure_id.as_str()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        reopened
            .delete_failure_aggregate(crate::failures::DeleteFailureInput {
                failure_id,
                expected_version: failure_version,
                confirm_display_number: display_number,
            })
            .unwrap();
        let counts: (i64, i64, i64) = reopened
            .conn
            .lock()
            .unwrap()
            .query_row(
                r#"
                SELECT
                  (SELECT COUNT(*) FROM failure_regressions),
                  (SELECT COUNT(*) FROM failure_regression_recipe_revisions),
                  (SELECT COUNT(*) FROM failure_verification_attempts)
                "#,
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(counts, (0, 0, 0));
        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn stale_pass_cannot_generate_a_regression() {
        let db = Db::open_in_memory().unwrap();
        let (failure_id, attempt) = awaiting_human_verdict(&db, "regression-stale-source");
        db.put_outcome_contract_record(
            contract_input(failure_id, Some(1), "A revised outcome contract is current"),
            actor(),
        )
        .unwrap();
        let stale = db
            .submit_human_verdict_record(
                SubmitHumanVerdictInput {
                    attempt_id: attempt.id.clone(),
                    expected_attempt_version: attempt.version,
                    verdict: OutcomeResultValue::Passed,
                    notes: None,
                },
                actor(),
            )
            .unwrap();
        assert!(stale.fixed_proof.is_none());
        let error = db
            .generate_regression_record(
                GenerateRegressionInput {
                    source_attempt_id: attempt.id,
                    recipe: regression_recipe("Ineligible source"),
                },
                actor(),
            )
            .unwrap_err();
        assert_eq!(error.code, FailureErrorCode::StaleVerification);
        let count: i64 = db
            .conn
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM failure_regressions", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn failed_inconclusive_and_rerun_attempts_cannot_generate_regressions() {
        for (label, verdict) in [
            ("regression-failed-source", OutcomeResultValue::Failed),
            (
                "regression-inconclusive-source",
                OutcomeResultValue::Inconclusive,
            ),
        ] {
            let db = Db::open_in_memory().unwrap();
            let (_, attempt) = awaiting_human_verdict(&db, label);
            let completed = db
                .submit_human_verdict_record(
                    SubmitHumanVerdictInput {
                        attempt_id: attempt.id,
                        expected_attempt_version: attempt.version,
                        verdict,
                        notes: None,
                    },
                    actor(),
                )
                .unwrap();
            let error = db
                .generate_regression_record(
                    GenerateRegressionInput {
                        source_attempt_id: completed.attempt.id,
                        recipe: regression_recipe("Ineligible result"),
                    },
                    actor(),
                )
                .unwrap_err();
            assert_eq!(error.code, FailureErrorCode::VerificationConflict);
        }

        let db = Db::open_in_memory().unwrap();
        let generated = generated_regression(&db, "regression-rerun-source");
        let launch = db
            .start_regression_rerun_record(
                StartRegressionRerunInput {
                    regression_id: generated.regression.id,
                    expected_version: generated.regression.version,
                },
                actor(),
            )
            .unwrap();
        let trace_id = "33333333333333333333333333333333";
        let root_span_id = "3333333333333333";
        db.bind_verification_record(
            bind_request(&launch.launch, trace_id, root_span_id),
            actor(),
        )
        .unwrap();
        db.ingest_export(&verification_export_for_purpose(
            &launch.launch.attempt.id,
            trace_id,
            root_span_id,
            false,
            VerificationPurpose::RegressionRerun,
        ))
        .unwrap();
        let blobs = test_blob_store("regression-rerun-source");
        db.finalize_ready_verification_attempts_record(&blobs, actor())
            .unwrap();
        let awaiting = db
            .get_verification_attempt_record(&launch.launch.attempt.id)
            .unwrap()
            .unwrap();
        let rerun = complete_validator_as_pass(&db, awaiting, OutcomeContractType::HumanVerdict);
        let error = db
            .generate_regression_record(
                GenerateRegressionInput {
                    source_attempt_id: rerun.attempt.id,
                    recipe: regression_recipe("Rerun is not a source"),
                },
                actor(),
            )
            .unwrap_err();
        assert_eq!(error.code, FailureErrorCode::VerificationConflict);
    }

    #[test]
    fn failed_and_inconclusive_human_results_never_change_failure_status() {
        for (label, verdict, expected_state) in [
            (
                "human-failed",
                OutcomeResultValue::Failed,
                OutcomeContractState::Failed,
            ),
            (
                "human-inconclusive",
                OutcomeResultValue::Inconclusive,
                OutcomeContractState::Inconclusive,
            ),
        ] {
            let db = Db::open_in_memory().unwrap();
            let (failure_id, attempt) = awaiting_human_verdict(&db, label);
            let completion = db
                .submit_human_verdict_record(
                    SubmitHumanVerdictInput {
                        attempt_id: attempt.id,
                        expected_attempt_version: attempt.version,
                        verdict,
                        notes: None,
                    },
                    actor(),
                )
                .unwrap();
            assert_eq!(completion.outcome_result.result, verdict);
            assert_eq!(completion.failure.status, FailureStatus::Investigating);
            assert!(completion.fixed_proof.is_none());
            assert_eq!(
                read_outcome_contract_state(&db.conn.lock().unwrap(), &failure_id).unwrap(),
                expected_state
            );
        }
    }

    #[test]
    fn every_stale_human_pass_is_durable_but_cannot_fix() {
        for (label, revise_contract, revise_change, expected) in [
            (
                "stale-contract",
                true,
                false,
                VerificationCompatibility::StaleContract,
            ),
            (
                "stale-change",
                false,
                true,
                VerificationCompatibility::StaleActualChange,
            ),
            (
                "stale-both",
                true,
                true,
                VerificationCompatibility::StaleContractAndActualChange,
            ),
        ] {
            let db = Db::open_in_memory().unwrap();
            let (failure_id, attempt) = awaiting_human_verdict(&db, label);
            if revise_contract {
                db.put_outcome_contract_record(
                    contract_input(
                        failure_id.clone(),
                        Some(1),
                        "The revised outcome is current",
                    ),
                    actor(),
                )
                .unwrap();
            }
            if revise_change {
                db.put_actual_change_record(
                    change_input(
                        failure_id.clone(),
                        Some(1),
                        "Apply a newer real schema change",
                    ),
                    actor(),
                )
                .unwrap();
            }
            let completion = db
                .submit_human_verdict_record(
                    SubmitHumanVerdictInput {
                        attempt_id: attempt.id,
                        expected_attempt_version: attempt.version,
                        verdict: OutcomeResultValue::Passed,
                        notes: Some("This verdict applies to the pinned revisions.".into()),
                    },
                    actor(),
                )
                .unwrap();
            assert_eq!(completion.compatibility, expected);
            assert_eq!(completion.attempt.status, VerificationAttemptStatus::Passed);
            assert!(completion.fixed_proof.is_none());
            assert_eq!(completion.failure.status, FailureStatus::Investigating);
            assert_eq!(
                read_outcome_contract_state(&db.conn.lock().unwrap(), &failure_id).unwrap(),
                OutcomeContractState::Defined
            );
        }
    }

    #[test]
    fn fixed_reopen_keeps_proof_and_records_a_dedicated_event() {
        let db = Db::open_in_memory().unwrap();
        let (failure_id, attempt) = awaiting_human_verdict(&db, "human-reopen");
        let fixed = db
            .submit_human_verdict_record(
                SubmitHumanVerdictInput {
                    attempt_id: attempt.id,
                    expected_attempt_version: attempt.version,
                    verdict: OutcomeResultValue::Passed,
                    notes: None,
                },
                actor(),
            )
            .unwrap();
        let proof = fixed.fixed_proof.unwrap();
        let reopened = db
            .update_failure_record(
                UpdateFailureInput {
                    failure_id: failure_id.clone(),
                    expected_version: fixed.failure.version,
                    patch: FailurePatch {
                        title: None,
                        status: Some("investigating".into()),
                        owner_label: None,
                    },
                },
                actor(),
            )
            .unwrap();
        assert_eq!(reopened.value.status, FailureStatus::Investigating);
        assert_eq!(reopened.activity.unwrap().event_kind, "failure_reopened");
        assert_eq!(
            db.get_latest_fixed_proof_record(&failure_id)
                .unwrap()
                .unwrap(),
            proof
        );
        assert_eq!(
            read_outcome_contract_state(&db.conn.lock().unwrap(), &failure_id).unwrap(),
            OutcomeContractState::Passed
        );
    }

    #[test]
    fn conflicting_concurrent_verdicts_have_one_atomic_winner() {
        use std::sync::{Arc, Barrier};
        use std::thread;

        let db = Arc::new(Db::open_in_memory().unwrap());
        let (_, attempt) = awaiting_human_verdict(&db, "human-race");
        let barrier = Arc::new(Barrier::new(3));
        let first_db = db.clone();
        let first_barrier = barrier.clone();
        let first_attempt = attempt.clone();
        let first = thread::spawn(move || {
            first_barrier.wait();
            first_db.submit_human_verdict_record(
                SubmitHumanVerdictInput {
                    attempt_id: first_attempt.id,
                    expected_attempt_version: first_attempt.version,
                    verdict: OutcomeResultValue::Passed,
                    notes: None,
                },
                actor(),
            )
        });
        let second_db = db.clone();
        let second_barrier = barrier.clone();
        let second = thread::spawn(move || {
            second_barrier.wait();
            second_db.submit_human_verdict_record(
                SubmitHumanVerdictInput {
                    attempt_id: attempt.id,
                    expected_attempt_version: attempt.version,
                    verdict: OutcomeResultValue::Failed,
                    notes: None,
                },
                actor(),
            )
        });
        barrier.wait();
        let results = [first.join().unwrap(), second.join().unwrap()];
        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
        assert_eq!(
            results
                .iter()
                .filter_map(|result| result.as_ref().err())
                .filter(|error| error.code == FailureErrorCode::VerificationConflict)
                .count(),
            1
        );
        let result_count: i64 = db
            .conn
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM failure_outcome_results", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(result_count, 1);
    }

    #[test]
    fn fixed_proof_failure_rolls_back_result_attempt_and_failure() {
        let db = Db::open_in_memory().unwrap();
        let (_, attempt) = awaiting_human_verdict(&db, "human-rollback");
        db.conn
            .lock()
            .unwrap()
            .execute_batch(
                r#"
                CREATE TRIGGER test_reject_fixed_proof
                BEFORE INSERT ON failure_fixed_proofs
                BEGIN SELECT RAISE(ABORT, 'reject fixed proof'); END;
                "#,
            )
            .unwrap();
        assert!(db
            .submit_human_verdict_record(
                SubmitHumanVerdictInput {
                    attempt_id: attempt.id.clone(),
                    expected_attempt_version: attempt.version,
                    verdict: OutcomeResultValue::Passed,
                    notes: None,
                },
                actor(),
            )
            .is_err());
        let unchanged = db
            .get_verification_attempt_record(&attempt.id)
            .unwrap()
            .unwrap();
        assert_eq!(unchanged.status, VerificationAttemptStatus::AwaitingResult);
        assert!(db.get_outcome_result_record(&attempt.id).unwrap().is_none());
        let status: String = db
            .conn
            .lock()
            .unwrap()
            .query_row(
                "SELECT status FROM failures WHERE id = ?1",
                params![unchanged.failure_id.as_str()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(status, "investigating");
    }

    #[test]
    fn result_and_fixed_proof_survive_restart_trace_cleanup_and_aggregate_delete() {
        let path = std::env::temp_dir().join(format!(
            "debrix-fw33-restart-{}-{}.sqlite",
            std::process::id(),
            crate::failures::generate_prefixed_id("test")
        ));
        let _ = std::fs::remove_file(&path);
        let db = Db::open(&path).unwrap();
        let (failure_id, attempt) = awaiting_human_verdict(&db, "human-restart");
        let trace_id = attempt.bound_trace_id.clone().unwrap();
        let completion = db
            .submit_human_verdict_record(
                SubmitHumanVerdictInput {
                    attempt_id: attempt.id.clone(),
                    expected_attempt_version: attempt.version,
                    verdict: OutcomeResultValue::Passed,
                    notes: Some("Restart-safe proof".into()),
                },
                actor(),
            )
            .unwrap();
        let result_id = completion.outcome_result.id.clone();
        let proof_id = completion.fixed_proof.as_ref().unwrap().id.clone();
        drop(db);

        let reopened = Db::open(&path).unwrap();
        let restored = reopened
            .get_verification_completion_record(&attempt.id)
            .unwrap()
            .unwrap();
        assert_eq!(restored.outcome_result.id, result_id);
        assert_eq!(restored.fixed_proof.as_ref().unwrap().id, proof_id);
        reopened.delete_trace(&trace_id).unwrap();
        assert!(reopened
            .get_verification_snapshot_record(&attempt.id)
            .unwrap()
            .is_some());
        assert_eq!(
            reopened
                .get_verification_completion_record(&attempt.id)
                .unwrap()
                .unwrap()
                .outcome_result
                .id,
            result_id
        );
        reopened
            .delete_failure_aggregate(crate::failures::DeleteFailureInput {
                failure_id,
                expected_version: restored.failure.version,
                confirm_display_number: restored.failure.display_number,
            })
            .unwrap();
        let counts: (i64, i64, i64, i64) = reopened
            .conn
            .lock()
            .unwrap()
            .query_row(
                r#"
                SELECT
                  (SELECT COUNT(*) FROM failure_verification_attempts),
                  (SELECT COUNT(*) FROM failure_verification_snapshots),
                  (SELECT COUNT(*) FROM failure_outcome_results),
                  (SELECT COUNT(*) FROM failure_fixed_proofs)
                "#,
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert_eq!(counts, (0, 0, 0, 0));
        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn override_marker_terminally_fails_without_a_snapshot() {
        let db = Db::open_in_memory().unwrap();
        let failure_id = ready_failure(&db);
        let launch = db
            .arm_fix_verification_record(
                ArmFixVerificationInput {
                    failure_id,
                    expected_failure_version: 1,
                },
                actor(),
            )
            .unwrap();
        let trace_id = "11111111111111111111111111111111";
        let root_span_id = "1111111111111111";
        db.bind_verification_record(bind_request(&launch, trace_id, root_span_id), actor())
            .unwrap();
        db.ingest_export(&verification_export(
            &launch.attempt.id,
            trace_id,
            root_span_id,
            true,
        ))
        .unwrap();
        let blobs = test_blob_store("override");
        assert_eq!(
            db.finalize_ready_verification_attempts_record(&blobs, actor())
                .unwrap(),
            0
        );
        let attempt = db
            .get_verification_attempt_record(&launch.attempt.id)
            .unwrap()
            .unwrap();
        assert_eq!(attempt.status, VerificationAttemptStatus::ControlFailed);
        assert_eq!(
            attempt.failure_code.as_deref(),
            Some("no_override_violation")
        );
        assert!(db
            .get_verification_snapshot_record(&launch.attempt.id)
            .unwrap()
            .is_none());
    }

    #[test]
    fn verification_and_controlled_branch_acquisition_exclude_each_other() {
        let db = Db::open_in_memory().unwrap();
        let failure_id = ready_failure(&db);
        let branch = db
            .create_branch_record(
                CreateBranchInput {
                    failure_id: failure_id.clone(),
                    parent_branch_id: None,
                    title: "Diagnostic branch".into(),
                    hypothesis: "The controlled boundary changes the suffix".into(),
                    change_summary: None,
                    constants: json!({}),
                    boundary_rules: vec![CreateBoundaryRuleInput {
                        role: BoundaryRole::Selected,
                        boundary_kind: BoundaryKind::Result,
                        operation_kind: OperationKind::Tool,
                        operation_name: "lookup".into(),
                        operation_server: None,
                        agent_scope: Some("planner".into()),
                        sequence_index: 0,
                        baseline_span_id: "1111111111111111".into(),
                        baseline_event_id: None,
                        recorded_value: json!({
                            "kind": "result",
                            "value": {"answer": 1}
                        }),
                        descriptor: json!({
                            "schemaVersion": 1,
                            "envelopeKind": "result",
                            "jsonKind": "object",
                            "allowKindChange": false
                        }),
                    }],
                },
                actor(),
            )
            .unwrap();
        let launch = db
            .arm_fix_verification_record(
                ArmFixVerificationInput {
                    failure_id: failure_id.clone(),
                    expected_failure_version: 1,
                },
                actor(),
            )
            .unwrap();
        assert_eq!(
            db.arm_branch_record(
                ArmBranchInput {
                    branch_id: branch.id.clone(),
                },
                actor(),
            )
            .unwrap_err()
            .code,
            crate::failures::FailureErrorCode::VerificationConflict
        );
        db.cancel_verification_attempt_record(
            CancelVerificationAttemptInput {
                attempt_id: launch.attempt.id,
                expected_version: launch.attempt.version,
                reason: Some("Switch to diagnostic control".into()),
            },
            actor(),
        )
        .unwrap();
        let branch_attempt = db
            .arm_branch_record(
                ArmBranchInput {
                    branch_id: branch.id,
                },
                actor(),
            )
            .unwrap();
        assert_eq!(
            db.arm_fix_verification_record(
                ArmFixVerificationInput {
                    failure_id,
                    expected_failure_version: 1,
                },
                actor(),
            )
            .unwrap_err()
            .code,
            crate::failures::FailureErrorCode::VerificationConflict
        );
        assert_eq!(
            db.read_branch_attempt(&branch_attempt.id)
                .unwrap()
                .unwrap()
                .status,
            crate::branches::BranchAttemptStatus::Armed
        );
    }
}
