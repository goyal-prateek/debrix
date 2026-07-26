//! Shared FW v3 verification-setup use cases.

use crate::db::Db;
use crate::failures::{FailureId, FailureServiceError, MutationActor};
use crate::payloads::BlobStore;
use crate::verification::{
    ActualChange, ArchiveRegressionInput, ArmFixVerificationInput, CancelVerificationAttemptInput,
    EvaluateTracePredicateInput, FailureRegressionDetail, FixedProof, GenerateRegressionInput,
    OutcomeContract, OutcomeResult, PutActualChangeInput, PutOutcomeContractInput, RegressionId,
    RegressionLaunch, ReviseRegressionRecipeInput, StartRegressionRerunInput,
    SubmitExternalValidatorResultInput, SubmitHumanVerdictInput, VerificationAttempt,
    VerificationAttemptId, VerificationBindReceipt, VerificationBindRequest,
    VerificationCheckReceipt, VerificationCheckRequest, VerificationCompletion, VerificationLaunch,
    VerificationMutationResult, VerificationSetup, VerificationSnapshot,
};

pub fn get_setup(
    db: &Db,
    failure_id: &FailureId,
) -> Result<VerificationSetup, FailureServiceError> {
    db.get_verification_setup_record(failure_id)
}

pub fn get_outcome_contract(
    db: &Db,
    failure_id: &FailureId,
) -> Result<Option<OutcomeContract>, FailureServiceError> {
    db.get_outcome_contract_record(failure_id)
}

pub fn put_outcome_contract(
    db: &Db,
    input: PutOutcomeContractInput,
    actor: MutationActor,
) -> Result<VerificationMutationResult<OutcomeContract>, FailureServiceError> {
    db.put_outcome_contract_record(input, actor)
}

pub fn get_actual_change(
    db: &Db,
    failure_id: &FailureId,
) -> Result<Option<ActualChange>, FailureServiceError> {
    db.get_actual_change_record(failure_id)
}

pub fn put_actual_change(
    db: &Db,
    input: PutActualChangeInput,
    actor: MutationActor,
) -> Result<VerificationMutationResult<ActualChange>, FailureServiceError> {
    db.put_actual_change_record(input, actor)
}

pub fn arm_fix(
    db: &Db,
    input: ArmFixVerificationInput,
    actor: MutationActor,
) -> Result<VerificationLaunch, FailureServiceError> {
    db.arm_fix_verification_record(input, actor)
}

pub fn get_attempt(
    db: &Db,
    attempt_id: &VerificationAttemptId,
) -> Result<Option<VerificationAttempt>, FailureServiceError> {
    db.get_verification_attempt_record(attempt_id)
}

pub fn list_attempts(
    db: &Db,
    failure_id: &FailureId,
) -> Result<Vec<VerificationAttempt>, FailureServiceError> {
    db.list_verification_attempts_record(failure_id)
}

pub fn cancel_attempt(
    db: &Db,
    input: CancelVerificationAttemptInput,
    actor: MutationActor,
) -> Result<VerificationAttempt, FailureServiceError> {
    db.cancel_verification_attempt_record(input, actor)
}

pub fn bind(
    db: &Db,
    input: VerificationBindRequest,
    actor: MutationActor,
) -> Result<VerificationBindReceipt, FailureServiceError> {
    db.bind_verification_record(input, actor)
}

pub fn check(
    db: &Db,
    input: VerificationCheckRequest,
) -> Result<VerificationCheckReceipt, FailureServiceError> {
    db.check_verification_record(input)
}

pub fn recover(db: &Db, actor: MutationActor) -> Result<usize, FailureServiceError> {
    db.recover_verification_attempts_record(actor)
}

pub fn finalize_ready_attempts(
    db: &Db,
    blobs: &BlobStore,
    actor: MutationActor,
) -> Result<usize, FailureServiceError> {
    db.finalize_ready_verification_attempts_record(blobs, actor)
}

pub fn get_snapshot(
    db: &Db,
    attempt_id: &VerificationAttemptId,
) -> Result<Option<VerificationSnapshot>, FailureServiceError> {
    db.get_verification_snapshot_record(attempt_id)
}

pub fn get_outcome_result(
    db: &Db,
    attempt_id: &VerificationAttemptId,
) -> Result<Option<OutcomeResult>, FailureServiceError> {
    db.get_outcome_result_record(attempt_id)
}

pub fn get_latest_fixed_proof(
    db: &Db,
    failure_id: &FailureId,
) -> Result<Option<FixedProof>, FailureServiceError> {
    db.get_latest_fixed_proof_record(failure_id)
}

pub fn get_completion(
    db: &Db,
    attempt_id: &VerificationAttemptId,
) -> Result<Option<VerificationCompletion>, FailureServiceError> {
    db.get_verification_completion_record(attempt_id)
}

pub fn submit_human_verdict(
    db: &Db,
    input: SubmitHumanVerdictInput,
    actor: MutationActor,
) -> Result<VerificationCompletion, FailureServiceError> {
    db.submit_human_verdict_record(input, actor)
}

pub fn submit_external_validator_result(
    db: &Db,
    input: SubmitExternalValidatorResultInput,
    actor: MutationActor,
) -> Result<VerificationCompletion, FailureServiceError> {
    db.submit_external_validator_result_record(input, actor)
}

pub fn evaluate_trace_predicate(
    db: &Db,
    input: EvaluateTracePredicateInput,
    actor: MutationActor,
) -> Result<VerificationCompletion, FailureServiceError> {
    db.evaluate_trace_predicate_record(input, actor)
}

pub fn generate_regression(
    db: &Db,
    input: GenerateRegressionInput,
    actor: MutationActor,
) -> Result<FailureRegressionDetail, FailureServiceError> {
    db.generate_regression_record(input, actor)
}

pub fn revise_regression_recipe(
    db: &Db,
    input: ReviseRegressionRecipeInput,
    actor: MutationActor,
) -> Result<FailureRegressionDetail, FailureServiceError> {
    db.revise_regression_recipe_record(input, actor)
}

pub fn archive_regression(
    db: &Db,
    input: ArchiveRegressionInput,
    actor: MutationActor,
) -> Result<FailureRegressionDetail, FailureServiceError> {
    db.archive_regression_record(input, actor)
}

pub fn start_regression_rerun(
    db: &Db,
    input: StartRegressionRerunInput,
    actor: MutationActor,
) -> Result<RegressionLaunch, FailureServiceError> {
    db.start_regression_rerun_record(input, actor)
}

pub fn get_regression(
    db: &Db,
    regression_id: &RegressionId,
) -> Result<Option<FailureRegressionDetail>, FailureServiceError> {
    db.get_regression_record(regression_id)
}

pub fn list_regressions(
    db: &Db,
    failure_id: &FailureId,
) -> Result<Vec<FailureRegressionDetail>, FailureServiceError> {
    db.list_regressions_record(failure_id)
}
