//! Privacy-safe forensic audit contracts.
//!
//! Audit reports project immutable domain records. They deliberately contain
//! no evidence values, payload bodies, validator free text, paths, URLs,
//! commands, SQL, tokens, or account identity.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::failures::{EvidenceCompleteness, FailureId, MutationActor};

pub const FAILURE_AUDIT_SCHEMA: &str = "debrix.failure-audit.v1";
pub const FAILURE_AUDIT_SCHEMA_VERSION: i64 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AuditProvenance {
    Recorded,
    Edited,
    Live,
    NotApplicable,
}

impl AuditProvenance {
    pub fn from_stored(value: &str, subject_id: &str) -> Result<Self, String> {
        match value {
            "recorded" => Ok(Self::Recorded),
            "edited" => Ok(Self::Edited),
            "live" => Ok(Self::Live),
            _ => Err(format!("audit subject {subject_id} has unknown provenance")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AuditOutcome {
    Accepted,
    Rejected,
    Passed,
    Failed,
    Inconclusive,
    Cancelled,
    ControlFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AuditBoundaryKind {
    Input,
    Result,
    Error,
    Messages,
    ModelOutput,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AuditExportKind {
    FailureAudit,
    RecoveryDiagnostics,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AuditExportDisposition {
    Accepted,
    Rejected,
}

impl AuditExportKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::FailureAudit => "failure_audit",
            Self::RecoveryDiagnostics => "recovery_diagnostics",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditValidatorSummary {
    pub validator_kind: String,
    pub execution_owner: Option<String>,
    pub producer_digest: Option<String>,
    pub run_id_digest: Option<String>,
    pub artifact_ref_digest: Option<String>,
    pub model_digest: Option<String>,
    pub sample_count: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailureAuditFact {
    pub sequence: i64,
    pub event_kind: String,
    pub subject_type: String,
    pub subject_id: String,
    pub provenance: Option<AuditProvenance>,
    pub outcome: Option<AuditOutcome>,
    pub boundary_kind: Option<AuditBoundaryKind>,
    pub decision_kind: Option<String>,
    pub payload_digest: Option<String>,
    pub revision: Option<i64>,
    pub no_override_verified: Option<bool>,
    pub validator: Option<AuditValidatorSummary>,
    pub actor: MutationActor,
    pub occurred_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailureAuditSubject {
    pub failure_id: FailureId,
    pub failure_status: String,
    pub failure_version: i64,
    pub evidence_digest: String,
    pub evidence_completeness: EvidenceCompleteness,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditExportReceipt {
    pub id: String,
    pub export_kind: AuditExportKind,
    pub subject_type: String,
    pub subject_id: Option<String>,
    pub schema_version: i64,
    pub disposition: AuditExportDisposition,
    pub report_digest: Option<String>,
    pub failure_code: Option<String>,
    pub actor: MutationActor,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailureAuditReport {
    pub schema: String,
    pub schema_version: i64,
    pub generated_at: String,
    pub subject: FailureAuditSubject,
    pub facts: Vec<FailureAuditFact>,
    pub prior_exports: Vec<AuditExportReceipt>,
}

impl FailureAuditReport {
    pub fn canonical_bytes(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec(self).map_err(|_| "could not serialize audit report".to_string())
    }

    pub fn digest(&self) -> Result<String, String> {
        Ok(hex::encode(Sha256::digest(self.canonical_bytes()?)))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailureAuditExport {
    pub report: FailureAuditReport,
    pub receipt: AuditExportReceipt,
}

pub fn digest_reference(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::failures::{ActorKind, EvidenceCompleteness, FailureId};

    #[test]
    fn canonical_report_digest_is_deterministic_and_contains_no_report_body_expansion() {
        let report = FailureAuditReport {
            schema: FAILURE_AUDIT_SCHEMA.to_string(),
            schema_version: FAILURE_AUDIT_SCHEMA_VERSION,
            generated_at: "2026-07-30T00:00:00.000Z".into(),
            subject: FailureAuditSubject {
                failure_id: FailureId::parse("failure_01k1evmdddehwbdsj8x1vpc2jt".to_string())
                    .unwrap(),
                failure_status: "investigating".into(),
                failure_version: 1,
                evidence_digest: "a".repeat(64),
                evidence_completeness: EvidenceCompleteness::Complete,
            },
            facts: vec![],
            prior_exports: vec![],
        };
        assert_eq!(report.digest().unwrap(), report.digest().unwrap());
        let raw = String::from_utf8(report.canonical_bytes().unwrap()).unwrap();
        assert!(raw.contains(FAILURE_AUDIT_SCHEMA));
        for forbidden in [
            "private prompt",
            "person@example.com",
            "secret-token",
            "/Users/private",
            "https://private.example",
        ] {
            assert!(!raw.contains(forbidden));
        }
        let actor = MutationActor {
            kind: ActorKind::DesktopUser,
            label: "Desktop user".into(),
        };
        assert_eq!(actor.label, "Desktop user");
    }
}
