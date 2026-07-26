//! FW v3 outcome-contract and actual-change domain contracts.

use std::fmt;

use chrono::{DateTime, SecondsFormat, Utc};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;

use crate::failures::{
    generate_prefixed_id, normalize_optional, normalize_required, ActivityRevision, Failure,
    FailureId, FailureServiceError, MutationActor,
};

const MAX_DEFINITION_BYTES: usize = 64 * 1024;
const MAX_PROVENANCE_BYTES: usize = 64 * 1024;
const MAX_EXTERNAL_METADATA_BYTES: usize = 16 * 1024;

macro_rules! prefixed_id {
    ($name:ident, $prefix:literal, $field:literal) => {
        #[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            pub fn generate() -> Self {
                Self(generate_prefixed_id($prefix))
            }

            pub fn parse(value: impl Into<String>) -> Result<Self, FailureServiceError> {
                let value = value.into();
                let prefix = concat!($prefix, "_");
                let suffix = value.strip_prefix(prefix).unwrap_or("");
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
                D: serde::Deserializer<'de>,
            {
                let value = String::deserialize(deserializer)?;
                Self::parse(value).map_err(serde::de::Error::custom)
            }
        }
    };
}

prefixed_id!(OutcomeContractId, "outcome_contract", "outcomeContractId");
prefixed_id!(ActualChangeId, "actual_change", "actualChangeId");
prefixed_id!(
    VerificationAttemptId,
    "verification",
    "verificationAttemptId"
);
prefixed_id!(
    VerificationSnapshotId,
    "verification_snapshot",
    "verificationSnapshotId"
);
prefixed_id!(OutcomeResultId, "outcome_result", "outcomeResultId");
prefixed_id!(FixedProofId, "fixed_proof", "fixedProofId");
prefixed_id!(RegressionId, "regression", "regressionId");

pub const VERIFICATION_PROTOCOL_VERSION: i64 = 1;
pub const VERIFICATION_TOKEN_TTL_MINUTES: i64 = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationPurpose {
    FixVerification,
    RegressionRerun,
}

impl VerificationPurpose {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::FixVerification => "fix_verification",
            Self::RegressionRerun => "regression_rerun",
        }
    }

    pub fn from_stored(value: &str, id: &str) -> Result<Self, FailureServiceError> {
        match value {
            "fix_verification" => Ok(Self::FixVerification),
            "regression_rerun" => Ok(Self::RegressionRerun),
            _ => Err(FailureServiceError::evidence_corrupt(
                "verification_attempt",
                id,
                "stored verification purpose is invalid",
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationAttemptStatus {
    Armed,
    Bound,
    AwaitingResult,
    Passed,
    Failed,
    Inconclusive,
    Cancelled,
    ControlFailed,
}

impl VerificationAttemptStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Armed => "armed",
            Self::Bound => "bound",
            Self::AwaitingResult => "awaiting_result",
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Inconclusive => "inconclusive",
            Self::Cancelled => "cancelled",
            Self::ControlFailed => "control_failed",
        }
    }

    pub fn from_stored(value: &str, id: &str) -> Result<Self, FailureServiceError> {
        match value {
            "armed" => Ok(Self::Armed),
            "bound" => Ok(Self::Bound),
            "awaiting_result" => Ok(Self::AwaitingResult),
            "passed" => Ok(Self::Passed),
            "failed" => Ok(Self::Failed),
            "inconclusive" => Ok(Self::Inconclusive),
            "cancelled" => Ok(Self::Cancelled),
            "control_failed" => Ok(Self::ControlFailed),
            _ => Err(FailureServiceError::evidence_corrupt(
                "verification_attempt",
                id,
                "stored verification status is invalid",
            )),
        }
    }

    pub fn is_active(self) -> bool {
        matches!(self, Self::Armed | Self::Bound | Self::AwaitingResult)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationExecutionModel {
    Sync,
    Asyncio,
}

impl VerificationExecutionModel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sync => "sync",
            Self::Asyncio => "asyncio",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct VerificationSdkIdentity {
    pub name: String,
    pub version: String,
    pub execution_model: VerificationExecutionModel,
}

impl VerificationSdkIdentity {
    pub fn validate(mut self) -> Result<Self, FailureServiceError> {
        self.name = normalize_required(&self.name, 100, "sdk.name")?;
        self.version = normalize_required(&self.version, 100, "sdk.version")?;
        if self.name != "debrix-python" {
            return Err(FailureServiceError::sdk_incompatible(
                "verification",
                "sdk.name must be debrix-python",
            ));
        }
        Ok(self)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerificationAttempt {
    pub id: VerificationAttemptId,
    pub failure_id: FailureId,
    pub failure_version: i64,
    pub contract_id: OutcomeContractId,
    pub contract_revision: i64,
    pub actual_change_id: ActualChangeId,
    pub actual_change_revision: i64,
    pub purpose: VerificationPurpose,
    pub regression_id: Option<RegressionId>,
    pub regression_recipe_revision: Option<i64>,
    pub original_snapshot_id: String,
    pub original_snapshot_digest: String,
    pub status: VerificationAttemptStatus,
    pub protocol_version: i64,
    pub bound_trace_id: Option<String>,
    pub bound_runtime_span_id: Option<String>,
    pub sdk: Option<Value>,
    pub no_override_audit: Option<Value>,
    pub version: i64,
    pub failure_code: Option<String>,
    pub failure_message: Option<String>,
    pub created_at: String,
    pub bound_at: Option<String>,
    pub evidence_ready_at: Option<String>,
    pub updated_at: String,
    pub completed_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerificationLaunch {
    pub attempt: VerificationAttempt,
    pub run_token: String,
    pub environment: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArmFixVerificationInput {
    pub failure_id: FailureId,
    pub expected_failure_version: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CancelVerificationAttemptInput {
    pub attempt_id: VerificationAttemptId,
    pub expected_version: i64,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerificationSnapshot {
    pub id: VerificationSnapshotId,
    pub failure_id: FailureId,
    pub attempt_id: VerificationAttemptId,
    pub source_trace_id: String,
    pub schema_version: i64,
    pub captured_at: String,
    pub canonical: Value,
    pub digest_sha256: String,
    pub span_count: i64,
    pub payload_count: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutcomeResultValue {
    Passed,
    Failed,
    Inconclusive,
}

impl OutcomeResultValue {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Inconclusive => "inconclusive",
        }
    }

    pub fn from_stored(value: &str, id: &str) -> Result<Self, FailureServiceError> {
        match value {
            "passed" => Ok(Self::Passed),
            "failed" => Ok(Self::Failed),
            "inconclusive" => Ok(Self::Inconclusive),
            _ => Err(FailureServiceError::evidence_corrupt(
                "outcome_result",
                id,
                "stored outcome result is invalid",
            )),
        }
    }

    pub fn attempt_status(self) -> VerificationAttemptStatus {
        match self {
            Self::Passed => VerificationAttemptStatus::Passed,
            Self::Failed => VerificationAttemptStatus::Failed,
            Self::Inconclusive => VerificationAttemptStatus::Inconclusive,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationCompatibility {
    Current,
    StaleContract,
    StaleActualChange,
    StaleContractAndActualChange,
}

impl VerificationCompatibility {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Current => "current",
            Self::StaleContract => "stale_contract",
            Self::StaleActualChange => "stale_actual_change",
            Self::StaleContractAndActualChange => "stale_contract_and_actual_change",
        }
    }

    pub fn from_stored(value: &str, id: &str) -> Result<Self, FailureServiceError> {
        match value {
            "current" => Ok(Self::Current),
            "stale_contract" => Ok(Self::StaleContract),
            "stale_actual_change" => Ok(Self::StaleActualChange),
            "stale_contract_and_actual_change" => Ok(Self::StaleContractAndActualChange),
            _ => Err(FailureServiceError::evidence_corrupt(
                "outcome_result",
                id,
                "stored verification compatibility is invalid",
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutcomeResult {
    pub id: OutcomeResultId,
    pub failure_id: FailureId,
    pub attempt_id: VerificationAttemptId,
    pub contract_id: OutcomeContractId,
    pub contract_revision: i64,
    pub result: OutcomeResultValue,
    pub validator_kind: OutcomeContractType,
    pub validator: Value,
    pub evidence: Value,
    pub actor: MutationActor,
    pub evaluated_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FixedProof {
    pub id: FixedProofId,
    pub failure_id: FailureId,
    pub attempt_id: VerificationAttemptId,
    pub outcome_result_id: OutcomeResultId,
    pub failure_version: i64,
    pub actor: MutationActor,
    pub fixed_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegressionStatus {
    Active,
    Archived,
}

impl RegressionStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Archived => "archived",
        }
    }

    pub fn from_stored(value: &str, id: &str) -> Result<Self, FailureServiceError> {
        match value {
            "active" => Ok(Self::Active),
            "archived" => Ok(Self::Archived),
            _ => Err(FailureServiceError::evidence_corrupt(
                "regression",
                id,
                "stored regression status is invalid",
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegressionRecurrenceState {
    NotRun,
    Armed,
    Bound,
    AwaitingResult,
    Passed,
    Inconclusive,
    Cancelled,
    ControlFailed,
    RecurrenceDetected,
    FailedHistorical,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RegressionRecipeInput {
    pub name: String,
    pub instructions: String,
    pub entrypoint_ref: Option<String>,
    pub execution_owner: ExternalExecutionOwner,
    #[serde(default = "empty_object")]
    pub provenance: Value,
}

impl RegressionRecipeInput {
    pub fn validate(mut self) -> Result<Self, FailureServiceError> {
        self.name = normalize_required(&self.name, 500, "recipe.name")?;
        self.instructions = normalize_required(&self.instructions, 50_000, "recipe.instructions")?;
        self.entrypoint_ref =
            normalize_optional(self.entrypoint_ref, 2_000, "recipe.entrypointRef")?;
        if !self.provenance.is_object() {
            return Err(FailureServiceError::validation(
                "recipe.provenance",
                "must be a JSON object",
            ));
        }
        if serialized_len(&self.provenance, "recipe.provenance")? > MAX_EXTERNAL_METADATA_BYTES {
            return Err(FailureServiceError::validation(
                "recipe.provenance",
                "must be at most 16 KiB",
            ));
        }
        Ok(self)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegressionRecipeRevision {
    pub regression_id: RegressionId,
    pub revision: i64,
    pub name: String,
    pub instructions: String,
    pub entrypoint_ref: Option<String>,
    pub execution_owner: ExternalExecutionOwner,
    pub provenance: Value,
    pub actor: MutationActor,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailureRegression {
    pub id: RegressionId,
    pub failure_id: FailureId,
    pub source_attempt_id: VerificationAttemptId,
    pub source_outcome_result_id: OutcomeResultId,
    pub contract_id: OutcomeContractId,
    pub contract_revision: i64,
    pub actual_change_id: ActualChangeId,
    pub actual_change_revision: i64,
    pub original_snapshot_id: String,
    pub original_snapshot_digest: String,
    pub verification_snapshot_id: VerificationSnapshotId,
    pub current_recipe_revision: i64,
    pub status: RegressionStatus,
    pub version: i64,
    pub created_at: String,
    pub updated_at: String,
    pub recipes: Vec<RegressionRecipeRevision>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegressionRerunHistory {
    pub attempt: VerificationAttempt,
    pub outcome_result: Option<OutcomeResult>,
    pub compatibility: Option<VerificationCompatibility>,
    pub current_recipe: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailureRegressionDetail {
    pub regression: FailureRegression,
    pub recurrence_state: RegressionRecurrenceState,
    pub source_fixed_proof: FixedProof,
    pub source_outcome_result: OutcomeResult,
    pub history: Vec<RegressionRerunHistory>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GenerateRegressionInput {
    pub source_attempt_id: VerificationAttemptId,
    pub recipe: RegressionRecipeInput,
}

impl GenerateRegressionInput {
    pub fn validate(mut self) -> Result<Self, FailureServiceError> {
        self.recipe = self.recipe.validate()?;
        Ok(self)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReviseRegressionRecipeInput {
    pub regression_id: RegressionId,
    pub expected_version: i64,
    pub recipe: RegressionRecipeInput,
}

impl ReviseRegressionRecipeInput {
    pub fn validate(mut self) -> Result<Self, FailureServiceError> {
        if self.expected_version < 1 {
            return Err(FailureServiceError::validation(
                "expectedVersion",
                "must be at least 1",
            ));
        }
        self.recipe = self.recipe.validate()?;
        Ok(self)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArchiveRegressionInput {
    pub regression_id: RegressionId,
    pub expected_version: i64,
}

impl ArchiveRegressionInput {
    pub fn validate(self) -> Result<Self, FailureServiceError> {
        if self.expected_version < 1 {
            return Err(FailureServiceError::validation(
                "expectedVersion",
                "must be at least 1",
            ));
        }
        Ok(self)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StartRegressionRerunInput {
    pub regression_id: RegressionId,
    pub expected_version: i64,
}

impl StartRegressionRerunInput {
    pub fn validate(self) -> Result<Self, FailureServiceError> {
        if self.expected_version < 1 {
            return Err(FailureServiceError::validation(
                "expectedVersion",
                "must be at least 1",
            ));
        }
        Ok(self)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegressionLaunch {
    pub regression: FailureRegression,
    pub recipe: RegressionRecipeRevision,
    pub launch: VerificationLaunch,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SubmitHumanVerdictInput {
    pub attempt_id: VerificationAttemptId,
    pub expected_attempt_version: i64,
    pub verdict: OutcomeResultValue,
    pub notes: Option<String>,
}

impl SubmitHumanVerdictInput {
    pub fn validate(mut self) -> Result<Self, FailureServiceError> {
        if self.expected_attempt_version < 1 {
            return Err(FailureServiceError::validation(
                "expectedAttemptVersion",
                "must be at least 1",
            ));
        }
        self.notes = normalize_optional(self.notes, 10_000, "notes")?;
        Ok(self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExternalExecutionOwner {
    User,
    CodingAgent,
}

impl ExternalExecutionOwner {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::CodingAgent => "coding_agent",
        }
    }

    pub fn from_stored(value: &str, id: &str) -> Result<Self, FailureServiceError> {
        match value {
            "user" => Ok(Self::User),
            "coding_agent" => Ok(Self::CodingAgent),
            _ => Err(FailureServiceError::evidence_corrupt(
                "regression_recipe",
                id,
                "stored execution owner is invalid",
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExternalValidatorProvenance {
    pub execution_owner: ExternalExecutionOwner,
    pub producer: String,
    pub run_id: String,
    pub artifact_ref: String,
    pub observed_at: Option<String>,
    #[serde(default = "empty_object")]
    pub metadata: Value,
}

impl ExternalValidatorProvenance {
    fn validate(mut self) -> Result<Self, FailureServiceError> {
        self.producer = normalize_required(&self.producer, 200, "provenance.producer")?;
        self.run_id = normalize_required(&self.run_id, 500, "provenance.runId")?;
        self.artifact_ref =
            normalize_required(&self.artifact_ref, 2_000, "provenance.artifactRef")?;
        self.observed_at = self
            .observed_at
            .map(|value| {
                let value = normalize_required(&value, 100, "provenance.observedAt")?;
                DateTime::parse_from_rfc3339(&value)
                    .map(|timestamp| {
                        timestamp
                            .with_timezone(&Utc)
                            .to_rfc3339_opts(SecondsFormat::Millis, true)
                    })
                    .map_err(|_| {
                        FailureServiceError::validation(
                            "provenance.observedAt",
                            "must be an RFC3339 timestamp",
                        )
                    })
            })
            .transpose()?;
        if !self.metadata.is_object() {
            return Err(FailureServiceError::validation(
                "provenance.metadata",
                "must be a JSON object",
            ));
        }
        if serialized_len(&self.metadata, "provenance.metadata")? > MAX_EXTERNAL_METADATA_BYTES {
            return Err(FailureServiceError::validation(
                "provenance.metadata",
                "must be at most 16 KiB",
            ));
        }
        Ok(self)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "validatorKind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ExternalValidatorSubmission {
    DeterministicTest {
        result: OutcomeResultValue,
        #[serde(rename = "testRef")]
        test_ref: String,
        summary: String,
        #[serde(rename = "assertionRef")]
        assertion_ref: Option<String>,
        #[serde(rename = "exitCode")]
        exit_code: Option<i64>,
        provenance: ExternalValidatorProvenance,
    },
    StatePredicate {
        result: OutcomeResultValue,
        #[serde(rename = "stateRef")]
        state_ref: String,
        #[serde(rename = "assertionRef")]
        assertion_ref: String,
        summary: String,
        provenance: ExternalValidatorProvenance,
    },
    ProbabilisticJudge {
        model: String,
        scores: Vec<f64>,
        #[serde(rename = "inconclusiveReason")]
        inconclusive_reason: Option<String>,
        provenance: ExternalValidatorProvenance,
    },
}

impl ExternalValidatorSubmission {
    pub fn kind(&self) -> OutcomeContractType {
        match self {
            Self::DeterministicTest { .. } => OutcomeContractType::DeterministicTest,
            Self::StatePredicate { .. } => OutcomeContractType::StatePredicate,
            Self::ProbabilisticJudge { .. } => OutcomeContractType::ProbabilisticJudge,
        }
    }

    fn validate(self) -> Result<Self, FailureServiceError> {
        match self {
            Self::DeterministicTest {
                result,
                test_ref,
                summary,
                assertion_ref,
                exit_code,
                provenance,
            } => {
                let test_ref = normalize_required(&test_ref, 2_000, "submission.testRef")?;
                let summary = normalize_required(&summary, 2_000, "submission.summary")?;
                let assertion_ref =
                    normalize_optional(assertion_ref, 2_000, "submission.assertionRef")?;
                if exit_code.is_some_and(|code| i32::try_from(code).is_err()) {
                    return Err(FailureServiceError::validation(
                        "submission.exitCode",
                        "must fit a signed 32-bit process exit code",
                    ));
                }
                Ok(Self::DeterministicTest {
                    result,
                    test_ref,
                    summary,
                    assertion_ref,
                    exit_code,
                    provenance: provenance.validate()?,
                })
            }
            Self::StatePredicate {
                result,
                state_ref,
                assertion_ref,
                summary,
                provenance,
            } => Ok(Self::StatePredicate {
                result,
                state_ref: normalize_required(&state_ref, 2_000, "submission.stateRef")?,
                assertion_ref: normalize_required(
                    &assertion_ref,
                    2_000,
                    "submission.assertionRef",
                )?,
                summary: normalize_required(&summary, 2_000, "submission.summary")?,
                provenance: provenance.validate()?,
            }),
            Self::ProbabilisticJudge {
                model,
                scores,
                inconclusive_reason,
                provenance,
            } => {
                let model = normalize_required(&model, 500, "submission.model")?;
                if scores.len() > 100 {
                    return Err(FailureServiceError::validation(
                        "submission.scores",
                        "must contain at most 100 scores",
                    ));
                }
                if scores
                    .iter()
                    .any(|score| !score.is_finite() || !(0.0..=1.0).contains(score))
                {
                    return Err(FailureServiceError::validation(
                        "submission.scores",
                        "each score must be a finite number from 0 through 1",
                    ));
                }
                Ok(Self::ProbabilisticJudge {
                    model,
                    scores,
                    inconclusive_reason: normalize_optional(
                        inconclusive_reason,
                        2_000,
                        "submission.inconclusiveReason",
                    )?,
                    provenance: provenance.validate()?,
                })
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SubmitExternalValidatorResultInput {
    pub attempt_id: VerificationAttemptId,
    pub expected_attempt_version: i64,
    pub submission: ExternalValidatorSubmission,
}

impl SubmitExternalValidatorResultInput {
    pub fn validate(mut self) -> Result<Self, FailureServiceError> {
        if self.expected_attempt_version < 1 {
            return Err(FailureServiceError::validation(
                "expectedAttemptVersion",
                "must be at least 1",
            ));
        }
        self.submission = self.submission.validate()?;
        Ok(self)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EvaluateTracePredicateInput {
    pub attempt_id: VerificationAttemptId,
    pub expected_attempt_version: i64,
}

impl EvaluateTracePredicateInput {
    pub fn validate(self) -> Result<Self, FailureServiceError> {
        if self.expected_attempt_version < 1 {
            return Err(FailureServiceError::validation(
                "expectedAttemptVersion",
                "must be at least 1",
            ));
        }
        Ok(self)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerificationCompletion {
    pub attempt: VerificationAttempt,
    pub outcome_result: OutcomeResult,
    pub compatibility: VerificationCompatibility,
    pub fixed_proof: Option<FixedProof>,
    pub failure: Failure,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct VerificationBindRequest {
    pub protocol_version: i64,
    pub request_id: String,
    pub attempt_id: VerificationAttemptId,
    pub run_token: String,
    pub trace_id: String,
    pub runtime_span_id: String,
    pub sdk: VerificationSdkIdentity,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct VerificationCheckRequest {
    pub protocol_version: i64,
    pub attempt_id: VerificationAttemptId,
    pub trace_id: String,
    pub runtime_span_id: String,
    pub execution_model: VerificationExecutionModel,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct VerificationBindReceipt {
    pub protocol_version: i64,
    pub mode: String,
    pub attempt_id: VerificationAttemptId,
    pub purpose: VerificationPurpose,
    pub trace_id: String,
    pub root_span_id: String,
    pub boundary_checks_required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct VerificationCheckReceipt {
    pub protocol_version: i64,
    pub mode: String,
    pub attempt_id: VerificationAttemptId,
    pub purpose: VerificationPurpose,
    pub status: VerificationAttemptStatus,
    pub trace_id: String,
}

pub fn lowercase_trace_id(value: &str) -> bool {
    value.len() == 32
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
}

pub fn lowercase_span_id(value: &str) -> bool {
    value.len() == 16
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
}

fn validate_request_id(value: &str) -> Result<String, FailureServiceError> {
    let value = normalize_required(value, 120, "requestId")?;
    if value.len() < 32
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(FailureServiceError::validation(
            "requestId",
            "must be a high-entropy ASCII identifier",
        ));
    }
    Ok(value)
}

impl VerificationBindRequest {
    pub fn validate(mut self) -> Result<Self, FailureServiceError> {
        if self.protocol_version != VERIFICATION_PROTOCOL_VERSION {
            return Err(FailureServiceError::sdk_incompatible(
                self.attempt_id.as_str(),
                "verification protocol version is unsupported",
            ));
        }
        self.request_id = validate_request_id(&self.request_id)?;
        if self.run_token.len() != 43
            || !self
                .run_token
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        {
            return Err(FailureServiceError::verification_conflict(
                self.attempt_id.as_str(),
                "run_token_invalid",
            ));
        }
        if !lowercase_trace_id(&self.trace_id) {
            return Err(FailureServiceError::validation(
                "traceId",
                "must be 32 lowercase hexadecimal characters",
            ));
        }
        if !lowercase_span_id(&self.runtime_span_id) {
            return Err(FailureServiceError::validation(
                "runtimeSpanId",
                "must be 16 lowercase hexadecimal characters",
            ));
        }
        self.sdk = self.sdk.validate()?;
        Ok(self)
    }
}

impl VerificationCheckRequest {
    pub fn validate(self) -> Result<Self, FailureServiceError> {
        if self.protocol_version != VERIFICATION_PROTOCOL_VERSION {
            return Err(FailureServiceError::sdk_incompatible(
                self.attempt_id.as_str(),
                "verification protocol version is unsupported",
            ));
        }
        if !lowercase_trace_id(&self.trace_id) {
            return Err(FailureServiceError::validation(
                "traceId",
                "must be 32 lowercase hexadecimal characters",
            ));
        }
        if !lowercase_span_id(&self.runtime_span_id) {
            return Err(FailureServiceError::validation(
                "runtimeSpanId",
                "must be 16 lowercase hexadecimal characters",
            ));
        }
        Ok(self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutcomeContractType {
    DeterministicTest,
    TracePredicate,
    StatePredicate,
    HumanVerdict,
    ProbabilisticJudge,
}

impl OutcomeContractType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DeterministicTest => "deterministic_test",
            Self::TracePredicate => "trace_predicate",
            Self::StatePredicate => "state_predicate",
            Self::HumanVerdict => "human_verdict",
            Self::ProbabilisticJudge => "probabilistic_judge",
        }
    }

    pub fn from_stored(value: &str, id: &str) -> Result<Self, FailureServiceError> {
        match value {
            "deterministic_test" => Ok(Self::DeterministicTest),
            "trace_predicate" => Ok(Self::TracePredicate),
            "state_predicate" => Ok(Self::StatePredicate),
            "human_verdict" => Ok(Self::HumanVerdict),
            "probabilistic_judge" => Ok(Self::ProbabilisticJudge),
            _ => Err(FailureServiceError::evidence_corrupt(
                "outcome_contract_revision",
                id,
                "stored contract type is invalid",
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActualChangeType {
    Source,
    Prompt,
    Schema,
    Tool,
    Model,
    Policy,
    Other,
}

impl ActualChangeType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Source => "source",
            Self::Prompt => "prompt",
            Self::Schema => "schema",
            Self::Tool => "tool",
            Self::Model => "model",
            Self::Policy => "policy",
            Self::Other => "other",
        }
    }

    pub fn from_stored(value: &str, id: &str) -> Result<Self, FailureServiceError> {
        match value {
            "source" => Ok(Self::Source),
            "prompt" => Ok(Self::Prompt),
            "schema" => Ok(Self::Schema),
            "tool" => Ok(Self::Tool),
            "model" => Ok(Self::Model),
            "policy" => Ok(Self::Policy),
            "other" => Ok(Self::Other),
            _ => Err(FailureServiceError::evidence_corrupt(
                "actual_change_revision",
                id,
                "stored change type is invalid",
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutcomeContractRevision {
    pub contract_id: OutcomeContractId,
    pub revision: i64,
    pub intended_behavior: String,
    pub contract_type: OutcomeContractType,
    pub definition_version: i64,
    pub definition: Value,
    pub author: MutationActor,
    pub provenance: Value,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutcomeContract {
    pub id: OutcomeContractId,
    pub failure_id: FailureId,
    pub current_revision: i64,
    pub version: i64,
    pub created_at: String,
    pub updated_at: String,
    pub revisions: Vec<OutcomeContractRevision>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActualChangeRevision {
    pub actual_change_id: ActualChangeId,
    pub revision: i64,
    pub change_type: ActualChangeType,
    pub summary: String,
    pub details: Option<String>,
    pub reference: String,
    pub revision_ref: Option<String>,
    pub digest_sha256: Option<String>,
    pub author: MutationActor,
    pub provenance: Value,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActualChange {
    pub id: ActualChangeId,
    pub failure_id: FailureId,
    pub current_revision: i64,
    pub version: i64,
    pub created_at: String,
    pub updated_at: String,
    pub revisions: Vec<ActualChangeRevision>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerificationSetup {
    pub failure_id: FailureId,
    pub outcome_contract: Option<OutcomeContract>,
    pub actual_change: Option<ActualChange>,
    pub ready_to_arm: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PutOutcomeContractInput {
    pub failure_id: FailureId,
    pub expected_version: Option<i64>,
    pub intended_behavior: String,
    pub contract_type: OutcomeContractType,
    #[serde(default = "definition_version_one")]
    pub definition_version: i64,
    pub definition: Value,
    #[serde(default = "empty_object")]
    pub provenance: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PutActualChangeInput {
    pub failure_id: FailureId,
    pub expected_version: Option<i64>,
    pub change_type: ActualChangeType,
    pub summary: String,
    pub details: Option<String>,
    pub reference: String,
    pub revision_ref: Option<String>,
    pub digest_sha256: Option<String>,
    #[serde(default = "empty_object")]
    pub provenance: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerificationMutationResult<T> {
    pub value: T,
    pub activity: Option<ActivityRevision>,
}

fn definition_version_one() -> i64 {
    1
}

fn empty_object() -> Value {
    Value::Object(serde_json::Map::new())
}

fn serialized_len(value: &Value, field: &str) -> Result<usize, FailureServiceError> {
    serde_json::to_vec(value)
        .map(|bytes| bytes.len())
        .map_err(|_| FailureServiceError::invalid_definition(field, "must be valid JSON"))
}

fn validate_object(
    value: Value,
    field: &str,
    max_bytes: usize,
) -> Result<Value, FailureServiceError> {
    if !value.is_object() {
        return Err(FailureServiceError::invalid_definition(
            field,
            "must be a JSON object",
        ));
    }
    if serialized_len(&value, field)? > max_bytes {
        return Err(FailureServiceError::invalid_definition(
            field,
            "is larger than 64 KiB",
        ));
    }
    Ok(value)
}

fn parse_definition<T: DeserializeOwned>(
    value: Value,
    field: &str,
) -> Result<T, FailureServiceError> {
    serde_json::from_value(value).map_err(|_| {
        FailureServiceError::invalid_definition(field, "does not match definition version 1")
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct DeterministicTestDefinition {
    pub(crate) test_ref: String,
    pub(crate) instructions: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct StatePredicateDefinition {
    pub(crate) state_ref: String,
    pub(crate) expression: String,
    pub(crate) instructions: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct HumanVerdictDefinition {
    pub(crate) instructions: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ProbabilisticJudgeDefinition {
    pub(crate) model: String,
    pub(crate) rubric: String,
    pub(crate) threshold: f64,
    pub(crate) samples: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct TracePredicateDefinition {
    pub(crate) subject: String,
    pub(crate) selector: TracePredicateSelector,
    pub(crate) operator: String,
    pub(crate) expected: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct TracePredicateSelector {
    pub(crate) attribute: String,
}

fn validate_definition(
    contract_type: OutcomeContractType,
    definition: Value,
) -> Result<Value, FailureServiceError> {
    let definition = validate_object(definition, "definition", MAX_DEFINITION_BYTES)?;
    match contract_type {
        OutcomeContractType::DeterministicTest => {
            let parsed: DeterministicTestDefinition =
                parse_definition(definition.clone(), "definition")?;
            normalize_required(&parsed.test_ref, 2_000, "definition.testRef")
                .map_err(FailureServiceError::invalid_definition_from)?;
            normalize_optional(parsed.instructions, 10_000, "definition.instructions")
                .map_err(FailureServiceError::invalid_definition_from)?;
        }
        OutcomeContractType::TracePredicate => {
            let parsed: TracePredicateDefinition =
                parse_definition(definition.clone(), "definition")?;
            if parsed.subject != "trace" {
                return Err(FailureServiceError::invalid_definition(
                    "definition.subject",
                    "must be trace in definition version 1",
                ));
            }
            normalize_required(
                &parsed.selector.attribute,
                500,
                "definition.selector.attribute",
            )
            .map_err(FailureServiceError::invalid_definition_from)?;
            let exists_operator = matches!(parsed.operator.as_str(), "exists" | "not_exists");
            let numeric_operator = matches!(parsed.operator.as_str(), "gte" | "gt" | "lte" | "lt");
            if !matches!(
                parsed.operator.as_str(),
                "eq" | "ne" | "exists" | "not_exists" | "contains" | "gte" | "gt" | "lte" | "lt"
            ) {
                return Err(FailureServiceError::invalid_definition(
                    "definition.operator",
                    "is not supported by trace predicate version 1",
                ));
            }
            match parsed.expected {
                None if !exists_operator => {
                    return Err(FailureServiceError::invalid_definition(
                        "definition.expected",
                        "is required for this operator",
                    ))
                }
                Some(_) if exists_operator => {
                    return Err(FailureServiceError::invalid_definition(
                        "definition.expected",
                        "must be omitted for existence operators",
                    ))
                }
                Some(Value::String(value))
                    if parsed.operator == "contains" && !value.is_empty() => {}
                Some(Value::Number(number))
                    if numeric_operator
                        && number.as_f64().is_some_and(|value| value.is_finite()) => {}
                Some(Value::String(_) | Value::Bool(_) | Value::Number(_))
                    if matches!(parsed.operator.as_str(), "eq" | "ne") => {}
                Some(_) => {
                    return Err(FailureServiceError::invalid_definition(
                        "definition.expected",
                        match parsed.operator.as_str() {
                            "contains" => "must be a string for contains",
                            "gte" | "gt" | "lte" | "lt" => {
                                "must be a finite number for numeric comparison"
                            }
                            _ => "must be a non-null string, boolean, or finite number",
                        },
                    ))
                }
                None => {}
            }
        }
        OutcomeContractType::StatePredicate => {
            let parsed: StatePredicateDefinition =
                parse_definition(definition.clone(), "definition")?;
            normalize_required(&parsed.state_ref, 2_000, "definition.stateRef")
                .map_err(FailureServiceError::invalid_definition_from)?;
            normalize_required(&parsed.expression, 10_000, "definition.expression")
                .map_err(FailureServiceError::invalid_definition_from)?;
            normalize_optional(parsed.instructions, 10_000, "definition.instructions")
                .map_err(FailureServiceError::invalid_definition_from)?;
        }
        OutcomeContractType::HumanVerdict => {
            let parsed: HumanVerdictDefinition =
                parse_definition(definition.clone(), "definition")?;
            normalize_required(&parsed.instructions, 10_000, "definition.instructions")
                .map_err(FailureServiceError::invalid_definition_from)?;
        }
        OutcomeContractType::ProbabilisticJudge => {
            let parsed: ProbabilisticJudgeDefinition =
                parse_definition(definition.clone(), "definition")?;
            normalize_required(&parsed.model, 500, "definition.model")
                .map_err(FailureServiceError::invalid_definition_from)?;
            normalize_required(&parsed.rubric, 20_000, "definition.rubric")
                .map_err(FailureServiceError::invalid_definition_from)?;
            if !parsed.threshold.is_finite() || !(0.0..=1.0).contains(&parsed.threshold) {
                return Err(FailureServiceError::invalid_definition(
                    "definition.threshold",
                    "must be a finite number from 0 through 1",
                ));
            }
            if !(1..=100).contains(&parsed.samples) {
                return Err(FailureServiceError::invalid_definition(
                    "definition.samples",
                    "must be an integer from 1 through 100",
                ));
            }
        }
    }
    Ok(definition)
}

impl PutOutcomeContractInput {
    pub fn validate(mut self) -> Result<Self, FailureServiceError> {
        if let Some(expected_version) = self.expected_version {
            if expected_version < 1 {
                return Err(FailureServiceError::validation(
                    "expectedVersion",
                    "must be at least 1",
                ));
            }
        }
        self.intended_behavior =
            normalize_required(&self.intended_behavior, 50_000, "intendedBehavior")?;
        if self.definition_version != 1 {
            return Err(FailureServiceError::invalid_definition(
                "definitionVersion",
                "must be 1",
            ));
        }
        self.definition = validate_definition(self.contract_type, self.definition)?;
        self.provenance = validate_object(self.provenance, "provenance", MAX_PROVENANCE_BYTES)?;
        Ok(self)
    }
}

impl PutActualChangeInput {
    pub fn validate(mut self) -> Result<Self, FailureServiceError> {
        if let Some(expected_version) = self.expected_version {
            if expected_version < 1 {
                return Err(FailureServiceError::validation(
                    "expectedVersion",
                    "must be at least 1",
                ));
            }
        }
        self.summary = normalize_required(&self.summary, 500, "summary")?;
        self.details = normalize_optional(self.details, 50_000, "details")?;
        self.reference = normalize_required(&self.reference, 2_000, "reference")?;
        self.revision_ref = normalize_optional(self.revision_ref, 500, "revisionRef")?;
        self.digest_sha256 = self
            .digest_sha256
            .map(|digest| {
                let normalized = digest.trim().to_ascii_lowercase();
                if normalized.len() != 64
                    || normalized.bytes().any(|byte| !byte.is_ascii_hexdigit())
                {
                    return Err(FailureServiceError::invalid_definition(
                        "digestSha256",
                        "must be a lowercase SHA-256 digest",
                    ));
                }
                Ok(normalized)
            })
            .transpose()?;
        self.provenance = validate_object(self.provenance, "provenance", MAX_PROVENANCE_BYTES)?;
        Ok(self)
    }
}

impl FailureServiceError {
    fn invalid_definition_from(error: FailureServiceError) -> Self {
        let (field, reason) = error
            .details
            .as_ref()
            .and_then(Value::as_object)
            .map(|details| {
                (
                    details
                        .get("field")
                        .and_then(Value::as_str)
                        .unwrap_or("definition"),
                    details
                        .get("reason")
                        .and_then(Value::as_str)
                        .unwrap_or("is invalid"),
                )
            })
            .unwrap_or(("definition", "is invalid"));
        Self::invalid_definition(field, reason)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::failures::{ActorKind, FailureErrorCode};

    fn failure_id() -> FailureId {
        FailureId::generate()
    }

    fn outcome(contract_type: OutcomeContractType, definition: Value) -> PutOutcomeContractInput {
        PutOutcomeContractInput {
            failure_id: failure_id(),
            expected_version: None,
            intended_behavior: "The original scenario succeeds".into(),
            contract_type,
            definition_version: 1,
            definition,
            provenance: json!({"source":"user"}),
        }
    }

    fn external_provenance() -> ExternalValidatorProvenance {
        ExternalValidatorProvenance {
            execution_owner: ExternalExecutionOwner::CodingAgent,
            producer: "  pytest  ".into(),
            run_id: " run-123 ".into(),
            artifact_ref: " artifacts/junit.xml ".into(),
            observed_at: Some("2026-07-26T06:30:00+00:00".into()),
            metadata: json!({"suite":"destination"}),
        }
    }

    #[test]
    fn strict_ids_round_trip_and_reject_noncanonical_values() {
        let contract = OutcomeContractId::generate();
        assert_eq!(
            OutcomeContractId::parse(contract.to_string()).unwrap(),
            contract
        );
        assert!(OutcomeContractId::parse("outcome_contract_BAD").is_err());
        let change = ActualChangeId::generate();
        assert_eq!(ActualChangeId::parse(change.to_string()).unwrap(), change);
        let result = OutcomeResultId::generate();
        assert_eq!(OutcomeResultId::parse(result.to_string()).unwrap(), result);
        let proof = FixedProofId::generate();
        assert_eq!(FixedProofId::parse(proof.to_string()).unwrap(), proof);
    }

    #[test]
    fn all_definition_v1_shapes_validate() {
        assert!(outcome(
            OutcomeContractType::DeterministicTest,
            json!({"testRef":"tests/test_fix.py::test_fixed"})
        )
        .validate()
        .is_ok());
        assert!(outcome(
            OutcomeContractType::TracePredicate,
            json!({
                "subject":"trace",
                "selector":{"attribute":"app.count"},
                "operator":"gte",
                "expected":1
            })
        )
        .validate()
        .is_ok());
        assert!(outcome(
            OutcomeContractType::StatePredicate,
            json!({"stateRef":"orders/latest","expression":"status == 'confirmed'"})
        )
        .validate()
        .is_ok());
        assert!(outcome(
            OutcomeContractType::HumanVerdict,
            json!({"instructions":"Confirm the response is useful"})
        )
        .validate()
        .is_ok());
        assert!(outcome(
            OutcomeContractType::ProbabilisticJudge,
            json!({"model":"provider/model","rubric":"Score usefulness","threshold":0.8,"samples":3})
        )
        .validate()
        .is_ok());
    }

    #[test]
    fn definition_v1_is_closed_and_bounded() {
        let unknown = outcome(
            OutcomeContractType::HumanVerdict,
            json!({"instructions":"Confirm it","command":"rm -rf something"}),
        )
        .validate()
        .unwrap_err();
        assert_eq!(unknown.code, FailureErrorCode::InvalidDefinition);

        let invalid_trace = outcome(
            OutcomeContractType::TracePredicate,
            json!({
                "subject":"trace",
                "selector":{"attribute":"app.count"},
                "operator":"exists",
                "expected":1
            }),
        )
        .validate()
        .unwrap_err();
        assert_eq!(invalid_trace.code, FailureErrorCode::InvalidDefinition);
        for (operator, expected) in [
            ("contains", json!(1)),
            ("contains", json!("")),
            ("gte", json!("1")),
            ("eq", Value::Null),
        ] {
            let invalid = outcome(
                OutcomeContractType::TracePredicate,
                json!({
                    "subject":"trace",
                    "selector":{"attribute":"app.count"},
                    "operator":operator,
                    "expected":expected
                }),
            )
            .validate()
            .unwrap_err();
            assert_eq!(invalid.code, FailureErrorCode::InvalidDefinition);
        }

        let invalid_judge = outcome(
            OutcomeContractType::ProbabilisticJudge,
            json!({"model":"m","rubric":"r","threshold":1.1,"samples":0}),
        )
        .validate()
        .unwrap_err();
        assert_eq!(invalid_judge.code, FailureErrorCode::InvalidDefinition);
    }

    #[test]
    fn actual_change_normalizes_and_validates_digest() {
        let input = PutActualChangeInput {
            failure_id: failure_id(),
            expected_version: None,
            change_type: ActualChangeType::Schema,
            summary: "  Require country_code  ".into(),
            details: None,
            reference: " schema/destination.json ".into(),
            revision_ref: Some(" commit-123 ".into()),
            digest_sha256: Some("A".repeat(64)),
            provenance: json!({}),
        }
        .validate()
        .unwrap();
        assert_eq!(input.summary, "Require country_code");
        assert_eq!(input.reference, "schema/destination.json");
        assert_eq!(input.digest_sha256, Some("a".repeat(64)));
    }

    #[test]
    fn trusted_actor_kind_remains_closed() {
        let actor = MutationActor {
            kind: ActorKind::DesktopUser,
            label: "Desktop user".into(),
        };
        assert!(actor.validate().is_ok());
    }

    #[test]
    fn human_verdict_input_is_closed_and_bounded() {
        let input = SubmitHumanVerdictInput {
            attempt_id: VerificationAttemptId::generate(),
            expected_attempt_version: 1,
            verdict: OutcomeResultValue::Passed,
            notes: Some("  Confirmed in the original workflow.  ".into()),
        }
        .validate()
        .unwrap();
        assert_eq!(
            input.notes.as_deref(),
            Some("Confirmed in the original workflow.")
        );
        let invalid = SubmitHumanVerdictInput {
            attempt_id: VerificationAttemptId::generate(),
            expected_attempt_version: 0,
            verdict: OutcomeResultValue::Failed,
            notes: None,
        }
        .validate()
        .unwrap_err();
        assert_eq!(invalid.code, FailureErrorCode::ValidationError);
    }

    #[test]
    fn external_validator_inputs_are_closed_normalized_and_bounded() {
        let input = SubmitExternalValidatorResultInput {
            attempt_id: VerificationAttemptId::generate(),
            expected_attempt_version: 2,
            submission: ExternalValidatorSubmission::DeterministicTest {
                result: OutcomeResultValue::Passed,
                test_ref: " tests/test_fix.py::test_fixed ".into(),
                summary: " Original project test passed. ".into(),
                assertion_ref: Some(" assertion:test_fixed ".into()),
                exit_code: Some(0),
                provenance: external_provenance(),
            },
        }
        .validate()
        .unwrap();
        let ExternalValidatorSubmission::DeterministicTest {
            test_ref,
            summary,
            provenance,
            ..
        } = input.submission
        else {
            panic!("expected deterministic test");
        };
        assert_eq!(test_ref, "tests/test_fix.py::test_fixed");
        assert_eq!(summary, "Original project test passed.");
        assert_eq!(provenance.producer, "pytest");
        assert_eq!(
            provenance.observed_at.as_deref(),
            Some("2026-07-26T06:30:00.000Z")
        );

        let invalid_score = SubmitExternalValidatorResultInput {
            attempt_id: VerificationAttemptId::generate(),
            expected_attempt_version: 1,
            submission: ExternalValidatorSubmission::ProbabilisticJudge {
                model: "provider/model".into(),
                scores: vec![1.1],
                inconclusive_reason: None,
                provenance: external_provenance(),
            },
        }
        .validate()
        .unwrap_err();
        assert_eq!(invalid_score.code, FailureErrorCode::ValidationError);

        let unknown = serde_json::from_value::<SubmitExternalValidatorResultInput>(json!({
            "attemptId": VerificationAttemptId::generate().as_str(),
            "expectedAttemptVersion": 1,
            "submission": {
                "validatorKind": "state_predicate",
                "result": "passed",
                "stateRef": "orders/latest",
                "assertionRef": "artifact://assertion",
                "summary": "State matched",
                "command": "run-state-check",
                "provenance": {
                    "executionOwner": "user",
                    "producer": "state-adapter",
                    "runId": "run-1",
                    "artifactRef": "artifact://state"
                }
            }
        }));
        assert!(unknown.is_err());
    }

    #[test]
    fn regression_recipe_is_closed_normalized_and_bounded() {
        let recipe = RegressionRecipeInput {
            name: "  Destination stays populated  ".into(),
            instructions: "  Invoke the project-owned scenario.  ".into(),
            entrypoint_ref: Some(" tests/regression/destination ".into()),
            execution_owner: ExternalExecutionOwner::CodingAgent,
            provenance: json!({"source":"desktop"}),
        }
        .validate()
        .unwrap();
        assert_eq!(recipe.name, "Destination stays populated");
        assert_eq!(recipe.instructions, "Invoke the project-owned scenario.");
        assert_eq!(
            recipe.entrypoint_ref.as_deref(),
            Some("tests/regression/destination")
        );

        let empty = RegressionRecipeInput {
            name: " ".into(),
            instructions: "Run it".into(),
            entrypoint_ref: None,
            execution_owner: ExternalExecutionOwner::User,
            provenance: json!({}),
        }
        .validate()
        .unwrap_err();
        assert_eq!(empty.code, FailureErrorCode::ValidationError);

        let oversized = RegressionRecipeInput {
            name: "Recipe".into(),
            instructions: "Run it".into(),
            entrypoint_ref: None,
            execution_owner: ExternalExecutionOwner::User,
            provenance: json!({"payload":"x".repeat(MAX_EXTERNAL_METADATA_BYTES)}),
        }
        .validate()
        .unwrap_err();
        assert_eq!(oversized.code, FailureErrorCode::ValidationError);

        let unknown = serde_json::from_value::<RegressionRecipeInput>(json!({
            "name":"Recipe",
            "instructions":"Run it",
            "entrypointRef":null,
            "executionOwner":"user",
            "provenance":{},
            "command":"pytest"
        }));
        assert!(unknown.is_err());
    }

    #[test]
    fn trace_evaluation_input_rejects_an_invalid_version() {
        let error = EvaluateTracePredicateInput {
            attempt_id: VerificationAttemptId::generate(),
            expected_attempt_version: 0,
        }
        .validate()
        .unwrap_err();
        assert_eq!(error.code, FailureErrorCode::ValidationError);
    }
}
