use chrono::{SecondsFormat, Utc};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde_json::Value;

use crate::audit::{
    digest_reference, AuditBoundaryKind, AuditExportDisposition, AuditExportKind,
    AuditExportReceipt, AuditOutcome, AuditProvenance, AuditValidatorSummary, FailureAuditExport,
    FailureAuditFact, FailureAuditReport, FailureAuditSubject, FAILURE_AUDIT_SCHEMA,
    FAILURE_AUDIT_SCHEMA_VERSION,
};
use crate::failures::{
    ActorKind, EvidenceCompleteness, FailureId, FailureServiceError, MutationActor,
};

use super::Db;

pub(super) const MIGRATION_V17: &str = r#"
CREATE TABLE local_export_audit (
  id TEXT PRIMARY KEY CHECK (
    length(id) = 39
    AND substr(id, 1, 13) = 'audit_export_'
    AND substr(id, 14)
      NOT GLOB '*[^0123456789abcdefghjkmnpqrstvwxyz]*'
  ),
  export_kind TEXT NOT NULL CHECK (
    export_kind IN ('failure_audit', 'recovery_diagnostics')
  ),
  subject_type TEXT NOT NULL CHECK (
    subject_type IN ('failure', 'desktop_gate')
  ),
  subject_id TEXT,
  schema_version INTEGER NOT NULL CHECK (schema_version = 1),
  disposition TEXT NOT NULL CHECK (
    disposition IN ('accepted', 'rejected')
  ),
  report_digest TEXT CHECK (
    report_digest IS NULL OR (
      length(report_digest) = 64
      AND report_digest NOT GLOB '*[^0123456789abcdef]*'
    )
  ),
  failure_code TEXT CHECK (
    failure_code IS NULL OR (
      length(failure_code) BETWEEN 1 AND 64
      AND failure_code NOT GLOB '*[^A-Z_]*'
    )
  ),
  actor_kind TEXT NOT NULL CHECK (
    actor_kind IN ('desktop_user', 'ide_agent', 'system')
  ),
  actor_label TEXT NOT NULL CHECK (
    length(trim(actor_label)) BETWEEN 1 AND 200
  ),
  created_at TEXT NOT NULL,
  CHECK (
    (subject_type = 'failure' AND subject_id IS NOT NULL)
    OR (subject_type = 'desktop_gate' AND subject_id IS NULL)
  ),
  CHECK (
    (disposition = 'accepted' AND report_digest IS NOT NULL AND failure_code IS NULL)
    OR
    (disposition = 'rejected' AND report_digest IS NULL AND failure_code IS NOT NULL)
  )
);

CREATE INDEX idx_local_export_audit_subject
  ON local_export_audit(subject_type, subject_id, created_at, id);

CREATE TRIGGER local_export_audit_no_update
BEFORE UPDATE ON local_export_audit
BEGIN SELECT RAISE(ABORT, 'append-only local export audit'); END;

CREATE TRIGGER local_export_audit_no_delete
BEFORE DELETE ON local_export_audit
WHEN debrix_failure_aggregate_delete_authorized() != 1
BEGIN SELECT RAISE(ABORT, 'append-only local export audit'); END;
"#;

fn now_rfc3339_millis() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn db_error(operation: &'static str) -> impl FnOnce(rusqlite::Error) -> FailureServiceError {
    move |_| FailureServiceError::internal(operation, false)
}

fn stored_actor(
    kind: String,
    _label: String,
    subject_id: &str,
) -> Result<MutationActor, FailureServiceError> {
    let (kind, label) = match kind.as_str() {
        "desktop_user" => (ActorKind::DesktopUser, "Desktop user"),
        "ide_agent" => (ActorKind::IdeAgent, "IDE agent"),
        "system" => (ActorKind::System, "Debrix"),
        _ => {
            return Err(FailureServiceError::evidence_corrupt(
                "audit_actor",
                subject_id,
                "stored actor kind is invalid",
            ))
        }
    };
    MutationActor {
        kind,
        label: label.to_string(),
    }
    .validate()
}

fn significant_event(kind: &str) -> bool {
    kind.starts_with("branch_")
        || kind.starts_with("verification_")
        || kind.starts_with("regression_")
        || matches!(
            kind,
            "outcome_contract_created"
                | "outcome_contract_revised"
                | "actual_change_created"
                | "actual_change_revised"
                | "outcome_result_recorded"
                | "failure_fixed"
                | "failure_reopened"
        )
}

fn outcome_for(kind: &str, after: Option<&Value>) -> Option<AuditOutcome> {
    match kind {
        "branch_occurrence_decided"
        | "branch_occurrence_delivered"
        | "branch_attempt_completed"
        | "verification_armed"
        | "verification_bound"
        | "verification_evidence_ready"
        | "regression_created"
        | "regression_revised"
        | "regression_rerun_started"
        | "failure_reopened" => Some(AuditOutcome::Accepted),
        "branch_occurrence_cancelled"
        | "branch_attempt_cancelled"
        | "verification_cancelled"
        | "regression_archived" => Some(AuditOutcome::Cancelled),
        "branch_occurrence_control_failed" | "verification_control_failed" => {
            Some(AuditOutcome::ControlFailed)
        }
        "branch_attempt_failed" | "verification_failed" => Some(AuditOutcome::Failed),
        "verification_passed" | "failure_fixed" => Some(AuditOutcome::Passed),
        "verification_inconclusive" => Some(AuditOutcome::Inconclusive),
        "outcome_result_recorded" => match after
            .and_then(|value| value.get("result"))
            .and_then(Value::as_str)
        {
            Some("passed") => Some(AuditOutcome::Passed),
            Some("failed") => Some(AuditOutcome::Failed),
            Some("inconclusive") => Some(AuditOutcome::Inconclusive),
            _ => None,
        },
        _ => None,
    }
}

fn closed_decision_kind(
    event_kind: &str,
    after: Option<&Value>,
    subject_id: &str,
) -> Result<Option<String>, FailureServiceError> {
    if !matches!(
        event_kind,
        "branch_occurrence_decided" | "branch_occurrence_cancelled"
    ) {
        return Ok(None);
    }
    let Some(value) = after
        .and_then(|value| value.get("kind"))
        .and_then(Value::as_str)
    else {
        return Ok(None);
    };
    if matches!(value, "return" | "invoke" | "cancel") {
        return Ok(Some(value.to_string()));
    }
    Err(FailureServiceError::evidence_corrupt(
        "audit_decision",
        subject_id,
        "stored decision kind is invalid",
    ))
}

struct DecisionAudit {
    boundary_kind: AuditBoundaryKind,
    decision_kind: String,
    provenance: Option<AuditProvenance>,
    payload_digest: String,
}

fn branch_decision_audit(
    conn: &Connection,
    decision_id: &str,
) -> Result<DecisionAudit, FailureServiceError> {
    let stored = conn
        .query_row(
            r#"
            SELECT rule.boundary_kind, decision.kind, decision.provenance,
                   decision.payload_digest
            FROM branch_decisions decision
            JOIN branch_occurrences occurrence
              ON occurrence.id = decision.occurrence_id
            JOIN branch_boundary_rules rule
              ON rule.id = occurrence.boundary_rule_id
            WHERE decision.id = ?1
            "#,
            params![decision_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, String>(3)?,
                ))
            },
        )
        .optional()
        .map_err(db_error("read_audit_branch_decision"))?
        .ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "audit_decision",
                decision_id,
                "the immutable branch decision is missing",
            )
        })?;
    let boundary_kind = match stored.0.as_str() {
        "input" => AuditBoundaryKind::Input,
        "result" => AuditBoundaryKind::Result,
        "error" => AuditBoundaryKind::Error,
        "messages" => AuditBoundaryKind::Messages,
        "model_output" => AuditBoundaryKind::ModelOutput,
        _ => {
            return Err(FailureServiceError::evidence_corrupt(
                "audit_decision",
                decision_id,
                "stored boundary kind is invalid",
            ))
        }
    };
    if !matches!(stored.1.as_str(), "return" | "invoke" | "cancel") {
        return Err(FailureServiceError::evidence_corrupt(
            "audit_decision",
            decision_id,
            "stored decision kind is invalid",
        ));
    }
    let provenance = stored
        .2
        .as_deref()
        .map(|value| AuditProvenance::from_stored(value, decision_id))
        .transpose()
        .map_err(|_| {
            FailureServiceError::evidence_corrupt(
                "audit_decision",
                decision_id,
                "stored decision provenance is invalid",
            )
        })?;
    if stored.3.len() != 64
        || !stored
            .3
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
    {
        return Err(FailureServiceError::evidence_corrupt(
            "audit_decision",
            decision_id,
            "stored decision digest is invalid",
        ));
    }
    Ok(DecisionAudit {
        boundary_kind,
        decision_kind: stored.1,
        provenance,
        payload_digest: stored.3,
    })
}

fn closed_digest(
    after: Option<&Value>,
    subject_id: &str,
) -> Result<Option<String>, FailureServiceError> {
    let digest = after
        .and_then(|value| {
            value
                .get("payloadDigest")
                .or_else(|| value.get("digestSha256"))
        })
        .and_then(Value::as_str);
    let Some(digest) = digest else {
        return Ok(None);
    };
    if digest.len() == 64
        && digest
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
    {
        return Ok(Some(digest.to_string()));
    }
    Err(FailureServiceError::evidence_corrupt(
        "audit_digest",
        subject_id,
        "stored digest is invalid",
    ))
}

fn validator_summary(
    after: Option<&Value>,
    subject_id: &str,
) -> Result<Option<AuditValidatorSummary>, FailureServiceError> {
    let Some(after) = after else {
        return Ok(None);
    };
    let Some(kind) = after.get("validatorKind").and_then(Value::as_str) else {
        return Ok(None);
    };
    if !matches!(
        kind,
        "deterministic_test"
            | "trace_predicate"
            | "state_predicate"
            | "human_verdict"
            | "probabilistic_judge"
    ) {
        return Err(FailureServiceError::evidence_corrupt(
            "audit_validator",
            subject_id,
            "stored validator kind is invalid",
        ));
    }
    let validator = after.get("validator").and_then(Value::as_object);
    let execution_owner = validator
        .and_then(|value| value.get("executionOwner"))
        .and_then(Value::as_str);
    if execution_owner.is_some_and(|value| {
        !matches!(
            value,
            "user" | "coding_agent" | "engineer" | "debrix" | "desktop_user" | "ide_agent"
        )
    }) {
        return Err(FailureServiceError::evidence_corrupt(
            "audit_validator",
            subject_id,
            "stored validator owner is invalid",
        ));
    }
    let execution_owner = execution_owner.map(str::to_string);
    let digest_field = |field: &str| {
        validator
            .and_then(|value| value.get(field))
            .and_then(Value::as_str)
            .map(digest_reference)
    };
    let model_digest = validator
        .and_then(|value| value.get("model"))
        .and_then(Value::as_str)
        .map(digest_reference);
    let sample_count = validator
        .and_then(|value| value.get("scores"))
        .and_then(Value::as_array)
        .map(Vec::len);
    Ok(Some(AuditValidatorSummary {
        validator_kind: kind.to_string(),
        execution_owner,
        producer_digest: digest_field("producer"),
        run_id_digest: digest_field("runId"),
        artifact_ref_digest: digest_field("artifactRef"),
        model_digest,
        sample_count,
    }))
}

fn no_override_verified(
    event_kind: &str,
    after: Option<&Value>,
    subject_id: &str,
) -> Result<Option<bool>, FailureServiceError> {
    if event_kind != "verification_evidence_ready" {
        return Ok(None);
    }
    match after
        .and_then(|value| value.pointer("/noOverrideAudit/matchingVerificationProvenance"))
        .and_then(Value::as_bool)
    {
        Some(true) => Ok(Some(true)),
        _ => Err(FailureServiceError::evidence_corrupt(
            "audit_no_override",
            subject_id,
            "the immutable no-override proof is missing or invalid",
        )),
    }
}

fn read_export_receipts(
    conn: &Connection,
    subject_id: Option<&str>,
) -> Result<Vec<AuditExportReceipt>, FailureServiceError> {
    let mut statement = conn
        .prepare(
            r#"
            SELECT id, export_kind, subject_type, subject_id, schema_version,
                   disposition, report_digest, failure_code,
                   actor_kind, actor_label, created_at
            FROM local_export_audit
            WHERE (?1 IS NULL AND subject_type = 'desktop_gate')
               OR (?1 IS NOT NULL AND subject_type = 'failure' AND subject_id = ?1)
            ORDER BY created_at, id
            "#,
        )
        .map_err(db_error("prepare_audit_exports"))?;
    let rows = statement
        .query_map(params![subject_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, Option<String>>(7)?,
                row.get::<_, String>(8)?,
                row.get::<_, String>(9)?,
                row.get::<_, String>(10)?,
            ))
        })
        .map_err(db_error("read_audit_exports"))?;
    rows.map(|row| {
        let (
            id,
            export_kind,
            subject_type,
            subject_id,
            schema_version,
            disposition,
            report_digest,
            failure_code,
            actor_kind,
            actor_label,
            created_at,
        ) = row.map_err(db_error("decode_audit_export"))?;
        let export_kind = match export_kind.as_str() {
            "failure_audit" => AuditExportKind::FailureAudit,
            "recovery_diagnostics" => AuditExportKind::RecoveryDiagnostics,
            _ => {
                return Err(FailureServiceError::evidence_corrupt(
                    "audit_export",
                    &id,
                    "stored export kind is invalid",
                ))
            }
        };
        let disposition = match disposition.as_str() {
            "accepted" => AuditExportDisposition::Accepted,
            "rejected" => AuditExportDisposition::Rejected,
            _ => {
                return Err(FailureServiceError::evidence_corrupt(
                    "audit_export",
                    &id,
                    "stored export disposition is invalid",
                ))
            }
        };
        Ok(AuditExportReceipt {
            id: id.clone(),
            export_kind,
            subject_type,
            subject_id,
            schema_version,
            disposition,
            report_digest,
            failure_code,
            actor: stored_actor(actor_kind, actor_label, &id)?,
            created_at,
        })
    })
    .collect()
}

fn read_failure_audit_report(
    conn: &Connection,
    failure_id: &FailureId,
    generated_at: String,
) -> Result<FailureAuditReport, FailureServiceError> {
    let subject = conn
        .query_row(
            r#"
            SELECT failure.status, failure.version, snapshot.digest_sha256,
                   snapshot.completeness
            FROM failures failure
            JOIN failure_evidence_snapshots snapshot
              ON snapshot.failure_id = failure.id
            WHERE failure.id = ?1
            "#,
            params![failure_id.as_str()],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            },
        )
        .optional()
        .map_err(db_error("read_audit_failure"))?
        .ok_or_else(|| FailureServiceError::failure_not_found(failure_id, None))?;
    let completeness = EvidenceCompleteness::from_stored(&subject.3)?;
    let subject = FailureAuditSubject {
        failure_id: failure_id.clone(),
        failure_status: subject.0,
        failure_version: subject.1,
        evidence_digest: subject.2,
        evidence_completeness: completeness,
    };

    let mut statement = conn
        .prepare(
            r#"
            SELECT sequence, event_kind, subject_type, subject_id, after_json,
                   actor_kind, actor_label, occurred_at
            FROM failure_activity
            WHERE failure_id = ?1
            ORDER BY sequence
            "#,
        )
        .map_err(db_error("prepare_failure_audit_facts"))?;
    let rows = statement
        .query_map(params![failure_id.as_str()], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, String>(7)?,
            ))
        })
        .map_err(db_error("read_failure_audit_facts"))?;
    let mut facts = Vec::new();
    for row in rows {
        let (
            sequence,
            event_kind,
            subject_type,
            subject_id,
            after_json,
            actor_kind,
            actor_label,
            occurred_at,
        ) = row.map_err(db_error("decode_failure_audit_fact"))?;
        if !significant_event(&event_kind) {
            continue;
        }
        let after = after_json
            .map(|value| {
                serde_json::from_str::<Value>(&value).map_err(|_| {
                    FailureServiceError::evidence_corrupt(
                        "audit_activity",
                        &subject_id,
                        "stored activity JSON is invalid",
                    )
                })
            })
            .transpose()?;
        let decision = if matches!(
            event_kind.as_str(),
            "branch_occurrence_decided" | "branch_occurrence_cancelled"
        ) {
            Some(branch_decision_audit(conn, &subject_id)?)
        } else {
            None
        };
        let provenance = if let Some(decision) = decision.as_ref() {
            decision.provenance.or(Some(AuditProvenance::NotApplicable))
        } else if event_kind == "branch_attempt_running_live" {
            Some(AuditProvenance::Live)
        } else {
            after
                .as_ref()
                .and_then(|value| value.get("provenance"))
                .and_then(Value::as_str)
                .map(|value| {
                    AuditProvenance::from_stored(value, &subject_id).map_err(|_| {
                        FailureServiceError::evidence_corrupt(
                            "audit_provenance",
                            &subject_id,
                            "stored provenance is invalid",
                        )
                    })
                })
                .transpose()?
        };
        facts.push(FailureAuditFact {
            sequence,
            event_kind: event_kind.clone(),
            subject_type,
            subject_id: subject_id.clone(),
            provenance,
            outcome: outcome_for(&event_kind, after.as_ref()),
            boundary_kind: decision.as_ref().map(|value| value.boundary_kind),
            decision_kind: match decision.as_ref() {
                Some(value) => Some(value.decision_kind.clone()),
                None => closed_decision_kind(&event_kind, after.as_ref(), &subject_id)?,
            },
            payload_digest: match decision.as_ref() {
                Some(value) => Some(value.payload_digest.clone()),
                None => closed_digest(after.as_ref(), &subject_id)?,
            },
            revision: after
                .as_ref()
                .and_then(|value| value.get("revision").or_else(|| value.get("version")))
                .and_then(Value::as_i64)
                .filter(|value| *value >= 1),
            no_override_verified: no_override_verified(&event_kind, after.as_ref(), &subject_id)?,
            validator: validator_summary(after.as_ref(), &subject_id)?,
            actor: stored_actor(actor_kind, actor_label, &subject_id)?,
            occurred_at,
        });
    }

    Ok(FailureAuditReport {
        schema: FAILURE_AUDIT_SCHEMA.to_string(),
        schema_version: FAILURE_AUDIT_SCHEMA_VERSION,
        generated_at,
        subject,
        facts,
        prior_exports: read_export_receipts(conn, Some(failure_id.as_str()))?,
    })
}

struct ExportReceiptAppend<'a> {
    export_kind: AuditExportKind,
    subject_type: &'a str,
    subject_id: Option<&'a str>,
    disposition: AuditExportDisposition,
    report_digest: Option<&'a str>,
    failure_code: Option<&'a str>,
    actor: &'a MutationActor,
    created_at: &'a str,
}

fn append_export_receipt(
    conn: &Connection,
    entry: ExportReceiptAppend<'_>,
) -> Result<AuditExportReceipt, FailureServiceError> {
    let id = format!(
        "audit_export_{}",
        ulid::Ulid::new().to_string().to_ascii_lowercase()
    );
    conn.execute(
        r#"
        INSERT INTO local_export_audit (
          id, export_kind, subject_type, subject_id, schema_version,
          disposition, report_digest, failure_code,
          actor_kind, actor_label, created_at
        ) VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6, ?7, ?8, ?9, ?10)
        "#,
        params![
            id,
            entry.export_kind.as_str(),
            entry.subject_type,
            entry.subject_id,
            match entry.disposition {
                AuditExportDisposition::Accepted => "accepted",
                AuditExportDisposition::Rejected => "rejected",
            },
            entry.report_digest,
            entry.failure_code,
            entry.actor.kind.as_str(),
            entry.actor.label,
            entry.created_at,
        ],
    )
    .map_err(db_error("append_export_audit"))?;
    Ok(AuditExportReceipt {
        id,
        export_kind: entry.export_kind,
        subject_type: entry.subject_type.to_string(),
        subject_id: entry.subject_id.map(str::to_string),
        schema_version: FAILURE_AUDIT_SCHEMA_VERSION,
        disposition: entry.disposition,
        report_digest: entry.report_digest.map(str::to_string),
        failure_code: entry.failure_code.map(str::to_string),
        actor: entry.actor.clone(),
        created_at: entry.created_at.to_string(),
    })
}

impl Db {
    pub fn get_failure_audit_report(
        &self,
        failure_id: &FailureId,
    ) -> Result<FailureAuditReport, FailureServiceError> {
        let conn = self.conn.lock().expect("db lock");
        read_failure_audit_report(&conn, failure_id, now_rfc3339_millis())
    }

    pub fn export_failure_audit_report(
        &self,
        failure_id: &FailureId,
        actor: MutationActor,
    ) -> Result<FailureAuditExport, FailureServiceError> {
        let actor = actor.validate()?;
        let created_at = now_rfc3339_millis();
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error("begin_failure_audit_export"))?;
        let report = match read_failure_audit_report(&tx, failure_id, created_at.clone()) {
            Ok(report) => report,
            Err(error) => {
                let failure_code = serde_json::to_value(error.code)
                    .ok()
                    .and_then(|value| value.as_str().map(str::to_string))
                    .unwrap_or_else(|| "INTERNAL_ERROR".to_string());
                append_export_receipt(
                    &tx,
                    ExportReceiptAppend {
                        export_kind: AuditExportKind::FailureAudit,
                        subject_type: "failure",
                        subject_id: Some(failure_id.as_str()),
                        disposition: AuditExportDisposition::Rejected,
                        report_digest: None,
                        failure_code: Some(&failure_code),
                        actor: &actor,
                        created_at: &created_at,
                    },
                )?;
                tx.commit()
                    .map_err(db_error("commit_rejected_failure_audit_export"))?;
                return Err(error);
            }
        };
        let digest = report
            .digest()
            .map_err(|_| FailureServiceError::internal("digest_failure_audit", false))?;
        let receipt = append_export_receipt(
            &tx,
            ExportReceiptAppend {
                export_kind: AuditExportKind::FailureAudit,
                subject_type: "failure",
                subject_id: Some(failure_id.as_str()),
                disposition: AuditExportDisposition::Accepted,
                report_digest: Some(&digest),
                failure_code: None,
                actor: &actor,
                created_at: &created_at,
            },
        )?;
        tx.commit()
            .map_err(db_error("commit_failure_audit_export"))?;
        Ok(FailureAuditExport { report, receipt })
    }

    pub fn append_recovery_export_receipt(
        &self,
        report_digest: &str,
        actor: MutationActor,
    ) -> Result<AuditExportReceipt, FailureServiceError> {
        if report_digest.len() != 64
            || !report_digest
                .bytes()
                .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
        {
            return Err(FailureServiceError::validation(
                "reportDigest",
                "must be a lowercase SHA-256 digest",
            ));
        }
        let actor = actor.validate()?;
        let created_at = now_rfc3339_millis();
        let conn = self.conn.lock().expect("db lock");
        append_export_receipt(
            &conn,
            ExportReceiptAppend {
                export_kind: AuditExportKind::RecoveryDiagnostics,
                subject_type: "desktop_gate",
                subject_id: None,
                disposition: AuditExportDisposition::Accepted,
                report_digest: Some(report_digest),
                failure_code: None,
                actor: &actor,
                created_at: &created_at,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[test]
    fn recovery_export_receipts_are_append_only_and_contain_only_digest_metadata() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(
            db.conn
                .lock()
                .unwrap()
                .query_row(
                    "SELECT COUNT(*) FROM schema_migrations WHERE version = 17",
                    [],
                    |row| row.get::<_, i64>(0),
                )
                .unwrap(),
            1
        );
        let receipt = db
            .append_recovery_export_receipt(
                &"a".repeat(64),
                MutationActor {
                    kind: ActorKind::DesktopUser,
                    label: "Desktop user".into(),
                },
            )
            .unwrap();
        assert_eq!(receipt.export_kind, AuditExportKind::RecoveryDiagnostics);
        assert_eq!(receipt.disposition, AuditExportDisposition::Accepted);
        let conn = db.conn.lock().unwrap();
        assert!(conn
            .execute(
                "UPDATE local_export_audit SET report_digest = ?1 WHERE id = ?2",
                params!["b".repeat(64), receipt.id]
            )
            .is_err());
        assert!(conn
            .execute(
                "DELETE FROM local_export_audit WHERE id = ?1",
                params![receipt.id]
            )
            .is_err());
        drop(conn);
        db.delete_everything().unwrap();
        assert_eq!(
            db.conn
                .lock()
                .unwrap()
                .query_row("SELECT COUNT(*) FROM local_export_audit", [], |row| {
                    row.get::<_, i64>(0)
                })
                .unwrap(),
            0
        );
    }

    #[test]
    fn failure_audit_projects_only_closed_privacy_safe_facts() {
        let db = Db::open_in_memory().unwrap();
        let failure_id =
            FailureId::parse("failure_01k1evmdddehwbdsj8x1vpc2jt".to_string()).unwrap();
        let digest = "a".repeat(64);
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                r#"
                INSERT INTO failures (
                  id, title, status, owner_label, version,
                  created_at, updated_at, last_activity_at
                ) VALUES (?1, 'Safe title', 'investigating', NULL, 3, ?2, ?2, ?2)
                "#,
                params![failure_id.as_str(), "2026-07-30T00:00:00.000Z"],
            )
            .unwrap();
            conn.execute(
                r#"
                INSERT INTO failure_evidence_snapshots (
                  id, failure_id, source_trace_id, schema_version, captured_at,
                  completeness, partial_reasons_json, digest_sha256, span_count,
                  attribute_count, event_count, payload_count
                ) VALUES (
                  'snapshot_safe', ?1, 'trace_safe', 1, ?2,
                  'complete', '[]', ?3, 0, 0, 0, 0
                )
                "#,
                params![failure_id.as_str(), "2026-07-30T00:00:00.000Z", digest],
            )
            .unwrap();
            let after = serde_json::json!({
                "result": "inconclusive",
                "validatorKind": "probabilistic_judge",
                "validator": {
                    "model": "private prompt canary",
                    "producer": "person@example.com",
                    "runId": "/Users/private/project",
                    "artifactRef": "https://private.example/token"
                },
                "evidence": "secret-token",
                "payloadDigest": "b".repeat(64)
            });
            conn.execute(
                r#"
                INSERT INTO failure_activity (
                  id, failure_id, sequence, event_kind, subject_type, subject_id,
                  before_json, after_json, actor_kind, actor_label, occurred_at
                ) VALUES (
                  'activity_safe', ?1, 1, 'outcome_result_recorded',
                  'outcome_result', 'outcome_result_safe', NULL, ?2,
                  'system', 'person@example.com', ?3
                )
                "#,
                params![
                    failure_id.as_str(),
                    serde_json::to_string(&after).unwrap(),
                    "2026-07-30T00:01:00.000Z"
                ],
            )
            .unwrap();
        }

        let report = db.get_failure_audit_report(&failure_id).unwrap();
        assert_eq!(report.facts.len(), 1);
        assert_eq!(report.facts[0].outcome, Some(AuditOutcome::Inconclusive));
        assert_eq!(report.facts[0].actor.label, "Debrix");
        assert_eq!(
            report.facts[0]
                .validator
                .as_ref()
                .and_then(|validator| validator.model_digest.as_ref())
                .map(String::len),
            Some(64)
        );
        let raw = serde_json::to_string(&report).unwrap();
        for forbidden in [
            "private prompt canary",
            "person@example.com",
            "secret-token",
            "/Users/private",
            "https://private.example",
        ] {
            assert!(!raw.contains(forbidden));
        }

        let exported = db
            .export_failure_audit_report(
                &failure_id,
                MutationActor {
                    kind: ActorKind::DesktopUser,
                    label: "Desktop user".into(),
                },
            )
            .unwrap();
        assert_eq!(
            exported.receipt.report_digest.as_ref().map(String::len),
            Some(64)
        );
        assert_eq!(
            db.get_failure_audit_report(&failure_id)
                .unwrap()
                .prior_exports,
            vec![exported.receipt]
        );
    }

    #[test]
    fn rejected_failure_export_attempts_leave_a_bounded_receipt() {
        let db = Db::open_in_memory().unwrap();
        let failure_id =
            FailureId::parse("failure_01k1evmdddehwbdsj8x1vpc2jt".to_string()).unwrap();
        let error = db
            .export_failure_audit_report(
                &failure_id,
                MutationActor {
                    kind: ActorKind::DesktopUser,
                    label: "Desktop user".into(),
                },
            )
            .unwrap_err();
        assert_eq!(
            error.code,
            crate::failures::FailureErrorCode::FailureNotFound
        );
        let receipts =
            read_export_receipts(&db.conn.lock().unwrap(), Some(failure_id.as_str())).unwrap();
        assert_eq!(receipts.len(), 1);
        assert_eq!(receipts[0].disposition, AuditExportDisposition::Rejected);
        assert!(receipts[0].report_digest.is_none());
        assert_eq!(
            receipts[0].failure_code.as_deref(),
            Some("FAILURE_NOT_FOUND")
        );
    }

    #[test]
    fn every_validator_kind_has_bounded_audit_provenance() {
        for kind in [
            "deterministic_test",
            "trace_predicate",
            "state_predicate",
            "human_verdict",
            "probabilistic_judge",
        ] {
            let after = serde_json::json!({
                "validatorKind": kind,
                "validator": {
                    "executionOwner": "coding_agent",
                    "producer": "person@example.com",
                    "runId": "/private/run",
                    "artifactRef": "https://private.example/result",
                    "model": "private model name",
                    "scores": [0.8, 0.9]
                }
            });
            let summary = validator_summary(Some(&after), "outcome_safe")
                .unwrap()
                .unwrap();
            assert_eq!(summary.validator_kind, kind);
            assert_eq!(summary.execution_owner.as_deref(), Some("coding_agent"));
            assert_eq!(summary.producer_digest.as_ref().map(String::len), Some(64));
            assert_eq!(summary.run_id_digest.as_ref().map(String::len), Some(64));
            assert_eq!(
                summary.artifact_ref_digest.as_ref().map(String::len),
                Some(64)
            );
            assert_eq!(summary.model_digest.as_ref().map(String::len), Some(64));
            assert_eq!(summary.sample_count, Some(2));
            let raw = serde_json::to_string(&summary).unwrap();
            for forbidden in [
                "person@example.com",
                "/private/run",
                "https://private.example",
                "private model name",
            ] {
                assert!(!raw.contains(forbidden));
            }
        }
        assert!(validator_summary(
            Some(&serde_json::json!({"validatorKind": "future_validator"})),
            "outcome_safe",
        )
        .is_err());
    }
}
