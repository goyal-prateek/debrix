//! FW v2 controlled-branch domain and transport-neutral models.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::failures::{FailureId, FailureServiceError};

pub const BRANCH_SNAPSHOT_SCHEMA: &str = "debrix.branch-execution.v1";
pub const BRANCH_SNAPSHOT_SCHEMA_VERSION: i64 = 1;
pub const CONTROL_PROTOCOL_VERSION: i64 = 1;

macro_rules! prefixed_id {
    ($name:ident, $prefix:literal, $field:literal) => {
        #[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            pub fn parse(value: impl Into<String>) -> Result<Self, FailureServiceError> {
                let value = value.into();
                let suffix = value.strip_prefix(concat!($prefix, "_")).unwrap_or("");
                let valid = suffix.len() == 26
                    && suffix.bytes().all(|byte| {
                        matches!(
                            byte,
                            b'0'..=b'9'
                                | b'a'..=b'h'
                                | b'j'
                                | b'k'
                                | b'm'
                                | b'n'
                                | b'p'..=b't'
                                | b'v'..=b'z'
                        )
                    });
                if !valid {
                    return Err(FailureServiceError::validation(
                        $field,
                        concat!(
                            "must be ",
                            $prefix,
                            "_ followed by a lowercase Crockford ULID"
                        ),
                    ));
                }
                Ok(Self(value))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(&self.0)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
            where
                D: Deserializer<'de>,
            {
                let value = String::deserialize(deserializer)?;
                Self::parse(value).map_err(serde::de::Error::custom)
            }
        }
    };
}

prefixed_id!(BranchId, "branch", "branchId");
prefixed_id!(BranchAttemptId, "branch_attempt", "attemptId");
prefixed_id!(ControlClaimId, "claim", "claimId");
prefixed_id!(OccurrenceId, "occurrence", "occurrenceId");
prefixed_id!(DecisionId, "decision", "decisionId");
prefixed_id!(BranchAssessmentId, "branch_assessment", "assessmentId");
prefixed_id!(BranchFindingId, "branch_finding", "findingId");
prefixed_id!(ExperimentSessionId, "experiment", "sessionId");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BranchInterventionMode {
    Controlled,
    Compound,
}

impl BranchInterventionMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Controlled => "controlled",
            Self::Compound => "compound",
        }
    }

    pub fn from_stored(value: &str) -> Result<Self, FailureServiceError> {
        match value {
            "controlled" => Ok(Self::Controlled),
            "compound" => Ok(Self::Compound),
            _ => Err(FailureServiceError::evidence_corrupt(
                "branch",
                value,
                "invalid stored intervention mode",
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BaselineKind {
    Original,
    BranchResult,
}

impl BaselineKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::BranchResult => "branch_result",
        }
    }

    pub fn from_stored(value: &str) -> Result<Self, FailureServiceError> {
        match value {
            "original" => Ok(Self::Original),
            "branch_result" => Ok(Self::BranchResult),
            _ => Err(FailureServiceError::evidence_corrupt(
                "branch",
                value,
                "invalid stored baseline kind",
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoundaryRole {
    Selected,
    Frozen,
}

impl BoundaryRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Selected => "selected",
            Self::Frozen => "frozen",
        }
    }

    pub fn from_stored(value: &str) -> Result<Self, FailureServiceError> {
        match value {
            "selected" => Ok(Self::Selected),
            "frozen" => Ok(Self::Frozen),
            _ => Err(FailureServiceError::evidence_corrupt(
                "branch_boundary_rule",
                value,
                "invalid stored boundary role",
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoundaryKind {
    Input,
    Result,
    Error,
    Messages,
    ModelOutput,
}

impl BoundaryKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Result => "result",
            Self::Error => "error",
            Self::Messages => "messages",
            Self::ModelOutput => "model_output",
        }
    }

    pub fn from_stored(value: &str) -> Result<Self, FailureServiceError> {
        match value {
            "input" => Ok(Self::Input),
            "result" => Ok(Self::Result),
            "error" => Ok(Self::Error),
            "messages" => Ok(Self::Messages),
            "model_output" => Ok(Self::ModelOutput),
            _ => Err(FailureServiceError::evidence_corrupt(
                "branch_boundary_rule",
                value,
                "invalid stored boundary kind",
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationKind {
    Tool,
    Mcp,
    Llm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComparisonTarget {
    Parent,
    Original,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComparisonAvailability {
    Pending,
    Unavailable,
    Ready,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComparisonChange {
    Unchanged,
    Changed,
    Added,
    Removed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticAssessmentValue {
    NotEvaluated,
    Failed,
    Inconclusive,
    DiagnosticPass,
}

impl DiagnosticAssessmentValue {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotEvaluated => "not_evaluated",
            Self::Failed => "failed",
            Self::Inconclusive => "inconclusive",
            Self::DiagnosticPass => "diagnostic_pass",
        }
    }

    pub fn from_stored(value: &str) -> Result<Self, FailureServiceError> {
        match value {
            "not_evaluated" => Ok(Self::NotEvaluated),
            "failed" => Ok(Self::Failed),
            "inconclusive" => Ok(Self::Inconclusive),
            "diagnostic_pass" => Ok(Self::DiagnosticPass),
            _ => Err(FailureServiceError::evidence_corrupt(
                "branch_assessment",
                value,
                "invalid stored diagnostic value",
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticAssessmentSource {
    Human,
    ExternalValidator,
}

impl DiagnosticAssessmentSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::ExternalValidator => "external_validator",
        }
    }

    pub fn from_stored(value: &str) -> Result<Self, FailureServiceError> {
        match value {
            "human" => Ok(Self::Human),
            "external_validator" => Ok(Self::ExternalValidator),
            _ => Err(FailureServiceError::evidence_corrupt(
                "branch_assessment",
                value,
                "invalid stored diagnostic source",
            )),
        }
    }
}

impl OperationKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tool => "tool",
            Self::Mcp => "mcp",
            Self::Llm => "llm",
        }
    }

    pub fn from_stored(value: &str) -> Result<Self, FailureServiceError> {
        match value {
            "tool" => Ok(Self::Tool),
            "mcp" => Ok(Self::Mcp),
            "llm" => Ok(Self::Llm),
            _ => Err(FailureServiceError::evidence_corrupt(
                "branch_boundary_rule",
                value,
                "invalid stored operation kind",
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BranchAttemptStatus {
    Armed,
    Replaying,
    Waiting,
    RunningLive,
    Completed,
    Cancelled,
    Failed,
}

impl BranchAttemptStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Armed => "armed",
            Self::Replaying => "replaying",
            Self::Waiting => "waiting",
            Self::RunningLive => "running_live",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
        }
    }

    pub fn from_stored(value: &str) -> Result<Self, FailureServiceError> {
        match value {
            "armed" => Ok(Self::Armed),
            "replaying" => Ok(Self::Replaying),
            "waiting" => Ok(Self::Waiting),
            "running_live" => Ok(Self::RunningLive),
            "completed" => Ok(Self::Completed),
            "cancelled" => Ok(Self::Cancelled),
            "failed" => Ok(Self::Failed),
            _ => Err(FailureServiceError::evidence_corrupt(
                "branch_attempt",
                value,
                "invalid stored lifecycle state",
            )),
        }
    }

    pub fn is_active(self) -> bool {
        matches!(
            self,
            Self::Armed | Self::Replaying | Self::Waiting | Self::RunningLive
        )
    }

    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Cancelled | Self::Failed)
    }

    pub fn can_transition_to(self, next: Self) -> bool {
        matches!(
            (self, next),
            (
                Self::Armed,
                Self::Replaying | Self::Waiting | Self::Cancelled | Self::Failed
            ) | (
                Self::Replaying,
                Self::Waiting | Self::Cancelled | Self::Failed
            ) | (
                Self::Waiting,
                Self::RunningLive | Self::Cancelled | Self::Failed
            ) | (
                Self::RunningLive,
                Self::Completed | Self::Cancelled | Self::Failed
            )
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provenance {
    Recorded,
    Edited,
    Live,
}

impl Provenance {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Recorded => "recorded",
            Self::Edited => "edited",
            Self::Live => "live",
        }
    }

    pub fn from_stored(value: &str) -> Result<Self, FailureServiceError> {
        match value {
            "recorded" => Ok(Self::Recorded),
            "edited" => Ok(Self::Edited),
            "live" => Ok(Self::Live),
            _ => Err(FailureServiceError::evidence_corrupt(
                "branch_decision",
                value,
                "invalid stored provenance",
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OccurrenceState {
    Registered,
    Waiting,
    Decided,
    Delivered,
    Cancelled,
    ControlFailed,
}

impl OccurrenceState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Registered => "registered",
            Self::Waiting => "waiting",
            Self::Decided => "decided",
            Self::Delivered => "delivered",
            Self::Cancelled => "cancelled",
            Self::ControlFailed => "control_failed",
        }
    }

    pub fn from_stored(value: &str) -> Result<Self, FailureServiceError> {
        match value {
            "registered" => Ok(Self::Registered),
            "waiting" => Ok(Self::Waiting),
            "decided" => Ok(Self::Decided),
            "delivered" => Ok(Self::Delivered),
            "cancelled" => Ok(Self::Cancelled),
            "control_failed" => Ok(Self::ControlFailed),
            _ => Err(FailureServiceError::evidence_corrupt(
                "branch_occurrence",
                value,
                "invalid stored occurrence state",
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionKind {
    Return,
    Invoke,
    Cancel,
}

impl DecisionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Return => "return",
            Self::Invoke => "invoke",
            Self::Cancel => "cancel",
        }
    }

    pub fn from_stored(value: &str) -> Result<Self, FailureServiceError> {
        match value {
            "return" => Ok(Self::Return),
            "invoke" => Ok(Self::Invoke),
            "cancel" => Ok(Self::Cancel),
            _ => Err(FailureServiceError::evidence_corrupt(
                "branch_decision",
                value,
                "invalid stored decision kind",
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControllerResolution {
    Recorded,
    Live,
    Edited,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateBoundaryRuleInput {
    pub role: BoundaryRole,
    pub boundary_kind: BoundaryKind,
    pub operation_kind: OperationKind,
    pub operation_name: String,
    #[serde(default)]
    pub operation_server: Option<String>,
    #[serde(default)]
    pub agent_scope: Option<String>,
    pub sequence_index: i64,
    pub baseline_span_id: String,
    #[serde(default)]
    pub baseline_event_id: Option<String>,
    pub recorded_value: Value,
    pub descriptor: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateBranchInput {
    pub failure_id: FailureId,
    #[serde(default)]
    pub parent_branch_id: Option<BranchId>,
    pub title: String,
    pub hypothesis: String,
    #[serde(default)]
    pub change_summary: Option<String>,
    #[serde(default)]
    pub constants: Value,
    pub boundary_rules: Vec<CreateBoundaryRuleInput>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchBoundaryRule {
    pub id: String,
    pub ordinal: i64,
    pub role: BoundaryRole,
    pub boundary_kind: BoundaryKind,
    pub operation_kind: OperationKind,
    pub operation_name: String,
    pub operation_server: Option<String>,
    pub agent_scope: Option<String>,
    pub sequence_index: i64,
    pub baseline_span_id: String,
    pub baseline_event_id: Option<String>,
    pub recorded_value: Value,
    pub descriptor: Value,
    pub recorded_digest: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Branch {
    pub id: BranchId,
    pub failure_id: FailureId,
    pub parent_branch_id: Option<BranchId>,
    pub depth: i64,
    pub baseline_kind: BaselineKind,
    pub baseline_snapshot_id: String,
    pub baseline_digest: String,
    pub title: String,
    pub hypothesis: String,
    pub change_summary: Option<String>,
    pub constants: Value,
    pub intervention_mode: BranchInterventionMode,
    pub intervention_count: i64,
    pub skipped_boundary_count: i64,
    pub version: i64,
    pub created_at: String,
    pub updated_at: String,
    pub boundary_rules: Vec<BranchBoundaryRule>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExperimentSessionStatus {
    Draft,
    Armed,
    Replaying,
    Paused,
    RunningLive,
    Completed,
    Cancelled,
    Failed,
    Promoted,
    Discarded,
}

impl ExperimentSessionStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Armed => "armed",
            Self::Replaying => "replaying",
            Self::Paused => "paused",
            Self::RunningLive => "running_live",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
            Self::Promoted => "promoted",
            Self::Discarded => "discarded",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExperimentBreakpointSelection {
    pub span_id: String,
    pub boundary_kind: BoundaryKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateExperimentSessionInput {
    pub failure_id: FailureId,
    #[serde(default)]
    pub parent_branch_id: Option<BranchId>,
    pub expected_effect: String,
    pub breakpoints: Vec<ExperimentBreakpointSelection>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub constants: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GetExperimentSessionInput {
    pub failure_id: FailureId,
    pub session_id: ExperimentSessionId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GetExperimentControlInput {
    pub session_id: ExperimentSessionId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArmExperimentSessionInput {
    pub session_id: ExperimentSessionId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CancelExperimentSessionInput {
    pub session_id: ExperimentSessionId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PromoteExperimentSessionInput {
    pub session_id: ExperimentSessionId,
    pub expected_version: i64,
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiscardExperimentSessionInput {
    pub session_id: ExperimentSessionId,
    pub expected_version: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExperimentIntervention {
    pub boundary_rule_id: String,
    pub boundary_kind: BoundaryKind,
    pub operation_kind: OperationKind,
    pub operation_name: String,
    pub sequence_index: i64,
    pub decision_kind: Option<DecisionKind>,
    pub provenance: Option<Provenance>,
    pub changed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExperimentSession {
    pub id: ExperimentSessionId,
    pub failure_id: FailureId,
    pub branch: Branch,
    pub expected_effect: String,
    pub status: ExperimentSessionStatus,
    pub latest_attempt: Option<BranchAttempt>,
    pub interventions: Vec<ExperimentIntervention>,
    pub selected_breakpoint_count: i64,
    pub edited_breakpoint_count: i64,
    pub skipped_boundary_rule_ids: Vec<String>,
    pub version: i64,
    pub created_at: String,
    pub updated_at: String,
    pub promoted_at: Option<String>,
    pub discarded_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExperimentSessionList {
    pub failure_id: FailureId,
    pub sessions: Vec<ExperimentSession>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExperimentControlView {
    pub session: ExperimentSession,
    pub occurrence: Option<BreakpointOccurrence>,
    pub decision: Option<BranchDecision>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromoteExperimentSessionResult {
    pub session: ExperimentSession,
    pub branch: Branch,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchAttemptSummary {
    pub id: BranchAttemptId,
    pub attempt_number: i64,
    pub status: BranchAttemptStatus,
    pub bound_trace_id: Option<String>,
    pub result_trace_id: Option<String>,
    pub result_snapshot_id: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchGraphNode {
    pub branch: Branch,
    pub latest_attempt: Option<BranchAttemptSummary>,
    pub latest_provenance: Option<Provenance>,
    pub latest_occurrence_state: Option<OccurrenceState>,
    pub latest_assessment: Option<BranchAssessment>,
    pub finding_count: i64,
    pub compare_to_parent_snapshot_id: String,
    pub compare_to_original_snapshot_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchGraph {
    pub failure_id: FailureId,
    pub original_snapshot_id: String,
    pub original_snapshot_digest: String,
    pub nodes: Vec<BranchGraphNode>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchControlView {
    pub graph: BranchGraph,
    pub active_attempt: Option<BranchAttempt>,
    pub occurrence: Option<BreakpointOccurrence>,
    pub decision: Option<BranchDecision>,
    pub after_divergence: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GetBranchWorkspaceNodeInput {
    pub failure_id: FailureId,
    pub branch_id: BranchId,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchOccurrenceRecord {
    pub occurrence: BreakpointOccurrence,
    pub decision: Option<BranchDecision>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchAttemptRecord {
    pub attempt: BranchAttempt,
    pub occurrences: Vec<BranchOccurrenceRecord>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchWorkspaceNode {
    pub branch: Branch,
    pub attempts: Vec<BranchAttemptRecord>,
    #[serde(default)]
    pub assessments: Vec<BranchAssessment>,
    #[serde(default)]
    pub findings: Vec<BranchFinding>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GetBranchComparisonInput {
    pub failure_id: FailureId,
    pub branch_id: BranchId,
    pub target: ComparisonTarget,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComparisonSnapshotRef {
    pub id: String,
    pub digest_sha256: String,
    pub kind: BaselineKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComparisonOutputSummary {
    pub json_kind: String,
    pub preview: String,
    pub digest_sha256: String,
    pub bytes: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComparisonStep {
    pub semantic_key: String,
    pub debrix_kind: Option<String>,
    pub name: String,
    pub server: Option<String>,
    pub service_name: Option<String>,
    pub agent_path: Vec<String>,
    pub occurrence: i64,
    pub status_code: i64,
    pub status_message: Option<String>,
    pub provenance: Option<Provenance>,
    pub output: Option<ComparisonOutputSummary>,
    pub span_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComparisonPathRow {
    pub change: ComparisonChange,
    pub baseline_index: Option<i64>,
    pub result_index: Option<i64>,
    pub baseline: Option<ComparisonStep>,
    pub result: Option<ComparisonStep>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComparisonDivergence {
    pub row_index: i64,
    pub reason: String,
    pub planned_intervention: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchInterventionComparison {
    pub boundary_rule_id: String,
    pub boundary_kind: BoundaryKind,
    pub operation_kind: OperationKind,
    pub operation_name: String,
    pub sequence_index: i64,
    pub recorded_value: Value,
    pub resolved_value: Option<Value>,
    pub decision_kind: Option<DecisionKind>,
    pub provenance: Option<Provenance>,
    pub frozen_rule_count: i64,
    pub frozen_rules: Vec<ComparisonFrozenRule>,
    pub constants: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComparisonFrozenRule {
    pub boundary_rule_id: String,
    pub boundary_kind: BoundaryKind,
    pub operation_kind: OperationKind,
    pub operation_name: String,
    pub sequence_index: i64,
    pub recorded_digest: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchComparison {
    pub schema: String,
    pub schema_version: i64,
    pub availability: ComparisonAvailability,
    pub unavailable_reason: Option<String>,
    pub failure_id: FailureId,
    pub branch_id: BranchId,
    pub target: ComparisonTarget,
    pub hypothesis: String,
    pub change_summary: Option<String>,
    pub intervention_mode: BranchInterventionMode,
    pub intervention_count: i64,
    pub skipped_boundary_count: i64,
    pub intervention: BranchInterventionComparison,
    pub interventions: Vec<BranchInterventionComparison>,
    pub baseline: Option<ComparisonSnapshotRef>,
    pub result: Option<ComparisonSnapshotRef>,
    pub path: Vec<ComparisonPathRow>,
    pub first_divergence: Option<ComparisonDivergence>,
    pub baseline_has_error: Option<bool>,
    pub result_has_error: Option<bool>,
    pub canonical_digest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExternalValidatorRecord {
    pub name: String,
    pub record_id: String,
    #[serde(default)]
    pub reference: Option<String>,
    #[serde(default)]
    pub metadata: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BranchAssessmentEvidence {
    pub schema_version: i64,
    pub attempt_id: BranchAttemptId,
    pub result_snapshot_id: String,
    pub comparison_digest: String,
    #[serde(default)]
    pub external_validator: Option<ExternalValidatorRecord>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecordBranchAssessmentInput {
    pub branch_id: BranchId,
    pub value: DiagnosticAssessmentValue,
    pub source: DiagnosticAssessmentSource,
    pub label: String,
    pub evidence: BranchAssessmentEvidence,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchAssessment {
    pub id: BranchAssessmentId,
    pub branch_id: BranchId,
    pub value: DiagnosticAssessmentValue,
    pub source: DiagnosticAssessmentSource,
    pub label: String,
    pub evidence: BranchAssessmentEvidence,
    pub actor: crate::failures::MutationActor,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BranchFindingEvidence {
    pub schema_version: i64,
    pub baseline_snapshot_id: String,
    pub result_snapshot_id: String,
    pub comparison_digest: String,
    #[serde(default)]
    pub assessment_id: Option<BranchAssessmentId>,
    #[serde(default)]
    pub boundary_rule_id: Option<String>,
    #[serde(default)]
    pub baseline_span_id: Option<String>,
    #[serde(default)]
    pub result_span_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateBranchFindingInput {
    pub branch_id: BranchId,
    pub body: String,
    pub evidence: BranchFindingEvidence,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateBranchFindingInput {
    pub branch_id: BranchId,
    pub finding_id: BranchFindingId,
    pub expected_version: i64,
    pub body: String,
    pub evidence: BranchFindingEvidence,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeleteBranchFindingInput {
    pub branch_id: BranchId,
    pub finding_id: BranchFindingId,
    pub expected_version: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchFinding {
    pub id: BranchFindingId,
    pub branch_id: BranchId,
    pub body: String,
    pub evidence: BranchFindingEvidence,
    pub version: i64,
    pub actor: crate::failures::MutationActor,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreviewBranchBoundariesInput {
    pub failure_id: FailureId,
    #[serde(default)]
    pub parent_branch_id: Option<BranchId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchBoundaryCandidate {
    pub span_id: String,
    pub boundary_kind: BoundaryKind,
    pub operation_kind: OperationKind,
    pub operation_name: String,
    pub operation_server: Option<String>,
    pub agent_scope: Option<String>,
    pub sequence_index: i64,
    pub recorded_value: Value,
    pub descriptor: Value,
    pub preview: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchBoundaryPreview {
    pub failure_id: FailureId,
    pub parent_branch_id: Option<BranchId>,
    pub baseline_kind: BaselineKind,
    pub baseline_snapshot_id: String,
    pub baseline_digest: String,
    pub candidates: Vec<BranchBoundaryCandidate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateControlledBranchInput {
    pub failure_id: FailureId,
    #[serde(default)]
    pub parent_branch_id: Option<BranchId>,
    pub selected_span_id: String,
    pub selected_boundary_kind: BoundaryKind,
    pub title: String,
    pub hypothesis: String,
    #[serde(default)]
    pub change_summary: Option<String>,
    #[serde(default)]
    pub constants: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArmBranchInput {
    pub branch_id: BranchId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TransitionBranchAttemptInput {
    pub attempt_id: BranchAttemptId,
    pub expected_version: i64,
    pub next_status: BranchAttemptStatus,
    #[serde(default)]
    pub bound_trace_id: Option<String>,
    #[serde(default)]
    pub failure_code: Option<String>,
    #[serde(default)]
    pub failure_message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CancelBranchAttemptInput {
    pub attempt_id: BranchAttemptId,
    pub expected_version: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchAttempt {
    pub id: BranchAttemptId,
    pub branch_id: BranchId,
    pub attempt_number: i64,
    pub status: BranchAttemptStatus,
    pub protocol_version: i64,
    pub prefix_cursor: i64,
    pub bound_trace_id: Option<String>,
    pub heartbeat_at: Option<String>,
    pub result_trace_id: Option<String>,
    pub result_snapshot_id: Option<String>,
    pub result_snapshot_digest: Option<String>,
    pub failure_code: Option<String>,
    pub failure_message: Option<String>,
    pub version: i64,
    pub created_at: String,
    pub started_at: Option<String>,
    pub updated_at: String,
    pub completed_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MatchBranchBoundaryInput {
    pub trace_id: String,
    pub sequence_index: i64,
    pub operation_kind: OperationKind,
    pub operation_name: String,
    #[serde(default)]
    pub operation_server: Option<String>,
    #[serde(default)]
    pub agent_scope: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchedBranchBoundary {
    pub attempt: BranchAttempt,
    pub rule: BranchBoundaryRule,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReserveControlClaimInput {
    pub attempt_id: BranchAttemptId,
    pub request_id: String,
    pub canonical_request: Value,
    pub expires_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlClaimReservation {
    pub id: ControlClaimId,
    pub attempt_id: BranchAttemptId,
    pub request_id: String,
    pub request_hash: String,
    pub claim_token: String,
    pub expires_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RegisterOccurrenceInput {
    pub claim_id: ControlClaimId,
    pub claim_token: String,
    pub attempt_id: BranchAttemptId,
    pub boundary_rule_id: String,
    pub request_id: String,
    pub canonical_request: Value,
    pub trace_id: String,
    pub runtime_span_id: String,
    #[serde(default)]
    pub parent_runtime_span_id: Option<String>,
    pub sequence_index: i64,
    pub current_value: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AbandonControlClaimInput {
    pub claim_id: ControlClaimId,
    pub claim_token: String,
    pub attempt_id: BranchAttemptId,
    pub request_id: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BreakpointOccurrence {
    pub id: OccurrenceId,
    pub attempt_id: BranchAttemptId,
    pub boundary_rule_id: String,
    pub request_id: String,
    pub request_hash: String,
    pub runtime_span_id: String,
    pub parent_runtime_span_id: Option<String>,
    pub sequence_index: i64,
    pub state: OccurrenceState,
    pub recorded_value: Value,
    pub current_value: Value,
    pub descriptor: Value,
    pub validation_errors: Vec<String>,
    pub registered_at: String,
    pub waiting_at: Option<String>,
    pub decided_at: Option<String>,
    pub delivered_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SubmitDecisionInput {
    pub occurrence_id: OccurrenceId,
    pub kind: DecisionKind,
    #[serde(default)]
    pub provenance: Option<Provenance>,
    pub payload: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResolveBranchBreakpointInput {
    pub occurrence_id: OccurrenceId,
    pub resolution: ControllerResolution,
    #[serde(default)]
    pub value: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchDecision {
    pub id: DecisionId,
    pub occurrence_id: OccurrenceId,
    pub kind: DecisionKind,
    pub provenance: Option<Provenance>,
    pub payload: Value,
    pub payload_digest: String,
    pub actor: crate::failures::MutationActor,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchControllerResult {
    pub attempt: BranchAttempt,
    pub occurrence: Option<BreakpointOccurrence>,
    pub decision: Option<BranchDecision>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AcknowledgeDecisionInput {
    pub occurrence_id: OccurrenceId,
    pub decision_id: DecisionId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompleteBranchAttemptInput {
    pub attempt_id: BranchAttemptId,
    pub expected_version: i64,
    pub result_trace_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchExecutionSnapshot {
    pub id: String,
    pub failure_id: FailureId,
    pub branch_id: BranchId,
    pub attempt_id: BranchAttemptId,
    pub source_trace_id: String,
    pub schema_version: i64,
    pub captured_at: String,
    pub canonical: Value,
    pub digest_sha256: String,
    pub span_count: i64,
    pub payload_count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecoverBranchControlInput {
    pub now: String,
    pub stale_before: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchRecoverySummary {
    pub expired_claims: usize,
    pub failed_attempts: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attempt_lifecycle_is_closed_and_terminal() {
        assert!(BranchAttemptStatus::Armed.can_transition_to(BranchAttemptStatus::Replaying));
        assert!(BranchAttemptStatus::Waiting.can_transition_to(BranchAttemptStatus::RunningLive));
        assert!(!BranchAttemptStatus::Waiting.can_transition_to(BranchAttemptStatus::Completed));
        assert!(!BranchAttemptStatus::Completed.can_transition_to(BranchAttemptStatus::Armed));
        assert!(BranchAttemptStatus::Completed.is_terminal());
    }

    #[test]
    fn branch_ids_are_strict_lowercase_ulids() {
        assert!(BranchId::parse("branch_01k18y8m6nytx6ysgaaqm8af00").is_ok());
        assert!(BranchId::parse("branch_NOT-A-ULID").is_err());
    }
}
