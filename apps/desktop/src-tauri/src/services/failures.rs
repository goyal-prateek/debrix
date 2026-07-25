//! Shared private Failure use-cases. Tauri and MCP adapters are added later.

use crate::db::reproductions::{prepare_failure_reproduction, preview_from_prepared};
use crate::db::Db;
use crate::failures::*;
use crate::payloads::BlobStore;

pub fn promote_trace(
    db: &Db,
    blobs: &BlobStore,
    input: PromoteTraceInput,
    actor: MutationActor,
) -> Result<PromoteTraceResult, FailureServiceError> {
    db.promote_trace_to_failure(blobs, input, actor.validate()?)
}

pub fn get_failure(
    db: &Db,
    blobs: &BlobStore,
    failure_id: &FailureId,
) -> Result<FailureDetail, FailureServiceError> {
    db.get_failure_detail(blobs, failure_id)
}

pub fn get_failure_payload_chunk(
    db: &Db,
    blobs: &BlobStore,
    input: FailurePayloadChunkInput,
) -> Result<FailurePayloadChunk, FailureServiceError> {
    db.get_failure_payload_chunk(blobs, input)
}

pub fn get_failure_for_trace(
    db: &Db,
    trace_id: &str,
) -> Result<Option<Failure>, FailureServiceError> {
    db.get_failure_for_source_trace(trace_id)
}

pub fn list_failures(
    db: &Db,
    input: ListFailuresInput,
) -> Result<ListFailuresPage, FailureServiceError> {
    db.list_failure_summaries(input)
}

pub fn update_failure(
    db: &Db,
    input: UpdateFailureInput,
    actor: MutationActor,
) -> Result<FailureMutationResult<Failure>, FailureServiceError> {
    db.update_failure_record(input, actor.validate()?)
}

pub fn delete_failure(
    db: &Db,
    blobs: &BlobStore,
    input: DeleteFailureInput,
    actor: MutationActor,
) -> Result<DeleteResult, FailureServiceError> {
    let _ = actor.validate()?;
    let orphaned = db.delete_failure_aggregate(input)?;
    for sha in orphaned {
        if let Err(error) = blobs.delete_file(&sha) {
            eprintln!("[debrix/failures] deferred orphan cleanup: {error}");
        }
    }
    Ok(DeleteResult { deleted: true })
}

pub fn create_note(
    db: &Db,
    input: CreateNoteInput,
    actor: MutationActor,
) -> Result<FailureMutationResult<FailureNote>, FailureServiceError> {
    db.create_failure_note(input, actor.validate()?)
}

pub fn update_note(
    db: &Db,
    input: UpdateNoteInput,
    actor: MutationActor,
) -> Result<FailureMutationResult<FailureNote>, FailureServiceError> {
    db.update_failure_note(input, actor.validate()?)
}

pub fn delete_note(
    db: &Db,
    input: DeleteArtifactInput,
    actor: MutationActor,
) -> Result<FailureMutationResult<DeleteResult>, FailureServiceError> {
    db.delete_failure_note(input, actor.validate()?)
}

pub fn create_hypothesis(
    db: &Db,
    input: CreateHypothesisInput,
    actor: MutationActor,
) -> Result<FailureMutationResult<FailureHypothesis>, FailureServiceError> {
    db.create_failure_hypothesis(input, actor.validate()?)
}

pub fn update_hypothesis(
    db: &Db,
    input: UpdateHypothesisInput,
    actor: MutationActor,
) -> Result<FailureMutationResult<FailureHypothesis>, FailureServiceError> {
    db.update_failure_hypothesis(input, actor.validate()?)
}

pub fn delete_hypothesis(
    db: &Db,
    input: DeleteArtifactInput,
    actor: MutationActor,
) -> Result<FailureMutationResult<DeleteResult>, FailureServiceError> {
    db.delete_failure_hypothesis(input, actor.validate()?)
}

pub fn create_experiment_plan(
    db: &Db,
    input: CreateExperimentPlanInput,
    actor: MutationActor,
) -> Result<FailureMutationResult<FailureExperimentPlan>, FailureServiceError> {
    db.create_failure_experiment_plan(input, actor.validate()?)
}

pub fn update_experiment_plan(
    db: &Db,
    input: UpdateExperimentPlanInput,
    actor: MutationActor,
) -> Result<FailureMutationResult<FailureExperimentPlan>, FailureServiceError> {
    db.update_failure_experiment_plan(input, actor.validate()?)
}

pub fn delete_experiment_plan(
    db: &Db,
    input: DeleteArtifactInput,
    actor: MutationActor,
) -> Result<FailureMutationResult<DeleteResult>, FailureServiceError> {
    db.delete_failure_experiment_plan(input, actor.validate()?)
}

pub fn preview_failure_reproduction(
    db: &Db,
    blobs: &BlobStore,
    data_dir: &std::path::Path,
    input: PreviewFailureReproductionInput,
) -> Result<FailureReproductionPreview, FailureServiceError> {
    let mode = crate::services::replay::normalize_mode(input.mode.as_deref())
        .map_err(|_| FailureServiceError::validation("mode", "must be tools_only or with_llm"))?;
    if mode == "with_llm" && !crate::settings::load_settings(data_dir).advanced_replay_enabled {
        return Err(FailureServiceError::replay_not_available(
            "Tools + LLM replay is disabled in settings",
        ));
    }
    let detail = db.get_failure_detail(blobs, &input.failure_id)?;
    let prepared = prepare_failure_reproduction(&detail, blobs, mode, None)?;
    Ok(preview_from_prepared(&prepared))
}

pub fn start_failure_reproduction(
    db: &Db,
    blobs: &BlobStore,
    data_dir: &std::path::Path,
    input: StartFailureReproductionInput,
    actor: MutationActor,
) -> Result<FailureReproductionAttempt, FailureServiceError> {
    let mode = crate::services::replay::normalize_mode(input.mode.as_deref())
        .map_err(|_| FailureServiceError::validation("mode", "must be tools_only or with_llm"))?;
    if mode == "with_llm" && !crate::settings::load_settings(data_dir).advanced_replay_enabled {
        return Err(FailureServiceError::replay_not_available(
            "Tools + LLM replay is disabled in settings",
        ));
    }
    let detail = db.get_failure_detail(blobs, &input.failure_id)?;
    let prepared =
        prepare_failure_reproduction(&detail, blobs, mode, input.llm_enabled_span_ids.as_deref())?;
    db.start_failure_reproduction_record(prepared, actor.validate()?)
}

pub fn list_failure_reproductions(
    db: &Db,
    failure_id: &FailureId,
) -> Result<Vec<FailureReproductionAttempt>, FailureServiceError> {
    db.list_failure_reproduction_attempts(failure_id)
}

pub fn cancel_failure_reproduction(
    db: &Db,
    input: CancelFailureReproductionInput,
    actor: MutationActor,
) -> Result<FailureReproductionAttempt, FailureServiceError> {
    db.cancel_failure_reproduction_record(input, actor.validate()?)
}
