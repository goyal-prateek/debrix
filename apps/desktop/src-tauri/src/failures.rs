//! Failure Workspace domain and transport contracts.

use std::fmt;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Value};
use ulid::Ulid;

pub const EVIDENCE_SCHEMA: &str = "debrix.failure-evidence.v1";
pub const EVIDENCE_SCHEMA_VERSION: i64 = 1;
pub const DEFAULT_FAILURE_PAYLOAD_CHUNK_BYTES: u64 = 256 * 1024;
pub const MIN_FAILURE_PAYLOAD_CHUNK_BYTES: u64 = 1024;
pub const MAX_FAILURE_PAYLOAD_CHUNK_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(transparent)]
pub struct FailureId(String);

impl FailureId {
    pub fn generate() -> Self {
        Self(format!(
            "failure_{}",
            Ulid::new().to_string().to_ascii_lowercase()
        ))
    }

    pub fn parse(value: impl Into<String>) -> Result<Self, FailureServiceError> {
        let value = value.into();
        let suffix = value.strip_prefix("failure_").unwrap_or("");
        let valid = value.len() == 34
            && suffix.len() == 26
            && suffix
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'h' | b'j' | b'k' | b'm' | b'n' | b'p'..=b't' | b'v'..=b'z'));
        if !valid {
            return Err(FailureServiceError::validation(
                "failureId",
                "must be failure_ followed by a lowercase Crockford ULID",
            ));
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for FailureId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for FailureId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::parse(value).map_err(serde::de::Error::custom)
    }
}

pub fn generate_prefixed_id(prefix: &str) -> String {
    format!("{prefix}_{}", Ulid::new().to_string().to_ascii_lowercase())
}

pub fn now_rfc3339_millis() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureStatus {
    Investigating,
    Paused,
    Dismissed,
    Fixed,
}

impl FailureStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Investigating => "investigating",
            Self::Paused => "paused",
            Self::Dismissed => "dismissed",
            Self::Fixed => "fixed",
        }
    }

    pub fn from_stored(value: &str) -> Result<Self, FailureServiceError> {
        match value {
            "investigating" => Ok(Self::Investigating),
            "paused" => Ok(Self::Paused),
            "dismissed" => Ok(Self::Dismissed),
            "fixed" => Ok(Self::Fixed),
            _ => Err(FailureServiceError::evidence_corrupt(
                "failure",
                value,
                "invalid stored lifecycle state",
            )),
        }
    }

    pub fn parse_write(value: &str, from: Self) -> Result<Self, FailureServiceError> {
        let to = match value.trim() {
            "investigating" => Self::Investigating,
            "paused" => Self::Paused,
            "dismissed" => Self::Dismissed,
            "fixed" | "verified" => {
                return Err(FailureServiceError::invalid_transition(
                    from.as_str(),
                    value.trim(),
                ))
            }
            _ => {
                return Err(FailureServiceError::validation(
                    "status",
                    "must be investigating, paused, or dismissed; Fixed is verification-owned",
                ))
            }
        };
        let allowed = matches!(
            (from, to),
            (
                Self::Investigating,
                Self::Investigating | Self::Paused | Self::Dismissed
            ) | (
                Self::Paused,
                Self::Investigating | Self::Paused | Self::Dismissed
            ) | (Self::Dismissed, Self::Dismissed | Self::Investigating)
                | (Self::Fixed, Self::Investigating)
        );
        if allowed {
            Ok(to)
        } else {
            Err(FailureServiceError::invalid_transition(
                from.as_str(),
                to.as_str(),
            ))
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorKind {
    DesktopUser,
    IdeAgent,
    System,
}

impl ActorKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DesktopUser => "desktop_user",
            Self::IdeAgent => "ide_agent",
            Self::System => "system",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MutationActor {
    pub kind: ActorKind,
    pub label: String,
}

impl MutationActor {
    pub fn validate(mut self) -> Result<Self, FailureServiceError> {
        self.label = normalize_required(&self.label, 200, "actor.label")?;
        Ok(self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceCompleteness {
    Complete,
    Partial,
}

impl EvidenceCompleteness {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::Partial => "partial",
        }
    }

    pub fn from_stored(value: &str) -> Result<Self, FailureServiceError> {
        match value {
            "complete" => Ok(Self::Complete),
            "partial" => Ok(Self::Partial),
            _ => Err(FailureServiceError::evidence_corrupt(
                "snapshot",
                value,
                "invalid completeness",
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TraceLinkRole {
    Source,
    Reproduction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutcomeContractState {
    NotDefined,
    Defined,
    Passed,
    Failed,
    Inconclusive,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    pub id: FailureId,
    pub display_number: i64,
    pub title: String,
    pub status: FailureStatus,
    pub owner_label: Option<String>,
    pub version: i64,
    pub created_at: String,
    pub updated_at: String,
    pub last_activity_at: String,
    pub outcome_contract_state: OutcomeContractState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailureSummary {
    #[serde(flatten)]
    pub failure: Failure,
    pub source_trace_id: String,
    pub evidence_completeness: EvidenceCompleteness,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidenceSnapshotSummary {
    pub id: String,
    pub source_trace_id: String,
    pub schema_version: i64,
    pub captured_at: String,
    pub completeness: EvidenceCompleteness,
    pub partial_reasons: Vec<String>,
    pub digest_sha256: String,
    pub span_count: i64,
    pub attribute_count: i64,
    pub event_count: i64,
    pub payload_count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidenceTrace {
    pub trace_id: String,
    pub service_name: Option<String>,
    pub agent_name: Option<String>,
    pub started_at_ns: Option<i64>,
    pub ended_at_ns: Option<i64>,
    pub reported_span_count: i64,
    pub has_otel_error: bool,
    pub manual_failed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidenceAttribute {
    pub ordinal: i64,
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidenceEvent {
    pub ordinal: i64,
    pub name: String,
    pub time_unix_nano: i64,
    pub attributes: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidenceSpan {
    pub span_id: String,
    pub parent_span_id: Option<String>,
    pub name: String,
    pub kind: i64,
    pub debrix_kind: Option<String>,
    pub status_code: i64,
    pub status_message: Option<String>,
    pub start_time_unix_nano: i64,
    pub end_time_unix_nano: i64,
    pub service_name: Option<String>,
    pub attributes: Vec<EvidenceAttribute>,
    pub events: Vec<EvidenceEvent>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidencePayloadPin {
    pub sha256: String,
    pub kind: Option<String>,
    pub service_name: Option<String>,
    pub agent_name: Option<String>,
    pub bytes: i64,
    pub original_bytes: Option<i64>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidenceSnapshot {
    pub summary: EvidenceSnapshotSummary,
    pub trace: EvidenceTrace,
    pub spans: Vec<EvidenceSpan>,
    pub payload_pins: Vec<EvidencePayloadPin>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailureTraceLink {
    pub id: String,
    pub failure_id: FailureId,
    pub role: TraceLinkRole,
    pub trace_id: String,
    pub replay_session_id: Option<String>,
    pub created_at: String,
}

macro_rules! artifact {
    ($name:ident, $field:ident) => {
        #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct $name {
            pub id: String,
            pub failure_id: FailureId,
            pub $field: String,
            pub version: i64,
            pub created_at: String,
            pub updated_at: String,
        }
    };
}

artifact!(FailureNote, body);
artifact!(FailureHypothesis, statement);
artifact!(FailureExperimentPlan, description);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityRevision {
    pub id: String,
    pub failure_id: FailureId,
    pub sequence: i64,
    pub event_kind: String,
    pub subject_type: String,
    pub subject_id: String,
    pub before: Option<Value>,
    pub after: Option<Value>,
    pub actor: MutationActor,
    pub occurred_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailureMutationResult<T> {
    pub value: T,
    pub activity: Option<ActivityRevision>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailureDetail {
    pub failure: Failure,
    pub snapshot: EvidenceSnapshot,
    pub trace_links: Vec<FailureTraceLink>,
    pub notes: Vec<FailureNote>,
    pub hypotheses: Vec<FailureHypothesis>,
    pub experiment_plans: Vec<FailureExperimentPlan>,
    pub reproductions: Vec<FailureReproductionAttempt>,
    pub activity: Vec<ActivityRevision>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReproductionStatus {
    Armed,
    Running,
    Completed,
    Cancelled,
    Failed,
}

impl ReproductionStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Armed => "armed",
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
        }
    }

    pub fn from_stored(value: &str, id: &str) -> Result<Self, FailureServiceError> {
        match value {
            "armed" => Ok(Self::Armed),
            "running" => Ok(Self::Running),
            "completed" => Ok(Self::Completed),
            "cancelled" => Ok(Self::Cancelled),
            "failed" => Ok(Self::Failed),
            _ => Err(FailureServiceError::evidence_corrupt(
                "reproduction",
                id,
                "stored lifecycle state is invalid",
            )),
        }
    }

    pub fn is_active(self) -> bool {
        matches!(self, Self::Armed | Self::Running)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReproductionStatusComparison {
    pub summary: Option<String>,
    pub source_status: Option<String>,
    pub result_status: Option<String>,
    pub source_error_summary: Option<String>,
    pub result_error_summary: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailureReproductionAttempt {
    pub replay_session_id: String,
    pub failure_id: FailureId,
    pub source_trace_id: String,
    pub source_snapshot_id: String,
    pub source_evidence_digest: String,
    pub mode: String,
    pub status: ReproductionStatus,
    pub consumed: usize,
    pub tape_len: usize,
    pub llm_pinned: usize,
    pub llm_total: usize,
    pub result_trace_id: Option<String>,
    pub result_trace_available: bool,
    pub result_was_available: bool,
    pub result_trace_started_at_ns: Option<i64>,
    pub created_at: String,
    pub started_at: Option<String>,
    pub updated_at: String,
    pub completed_at: Option<String>,
    pub failure_code: Option<String>,
    pub failure_message: Option<String>,
    pub status_comparison: Option<ReproductionStatusComparison>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailureReproductionPreviewEntry {
    pub kind: String,
    pub name: String,
    pub server: Option<String>,
    pub sequence_index: i64,
    pub span_id: Option<String>,
    pub preview: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailureReproductionPreview {
    pub failure_id: FailureId,
    pub source_snapshot_id: String,
    pub source_evidence_digest: String,
    pub mode: String,
    pub entries: Vec<FailureReproductionPreviewEntry>,
    pub llm_total: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewFailureReproductionInput {
    pub failure_id: FailureId,
    #[serde(default)]
    pub mode: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartFailureReproductionInput {
    pub failure_id: FailureId,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub llm_enabled_span_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CancelFailureReproductionInput {
    pub failure_id: FailureId,
    pub replay_session_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailurePayloadChunkInput {
    pub failure_id: FailureId,
    pub blob_ref: String,
    pub offset: Option<u64>,
    pub limit: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedFailurePayloadChunkInput {
    pub failure_id: FailureId,
    pub sha256: String,
    pub offset: u64,
    pub limit: u64,
}

impl FailurePayloadChunkInput {
    pub fn validate(self) -> Result<ValidatedFailurePayloadChunkInput, FailureServiceError> {
        let sha256 = self
            .blob_ref
            .strip_prefix("sha256:")
            .filter(|sha| {
                sha.len() == 64
                    && sha
                        .bytes()
                        .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
            })
            .ok_or_else(|| {
                FailureServiceError::validation(
                    "blobRef",
                    "must be sha256: followed by 64 lowercase hexadecimal characters",
                )
            })?
            .to_owned();
        let limit = self.limit.unwrap_or(DEFAULT_FAILURE_PAYLOAD_CHUNK_BYTES);
        if !(MIN_FAILURE_PAYLOAD_CHUNK_BYTES..=MAX_FAILURE_PAYLOAD_CHUNK_BYTES).contains(&limit) {
            return Err(FailureServiceError::validation(
                "limit",
                "must be between 1024 and 1048576 bytes",
            ));
        }
        Ok(ValidatedFailurePayloadChunkInput {
            failure_id: self.failure_id,
            sha256,
            offset: self.offset.unwrap_or(0),
            limit,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailurePayloadChunk {
    pub offset: u64,
    pub text: String,
    pub next_offset: u64,
    pub total_bytes: u64,
    pub done: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromoteTraceInput {
    pub trace_id: String,
    #[serde(default)]
    pub mark_failed_if_needed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromoteTraceResult {
    pub failure: Failure,
    pub snapshot: EvidenceSnapshotSummary,
    pub already_existed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FailurePatch {
    pub title: Option<String>,
    pub status: Option<String>,
    pub owner_label: Option<Option<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateFailureInput {
    pub failure_id: FailureId,
    pub expected_version: i64,
    pub patch: FailurePatch,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteFailureInput {
    pub failure_id: FailureId,
    pub expected_version: i64,
    pub confirm_display_number: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteArtifactInput {
    pub failure_id: FailureId,
    pub artifact_id: String,
    pub expected_version: i64,
}

macro_rules! create_artifact_input {
    ($name:ident, $field:ident) => {
        #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct $name {
            pub failure_id: FailureId,
            pub $field: String,
        }
    };
}

macro_rules! update_artifact_input {
    ($name:ident, $id_field:ident, $value_field:ident) => {
        #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct $name {
            pub failure_id: FailureId,
            pub $id_field: String,
            pub expected_version: i64,
            pub $value_field: String,
        }
    };
}

create_artifact_input!(CreateNoteInput, body);
create_artifact_input!(CreateHypothesisInput, statement);
create_artifact_input!(CreateExperimentPlanInput, description);
update_artifact_input!(UpdateNoteInput, note_id, body);
update_artifact_input!(UpdateHypothesisInput, hypothesis_id, statement);
update_artifact_input!(UpdateExperimentPlanInput, plan_id, description);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteResult {
    pub deleted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnerLabelFilter {
    Any,
    Unowned,
    Exact(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListFailuresInput {
    pub statuses: Vec<String>,
    pub owner_label: OwnerLabelFilter,
    pub limit: Option<i64>,
    pub after: Option<String>,
}

impl Default for ListFailuresInput {
    fn default() -> Self {
        Self {
            statuses: vec![],
            owner_label: OwnerLabelFilter::Any,
            limit: None,
            after: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListFailuresPage {
    pub items: Vec<FailureSummary>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FailureCursor {
    pub version: i64,
    pub last_activity_at: String,
    pub id: FailureId,
}

impl FailureCursor {
    pub fn encode(&self) -> Result<String, FailureServiceError> {
        serde_json::to_vec(self)
            .map(|bytes| URL_SAFE_NO_PAD.encode(bytes))
            .map_err(|_| FailureServiceError::internal("encode_cursor", false))
    }

    pub fn decode(raw: &str) -> Result<Self, FailureServiceError> {
        let bytes = URL_SAFE_NO_PAD.decode(raw).map_err(|_| {
            FailureServiceError::validation("after", "must be an opaque Failure cursor")
        })?;
        let cursor: Self = serde_json::from_slice(&bytes)
            .map_err(|_| FailureServiceError::validation("after", "cursor shape is invalid"))?;
        if cursor.version != 1 {
            return Err(FailureServiceError::validation(
                "after",
                "cursor version is unsupported",
            ));
        }
        if cursor.last_activity_at.len() != 24
            || !cursor.last_activity_at.ends_with('Z')
            || chrono::DateTime::parse_from_rfc3339(&cursor.last_activity_at).is_err()
        {
            return Err(FailureServiceError::validation(
                "after",
                "cursor timestamp is invalid",
            ));
        }
        Ok(cursor)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FailureErrorCode {
    #[serde(rename = "TRACE_NOT_FOUND")]
    TraceNotFound,
    #[serde(rename = "TRACE_NOT_FAILED")]
    TraceNotFailed,
    #[serde(rename = "TRACE_IN_FLIGHT")]
    TraceInFlight,
    #[serde(rename = "EVIDENCE_CORRUPT")]
    EvidenceCorrupt,
    #[serde(rename = "FAILURE_NOT_FOUND")]
    FailureNotFound,
    #[serde(rename = "VERSION_CONFLICT")]
    VersionConflict,
    #[serde(rename = "INVALID_TRANSITION")]
    InvalidTransition,
    #[serde(rename = "VALIDATION_ERROR")]
    ValidationError,
    #[serde(rename = "REPLAY_NOT_AVAILABLE")]
    ReplayNotAvailable,
    #[serde(rename = "REPLAY_ALREADY_ACTIVE")]
    ReplayAlreadyActive,
    #[serde(rename = "BRANCH_NOT_FOUND")]
    BranchNotFound,
    #[serde(rename = "INVALID_PARENT")]
    InvalidParent,
    #[serde(rename = "PARENT_NOT_COMPLETE")]
    ParentNotComplete,
    #[serde(rename = "BRANCH_ALREADY_ACTIVE")]
    BranchAlreadyActive,
    #[serde(rename = "INVALID_EDIT")]
    InvalidEdit,
    #[serde(rename = "CONTROL_CONFLICT")]
    ControlConflict,
    #[serde(rename = "EXECUTION_MISMATCH")]
    ExecutionMismatch,
    #[serde(rename = "SDK_INCOMPATIBLE")]
    SdkIncompatible,
    #[serde(rename = "CONTROL_LOST")]
    ControlLost,
    #[serde(rename = "RESULT_SNAPSHOT_FAILED")]
    ResultSnapshotFailed,
    #[serde(rename = "OUTCOME_CONTRACT_NOT_FOUND")]
    OutcomeContractNotFound,
    #[serde(rename = "ACTUAL_CHANGE_NOT_FOUND")]
    ActualChangeNotFound,
    #[serde(rename = "INVALID_DEFINITION")]
    InvalidDefinition,
    #[serde(rename = "STALE_VERIFICATION")]
    StaleVerification,
    #[serde(rename = "VERIFICATION_CONFLICT")]
    VerificationConflict,
    #[serde(rename = "VALIDATOR_MISMATCH")]
    ValidatorMismatch,
    #[serde(rename = "NO_OVERRIDE_VIOLATION")]
    NoOverrideViolation,
    #[serde(rename = "VERIFICATION_CONTROL_LOST")]
    VerificationControlLost,
    #[serde(rename = "REGRESSION_NOT_FOUND")]
    RegressionNotFound,
    #[serde(rename = "INTERNAL_ERROR")]
    InternalError,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailureServiceError {
    pub code: FailureErrorCode,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}

impl FailureServiceError {
    pub fn new(code: FailureErrorCode, message: impl Into<String>, details: Value) -> Self {
        Self {
            code,
            message: message.into(),
            details: Some(details),
        }
    }

    pub fn validation(field: &str, reason: &str) -> Self {
        Self::new(
            FailureErrorCode::ValidationError,
            "The Failure request is invalid.",
            json!({"field": field, "reason": reason}),
        )
    }

    pub fn invalid_transition(from: &str, to: &str) -> Self {
        Self::new(
            FailureErrorCode::InvalidTransition,
            "That Failure status transition is not allowed.",
            json!({"from": from, "to": to}),
        )
    }

    pub fn invalid_definition(field: &str, reason: &str) -> Self {
        Self::new(
            FailureErrorCode::InvalidDefinition,
            "The verification definition is invalid.",
            json!({"field": field, "reason": reason}),
        )
    }

    pub fn outcome_contract_not_found(failure_id: &FailureId) -> Self {
        Self::new(
            FailureErrorCode::OutcomeContractNotFound,
            "This Failure does not have an outcome contract.",
            json!({"failureId": failure_id.as_str()}),
        )
    }

    pub fn actual_change_not_found(failure_id: &FailureId) -> Self {
        Self::new(
            FailureErrorCode::ActualChangeNotFound,
            "This Failure does not have an actual-change record.",
            json!({"failureId": failure_id.as_str()}),
        )
    }

    pub fn verification_conflict(attempt_id: &str, reason: &str) -> Self {
        Self::new(
            FailureErrorCode::VerificationConflict,
            "The verification attempt received a conflicting request.",
            json!({"attemptId": attempt_id, "reason": reason}),
        )
    }

    pub fn stale_verification(attempt_id: &str, reason: &str) -> Self {
        Self::new(
            FailureErrorCode::StaleVerification,
            "The verification attempt no longer matches the current Failure.",
            json!({"attemptId": attempt_id, "reason": reason}),
        )
    }

    pub fn regression_not_found(regression_id: &str) -> Self {
        Self::new(
            FailureErrorCode::RegressionNotFound,
            "The regression does not exist.",
            json!({"regressionId": regression_id}),
        )
    }

    pub fn validator_mismatch(attempt_id: &str, expected: &str, actual: &str) -> Self {
        Self::new(
            FailureErrorCode::ValidatorMismatch,
            "The submitted validator does not match the pinned outcome contract.",
            json!({
                "attemptId": attempt_id,
                "expected": expected,
                "actual": actual,
            }),
        )
    }

    pub fn sdk_incompatible(attempt_id: &str, reason: &str) -> Self {
        Self::new(
            FailureErrorCode::SdkIncompatible,
            "The SDK cannot use this managed verification protocol.",
            json!({"attemptId": attempt_id, "reason": reason}),
        )
    }

    pub fn no_override_violation(attempt_id: &str, span_id: &str, reason: &str) -> Self {
        Self::new(
            FailureErrorCode::NoOverrideViolation,
            "The verification trace contains diagnostic influence.",
            json!({
                "attemptId": attempt_id,
                "spanId": span_id,
                "reason": reason,
            }),
        )
    }

    pub fn verification_control_lost(attempt_id: &str, reason: &str) -> Self {
        Self::new(
            FailureErrorCode::VerificationControlLost,
            "Managed verification control could not be recovered safely.",
            json!({"attemptId": attempt_id, "reason": reason}),
        )
    }

    pub fn branch_invalid_transition(from: &str, to: &str) -> Self {
        Self::new(
            FailureErrorCode::InvalidTransition,
            "That controlled branch transition is not allowed.",
            json!({"from": from, "to": to}),
        )
    }

    pub fn execution_mismatch(attempt_id: &str, expected: Value, actual: Value) -> Self {
        Self::new(
            FailureErrorCode::ExecutionMismatch,
            "The controlled execution no longer matches its frozen baseline.",
            json!({
                "attemptId": attempt_id,
                "expected": expected,
                "actual": actual,
            }),
        )
    }

    pub fn invalid_edit(occurrence_id: &str, errors: Vec<String>) -> Self {
        Self::new(
            FailureErrorCode::InvalidEdit,
            "The controlled value does not match the recorded boundary contract.",
            json!({
                "occurrenceId": occurrence_id,
                "errors": errors,
            }),
        )
    }

    pub fn evidence_corrupt(component: &str, identifier: &str, reason: &str) -> Self {
        Self::new(
            FailureErrorCode::EvidenceCorrupt,
            "The source evidence could not be preserved safely.",
            json!({"component": component, "identifier": identifier, "reason": reason}),
        )
    }

    pub fn trace_not_found(trace_id: &str) -> Self {
        Self::new(
            FailureErrorCode::TraceNotFound,
            "The source trace no longer exists.",
            json!({"traceId": trace_id}),
        )
    }

    pub fn trace_not_failed(trace_id: &str) -> Self {
        Self::new(
            FailureErrorCode::TraceNotFailed,
            "Only failed traces can be promoted.",
            json!({"traceId": trace_id}),
        )
    }

    pub fn trace_in_flight(trace_id: &str, root_span_id: Option<&str>) -> Self {
        let mut details = serde_json::Map::new();
        details.insert("traceId".into(), Value::String(trace_id.to_string()));
        if let Some(root_span_id) = root_span_id {
            details.insert("rootSpanId".into(), Value::String(root_span_id.to_string()));
        }
        Self::new(
            FailureErrorCode::TraceInFlight,
            "The trace root has not completed yet.",
            Value::Object(details),
        )
    }

    pub fn failure_not_found(failure_id: &FailureId, resource: Option<(&str, &str)>) -> Self {
        let mut details = serde_json::Map::new();
        details.insert(
            "failureId".into(),
            Value::String(failure_id.as_str().to_string()),
        );
        if let Some((kind, id)) = resource {
            details.insert(format!("{kind}Id"), Value::String(id.to_string()));
        }
        Self::new(
            FailureErrorCode::FailureNotFound,
            "The Failure or requested investigation record was not found.",
            Value::Object(details),
        )
    }

    pub fn version_conflict(
        resource_type: &str,
        resource_id: &str,
        expected_version: i64,
        actual_version: i64,
    ) -> Self {
        Self::new(
            FailureErrorCode::VersionConflict,
            "This investigation changed since it was loaded.",
            json!({
                "resourceType": resource_type,
                "resourceId": resource_id,
                "expectedVersion": expected_version,
                "actualVersion": actual_version,
            }),
        )
    }

    pub fn internal(operation: &str, retryable: bool) -> Self {
        Self::new(
            FailureErrorCode::InternalError,
            "Debrix could not complete the Failure operation.",
            json!({"operation": operation, "retryable": retryable}),
        )
    }

    pub fn replay_not_available(reason: &str) -> Self {
        Self::new(
            FailureErrorCode::ReplayNotAvailable,
            "This Failure does not have replayable frozen evidence.",
            json!({"reason": reason}),
        )
    }

    pub fn replay_already_active(
        replay_session_id: &str,
        failure_id: Option<&str>,
        source_trace_id: &str,
    ) -> Self {
        Self::new(
            FailureErrorCode::ReplayAlreadyActive,
            "Another Deterministic Replay session is already active.",
            json!({
                "replaySessionId": replay_session_id,
                "failureId": failure_id,
                "sourceTraceId": source_trace_id,
            }),
        )
    }

    pub fn branch_not_found(branch_id: &str) -> Self {
        Self::new(
            FailureErrorCode::BranchNotFound,
            "The requested controlled branch was not found.",
            json!({"branchId": branch_id}),
        )
    }

    pub fn invalid_parent(branch_id: Option<&str>, reason: &str) -> Self {
        Self::new(
            FailureErrorCode::InvalidParent,
            "The selected branch parent is not eligible.",
            json!({"parentBranchId": branch_id, "reason": reason}),
        )
    }

    pub fn parent_not_complete(branch_id: &str) -> Self {
        Self::new(
            FailureErrorCode::ParentNotComplete,
            "A nested branch requires a completed parent result snapshot.",
            json!({"parentBranchId": branch_id}),
        )
    }

    pub fn branch_already_active(attempt_id: &str, branch_id: &str) -> Self {
        Self::new(
            FailureErrorCode::BranchAlreadyActive,
            "Another controlled branch attempt is already active.",
            json!({"attemptId": attempt_id, "branchId": branch_id}),
        )
    }

    pub fn control_conflict(resource_type: &str, resource_id: &str, reason: &str) -> Self {
        Self::new(
            FailureErrorCode::ControlConflict,
            "Controlled execution received a conflicting request.",
            json!({
                "resourceType": resource_type,
                "resourceId": resource_id,
                "reason": reason,
            }),
        )
    }

    pub fn control_lost(attempt_id: &str, reason: &str) -> Self {
        Self::new(
            FailureErrorCode::ControlLost,
            "Managed control could not be recovered safely.",
            json!({"attemptId": attempt_id, "reason": reason}),
        )
    }

    pub fn result_snapshot_failed(attempt_id: &str, reason: &str) -> Self {
        Self::new(
            FailureErrorCode::ResultSnapshotFailed,
            "The completed branch result could not be preserved safely.",
            json!({"attemptId": attempt_id, "reason": reason}),
        )
    }
}

impl fmt::Display for FailureServiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.code, self.message)
    }
}

impl std::error::Error for FailureServiceError {}

pub fn normalize_required(
    value: &str,
    max_chars: usize,
    field: &str,
) -> Result<String, FailureServiceError> {
    let normalized = value.trim();
    let len = normalized.chars().count();
    if len == 0 || len > max_chars {
        return Err(FailureServiceError::validation(
            field,
            &format!("must contain 1 to {max_chars} characters"),
        ));
    }
    Ok(normalized.to_string())
}

pub fn normalize_optional(
    value: Option<String>,
    max_chars: usize,
    field: &str,
) -> Result<Option<String>, FailureServiceError> {
    value
        .map(|value| normalize_required(&value, max_chars, field))
        .transpose()
}

pub fn cap_chars(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failure_ids_are_lowercase_crockford_ulids() {
        let id = FailureId::generate();
        assert_eq!(id.as_str().len(), 34);
        assert!(FailureId::parse(id.to_string()).is_ok());
        assert!(FailureId::parse("failure_01ARZ3NDEKTSV4RRFFQ69G5FAV").is_err());
        assert!(FailureId::parse("failure_01arz3ndektsv4rrffq69g5fai").is_err());
    }

    #[test]
    fn cursor_is_strict_versioned_base64url() {
        let cursor = FailureCursor {
            version: 1,
            last_activity_at: "2026-07-22T00:00:00.000Z".into(),
            id: FailureId::parse("failure_01arz3ndektsv4rrffq69g5fav").unwrap(),
        };
        let encoded = cursor.encode().unwrap();
        assert!(!encoded.contains('='));
        assert_eq!(FailureCursor::decode(&encoded).unwrap(), cursor);

        let unsupported = URL_SAFE_NO_PAD.encode(
            br#"{"version":2,"lastActivityAt":"x","id":"failure_01arz3ndektsv4rrffq69g5fav"}"#,
        );
        assert_eq!(
            FailureCursor::decode(&unsupported).unwrap_err().code,
            FailureErrorCode::ValidationError
        );

        let invalid_id = URL_SAFE_NO_PAD.encode(
            br#"{"version":1,"lastActivityAt":"2026-07-22T00:00:00.000Z","id":"failure_not-a-ulid"}"#,
        );
        assert_eq!(
            FailureCursor::decode(&invalid_id).unwrap_err().code,
            FailureErrorCode::ValidationError
        );
    }

    #[test]
    fn promotion_input_defaults_manual_marking_to_false() {
        let input: PromoteTraceInput = serde_json::from_value(json!({"traceId": "abc"})).unwrap();
        assert!(!input.mark_failed_if_needed);
        assert_eq!(
            serde_json::to_value(PromoteTraceInput {
                trace_id: "abc".into(),
                mark_failed_if_needed: true,
            })
            .unwrap(),
            json!({"traceId": "abc", "markFailedIfNeeded": true})
        );
    }

    #[test]
    fn lifecycle_keeps_fixed_verification_owned_and_reopen_explicit() {
        assert_eq!(
            FailureStatus::parse_write("verified", FailureStatus::Investigating)
                .unwrap_err()
                .code,
            FailureErrorCode::InvalidTransition
        );
        assert_eq!(
            FailureStatus::parse_write("paused", FailureStatus::Dismissed)
                .unwrap_err()
                .code,
            FailureErrorCode::InvalidTransition
        );
        assert_eq!(
            FailureStatus::parse_write("investigating", FailureStatus::Dismissed).unwrap(),
            FailureStatus::Investigating
        );
        assert_eq!(
            FailureStatus::parse_write("fixed", FailureStatus::Investigating)
                .unwrap_err()
                .code,
            FailureErrorCode::InvalidTransition
        );
        assert_eq!(
            FailureStatus::parse_write("paused", FailureStatus::Fixed)
                .unwrap_err()
                .code,
            FailureErrorCode::InvalidTransition
        );
        assert_eq!(
            FailureStatus::parse_write("investigating", FailureStatus::Fixed).unwrap(),
            FailureStatus::Investigating
        );
    }

    #[test]
    fn timestamps_use_utc_millisecond_format() {
        let now = now_rfc3339_millis();
        assert!(now.ends_with('Z'));
        assert_eq!(now.len(), 24);
        assert_eq!(&now[19..20], ".");
    }

    #[test]
    fn failure_payload_chunk_input_is_strict_and_bounded() {
        let failure_id = FailureId::parse("failure_01arz3ndektsv4rrffq69g5fav").unwrap();
        let sha = "ab".repeat(32);
        let validated = FailurePayloadChunkInput {
            failure_id: failure_id.clone(),
            blob_ref: format!("sha256:{sha}"),
            offset: None,
            limit: None,
        }
        .validate()
        .unwrap();
        assert_eq!(validated.failure_id, failure_id);
        assert_eq!(validated.sha256, sha);
        assert_eq!(validated.offset, 0);
        assert_eq!(validated.limit, DEFAULT_FAILURE_PAYLOAD_CHUNK_BYTES);

        for blob_ref in [
            format!("sha256:{}", "AB".repeat(32)),
            "ab".repeat(32),
            "sha256:not-a-sha".into(),
        ] {
            let error = FailurePayloadChunkInput {
                failure_id: validated.failure_id.clone(),
                blob_ref,
                offset: None,
                limit: None,
            }
            .validate()
            .unwrap_err();
            assert_eq!(error.code, FailureErrorCode::ValidationError);
        }

        for limit in [
            MIN_FAILURE_PAYLOAD_CHUNK_BYTES - 1,
            MAX_FAILURE_PAYLOAD_CHUNK_BYTES + 1,
        ] {
            let error = FailurePayloadChunkInput {
                failure_id: validated.failure_id.clone(),
                blob_ref: format!("sha256:{}", validated.sha256),
                offset: Some(0),
                limit: Some(limit),
            }
            .validate()
            .unwrap_err();
            assert_eq!(error.code, FailureErrorCode::ValidationError);
        }
    }
}
