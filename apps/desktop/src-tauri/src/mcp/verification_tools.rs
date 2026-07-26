use std::collections::BTreeSet;

use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::failures::{ActorKind, FailureId, FailureServiceError, MutationActor};
use crate::services;
use crate::verification::{
    ActualChangeType, ArchiveRegressionInput, ArmFixVerificationInput,
    CancelVerificationAttemptInput, EvaluateTracePredicateInput, ExternalExecutionOwner,
    ExternalValidatorProvenance, ExternalValidatorSubmission, GenerateRegressionInput,
    OutcomeContractType, OutcomeResultValue, PutActualChangeInput, PutOutcomeContractInput,
    RegressionId, RegressionRecipeInput, ReviseRegressionRecipeInput, StartRegressionRerunInput,
    SubmitExternalValidatorResultInput, SubmitHumanVerdictInput, VerificationAttemptId,
};

use super::tools::{ToolContext, ToolError};

const TOOL_NAMES: &[&str] = &[
    "get_failure_verification",
    "put_failure_outcome_contract",
    "put_failure_actual_change",
    "arm_failure_verification",
    "get_failure_verification_attempt",
    "list_failure_verification_attempts",
    "refresh_failure_verification_evidence",
    "cancel_failure_verification_attempt",
    "submit_failure_human_verdict",
    "submit_failure_external_validator_result",
    "evaluate_failure_trace_predicate",
    "generate_failure_regression",
    "get_failure_regression",
    "list_failure_regressions",
    "revise_failure_regression_recipe",
    "archive_failure_regression",
    "start_failure_regression_rerun",
];

pub fn is_verification_tool(name: &str) -> bool {
    TOOL_NAMES.contains(&name)
}

fn tool(name: &str, description: &str, input_schema: Value) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": input_schema,
    })
}

fn strict_object(properties: Value, required: &[&str]) -> Value {
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false,
    })
}

fn id(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

fn provenance_schema() -> Value {
    json!({
        "type": "object",
        "description": "Bounded caller-owned provenance JSON. Keys are preserved."
    })
}

fn contract_definition_schema() -> Value {
    json!({
        "oneOf": [
            {
                "type": "object",
                "properties": {
                    "test_ref": { "type": "string" },
                    "instructions": { "type": "string" }
                },
                "required": ["test_ref"],
                "additionalProperties": false
            },
            {
                "type": "object",
                "properties": {
                    "subject": { "type": "string", "enum": ["trace"] },
                    "selector": {
                        "type": "object",
                        "properties": {
                            "attribute": { "type": "string" }
                        },
                        "required": ["attribute"],
                        "additionalProperties": false
                    },
                    "operator": {
                        "type": "string",
                        "enum": ["eq", "ne", "exists", "not_exists", "contains", "gte", "gt", "lte", "lt"]
                    },
                    "expected": {}
                },
                "required": ["subject", "selector", "operator"],
                "additionalProperties": false
            },
            {
                "type": "object",
                "properties": {
                    "state_ref": { "type": "string" },
                    "expression": { "type": "string" },
                    "instructions": { "type": "string" }
                },
                "required": ["state_ref", "expression"],
                "additionalProperties": false
            },
            {
                "type": "object",
                "properties": {
                    "instructions": { "type": "string" }
                },
                "required": ["instructions"],
                "additionalProperties": false
            },
            {
                "type": "object",
                "properties": {
                    "model": { "type": "string" },
                    "rubric": { "type": "string" },
                    "threshold": { "type": "number", "minimum": 0, "maximum": 1 },
                    "samples": { "type": "integer", "minimum": 1, "maximum": 100 }
                },
                "required": ["model", "rubric", "threshold", "samples"],
                "additionalProperties": false
            }
        ]
    })
}

fn recipe_schema() -> Value {
    strict_object(
        json!({
            "name": { "type": "string", "minLength": 1, "maxLength": 500 },
            "instructions": { "type": "string", "minLength": 1, "maxLength": 50000 },
            "entrypoint_ref": { "type": "string", "maxLength": 2000 },
            "execution_owner": {
                "type": "string",
                "enum": ["user", "coding_agent"]
            },
            "provenance": provenance_schema()
        }),
        &["name", "instructions", "execution_owner"],
    )
}

fn external_provenance_schema() -> Value {
    strict_object(
        json!({
            "execution_owner": {
                "type": "string",
                "enum": ["user", "coding_agent"]
            },
            "producer": { "type": "string", "minLength": 1, "maxLength": 200 },
            "run_id": { "type": "string", "minLength": 1, "maxLength": 500 },
            "artifact_ref": { "type": "string", "minLength": 1, "maxLength": 2000 },
            "observed_at": { "type": "string", "description": "Optional RFC3339 timestamp" },
            "metadata": provenance_schema()
        }),
        &["execution_owner", "producer", "run_id", "artifact_ref"],
    )
}

fn external_submission_schema() -> Value {
    let provenance = external_provenance_schema();
    json!({
        "oneOf": [
            strict_object(
                json!({
                    "validator_kind": { "type": "string", "enum": ["deterministic_test"] },
                    "result": { "type": "string", "enum": ["passed", "failed", "inconclusive"] },
                    "test_ref": { "type": "string" },
                    "summary": { "type": "string" },
                    "assertion_ref": { "type": "string" },
                    "exit_code": { "type": "integer" },
                    "provenance": provenance.clone()
                }),
                &["validator_kind", "result", "test_ref", "summary", "provenance"],
            ),
            strict_object(
                json!({
                    "validator_kind": { "type": "string", "enum": ["state_predicate"] },
                    "result": { "type": "string", "enum": ["passed", "failed", "inconclusive"] },
                    "state_ref": { "type": "string" },
                    "assertion_ref": { "type": "string" },
                    "summary": { "type": "string" },
                    "provenance": provenance.clone()
                }),
                &[
                    "validator_kind",
                    "result",
                    "state_ref",
                    "assertion_ref",
                    "summary",
                    "provenance",
                ],
            ),
            strict_object(
                json!({
                    "validator_kind": { "type": "string", "enum": ["probabilistic_judge"] },
                    "model": { "type": "string" },
                    "scores": {
                        "type": "array",
                        "maxItems": 100,
                        "items": { "type": "number", "minimum": 0, "maximum": 1 }
                    },
                    "inconclusive_reason": { "type": "string" },
                    "provenance": provenance
                }),
                &["validator_kind", "model", "scores", "provenance"],
            )
        ]
    })
}

pub fn tool_defs() -> Vec<Value> {
    vec![
        tool(
            "get_failure_verification",
            "Get outcome-contract and actual-change revisions, attempts, Fixed proof, and regression history for a Failure. Never returns launch secrets.",
            strict_object(
                json!({ "failure_id": id("failure_<lowercase Crockford ULID>") }),
                &["failure_id"],
            ),
        ),
        tool(
            "put_failure_outcome_contract",
            "Create or append an immutable user-owned success-contract revision.",
            strict_object(
                json!({
                    "failure_id": id("Owning Failure id"),
                    "expected_version": { "type": "integer", "minimum": 1 },
                    "intended_behavior": { "type": "string", "minLength": 1, "maxLength": 50000 },
                    "contract_type": {
                        "type": "string",
                        "enum": [
                            "deterministic_test",
                            "trace_predicate",
                            "state_predicate",
                            "human_verdict",
                            "probabilistic_judge"
                        ]
                    },
                    "definition_version": { "type": "integer", "enum": [1] },
                    "definition": contract_definition_schema(),
                    "provenance": provenance_schema()
                }),
                &[
                    "failure_id",
                    "intended_behavior",
                    "contract_type",
                    "definition",
                ],
            ),
        ),
        tool(
            "put_failure_actual_change",
            "Create or append an immutable project-owned actual-change revision. Diagnostic branches are not actual changes.",
            strict_object(
                json!({
                    "failure_id": id("Owning Failure id"),
                    "expected_version": { "type": "integer", "minimum": 1 },
                    "change_type": {
                        "type": "string",
                        "enum": ["source", "prompt", "schema", "tool", "model", "policy", "other"]
                    },
                    "summary": { "type": "string", "minLength": 1, "maxLength": 500 },
                    "details": { "type": "string", "maxLength": 50000 },
                    "reference": { "type": "string", "minLength": 1, "maxLength": 2000 },
                    "revision_ref": { "type": "string", "maxLength": 500 },
                    "digest_sha256": {
                        "type": "string",
                        "pattern": "^[0-9a-f]{64}$"
                    },
                    "provenance": provenance_schema()
                }),
                &["failure_id", "change_type", "summary", "reference"],
            ),
        ),
        tool(
            "arm_failure_verification",
            "Create one managed no-override fix-verification attempt and return one-time launch bindings. Debrix does not run the project.",
            strict_object(
                json!({
                    "failure_id": id("Owning Failure id"),
                    "expected_failure_version": { "type": "integer", "minimum": 1 }
                }),
                &["failure_id", "expected_failure_version"],
            ),
        ),
        tool(
            "get_failure_verification_attempt",
            "Inspect one durable attempt, its frozen evidence, result, compatibility, and completion. Never returns launch secrets.",
            strict_object(
                json!({ "attempt_id": id("verification_<lowercase Crockford ULID>") }),
                &["attempt_id"],
            ),
        ),
        tool(
            "list_failure_verification_attempts",
            "List newest-first durable verification and regression-rerun attempts without launch secrets.",
            strict_object(
                json!({ "failure_id": id("Owning Failure id") }),
                &["failure_id"],
            ),
        ),
        tool(
            "refresh_failure_verification_evidence",
            "Finalize already-ingested managed trace evidence. This never launches or polls the user's project.",
            strict_object(json!({}), &[]),
        ),
        tool(
            "cancel_failure_verification_attempt",
            "Cancel a non-terminal verification attempt using its current version.",
            strict_object(
                json!({
                    "attempt_id": id("Attempt to cancel"),
                    "expected_version": { "type": "integer", "minimum": 1 },
                    "reason": { "type": "string", "maxLength": 2000 }
                }),
                &["attempt_id", "expected_version"],
            ),
        ),
        tool(
            "submit_failure_human_verdict",
            "Record an explicit human pass, fail, or inconclusive verdict for an awaiting human-verdict attempt.",
            strict_object(
                json!({
                    "attempt_id": id("Awaiting-result attempt"),
                    "expected_attempt_version": { "type": "integer", "minimum": 1 },
                    "verdict": { "type": "string", "enum": ["passed", "failed", "inconclusive"] },
                    "notes": { "type": "string", "maxLength": 10000 }
                }),
                &["attempt_id", "expected_attempt_version", "verdict"],
            ),
        ),
        tool(
            "submit_failure_external_validator_result",
            "Record attributed deterministic-test, state-predicate, or probabilistic-judge evidence produced by the user or coding agent. Debrix does not execute it.",
            strict_object(
                json!({
                    "attempt_id": id("Awaiting-result attempt"),
                    "expected_attempt_version": { "type": "integer", "minimum": 1 },
                    "submission": external_submission_schema()
                }),
                &["attempt_id", "expected_attempt_version", "submission"],
            ),
        ),
        tool(
            "evaluate_failure_trace_predicate",
            "Evaluate only the pinned closed trace-predicate v1 against immutable managed trace evidence.",
            strict_object(
                json!({
                    "attempt_id": id("Awaiting-result trace-predicate attempt"),
                    "expected_attempt_version": { "type": "integer", "minimum": 1 }
                }),
                &["attempt_id", "expected_attempt_version"],
            ),
        ),
        tool(
            "generate_failure_regression",
            "Generate one durable project-owned regression recipe from a passing fix-verification attempt.",
            strict_object(
                json!({
                    "source_attempt_id": id("Passing fix-verification attempt"),
                    "recipe": recipe_schema()
                }),
                &["source_attempt_id", "recipe"],
            ),
        ),
        tool(
            "get_failure_regression",
            "Get one regression, immutable recipe revisions, source proof, and rerun history.",
            strict_object(
                json!({ "regression_id": id("regression_<lowercase Crockford ULID>") }),
                &["regression_id"],
            ),
        ),
        tool(
            "list_failure_regressions",
            "List durable regression recipes and rerun history for a Failure.",
            strict_object(
                json!({ "failure_id": id("Owning Failure id") }),
                &["failure_id"],
            ),
        ),
        tool(
            "revise_failure_regression_recipe",
            "Append an immutable complete recipe revision using the regression's current version.",
            strict_object(
                json!({
                    "regression_id": id("Regression to revise"),
                    "expected_version": { "type": "integer", "minimum": 1 },
                    "recipe": recipe_schema()
                }),
                &["regression_id", "expected_version", "recipe"],
            ),
        ),
        tool(
            "archive_failure_regression",
            "Archive an active regression using its current version. History and proof remain immutable.",
            strict_object(
                json!({
                    "regression_id": id("Regression to archive"),
                    "expected_version": { "type": "integer", "minimum": 1 }
                }),
                &["regression_id", "expected_version"],
            ),
        ),
        tool(
            "start_failure_regression_rerun",
            "Create one managed no-override rerun and return the pinned recipe plus one-time launch bindings. Debrix does not invoke the recipe.",
            strict_object(
                json!({
                    "regression_id": id("Active regression to rerun"),
                    "expected_version": { "type": "integer", "minimum": 1 }
                }),
                &["regression_id", "expected_version"],
            ),
        ),
    ]
}

pub fn call_tool(ctx: &ToolContext<'_>, name: &str, args: &Value) -> Result<Value, ToolError> {
    let result = match name {
        "get_failure_verification" => get_failure_verification(ctx, args),
        "put_failure_outcome_contract" => put_failure_outcome_contract(ctx, args),
        "put_failure_actual_change" => put_failure_actual_change(ctx, args),
        "arm_failure_verification" => arm_failure_verification(ctx, args),
        "get_failure_verification_attempt" => get_failure_verification_attempt(ctx, args),
        "list_failure_verification_attempts" => list_failure_verification_attempts(ctx, args),
        "refresh_failure_verification_evidence" => refresh_failure_verification_evidence(ctx),
        "cancel_failure_verification_attempt" => cancel_failure_verification_attempt(ctx, args),
        "submit_failure_human_verdict" => submit_failure_human_verdict(ctx, args),
        "submit_failure_external_validator_result" => {
            submit_failure_external_validator_result(ctx, args)
        }
        "evaluate_failure_trace_predicate" => evaluate_failure_trace_predicate(ctx, args),
        "generate_failure_regression" => generate_failure_regression(ctx, args),
        "get_failure_regression" => get_failure_regression(ctx, args),
        "list_failure_regressions" => list_failure_regressions(ctx, args),
        "revise_failure_regression_recipe" => revise_failure_regression_recipe(ctx, args),
        "archive_failure_regression" => archive_failure_regression(ctx, args),
        "start_failure_regression_rerun" => start_failure_regression_rerun(ctx, args),
        _ => unreachable!("Verification tool dispatch checked before call"),
    };
    result.map_err(Into::into)
}

fn ide_actor() -> MutationActor {
    MutationActor {
        kind: ActorKind::IdeAgent,
        label: "IDE agent".into(),
    }
}

fn get_failure_verification(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let failure_id = failure_id(args)?;
    let setup = services::verification::get_setup(&ctx.state.db, &failure_id)?;
    let attempts = services::verification::list_attempts(&ctx.state.db, &failure_id)?;
    let fixed_proof = services::verification::get_latest_fixed_proof(&ctx.state.db, &failure_id)?;
    let regressions = services::verification::list_regressions(&ctx.state.db, &failure_id)?;
    Ok(json!({
        "setup": public_value(&setup),
        "attempts": public_value(&attempts),
        "fixed_proof": public_value(&fixed_proof),
        "regressions": public_value(&regressions),
    }))
}

fn put_failure_outcome_contract(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let contract_type = required_enum::<OutcomeContractType>(args, "contract_type")?;
    let definition = contract_definition(contract_type, required_object(args, "definition")?)?;
    let result = services::verification::put_outcome_contract(
        &ctx.state.db,
        PutOutcomeContractInput {
            failure_id: failure_id(args)?,
            expected_version: optional_i64(args, "expected_version")?,
            intended_behavior: required_string(args, "intended_behavior")?,
            contract_type,
            definition_version: optional_i64(args, "definition_version")?.unwrap_or(1),
            definition,
            provenance: optional_object(args, "provenance")?
                .map(Value::Object)
                .unwrap_or_else(|| json!({})),
        },
        ide_actor(),
    )?;
    Ok(public_value(&result))
}

fn put_failure_actual_change(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let result = services::verification::put_actual_change(
        &ctx.state.db,
        PutActualChangeInput {
            failure_id: failure_id(args)?,
            expected_version: optional_i64(args, "expected_version")?,
            change_type: required_enum::<ActualChangeType>(args, "change_type")?,
            summary: required_string(args, "summary")?,
            details: optional_string(args, "details")?,
            reference: required_string(args, "reference")?,
            revision_ref: optional_string(args, "revision_ref")?,
            digest_sha256: optional_string(args, "digest_sha256")?,
            provenance: optional_object(args, "provenance")?
                .map(Value::Object)
                .unwrap_or_else(|| json!({})),
        },
        ide_actor(),
    )?;
    Ok(public_value(&result))
}

fn arm_failure_verification(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let launch = services::verification::arm_fix(
        &ctx.state.db,
        ArmFixVerificationInput {
            failure_id: failure_id(args)?,
            expected_failure_version: required_i64(args, "expected_failure_version")?,
        },
        ide_actor(),
    )?;
    Ok(public_value(&launch))
}

fn get_failure_verification_attempt(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let attempt_id = attempt_id(args)?;
    let attempt =
        services::verification::get_attempt(&ctx.state.db, &attempt_id)?.ok_or_else(|| {
            FailureServiceError::verification_conflict(attempt_id.as_str(), "attempt_not_found")
        })?;
    let snapshot = services::verification::get_snapshot(&ctx.state.db, &attempt_id)?;
    let outcome_result = services::verification::get_outcome_result(&ctx.state.db, &attempt_id)?;
    let completion = services::verification::get_completion(&ctx.state.db, &attempt_id)?;
    Ok(json!({
        "attempt": public_value(&attempt),
        "snapshot": public_value(&snapshot),
        "outcome_result": public_value(&outcome_result),
        "completion": public_value(&completion),
    }))
}

fn list_failure_verification_attempts(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let attempts = services::verification::list_attempts(&ctx.state.db, &failure_id(args)?)?;
    Ok(json!({ "attempts": public_value(&attempts) }))
}

fn refresh_failure_verification_evidence(
    ctx: &ToolContext<'_>,
) -> Result<Value, FailureServiceError> {
    let processed = services::verification::finalize_ready_attempts(
        &ctx.state.db,
        &ctx.state.blobs,
        ide_actor(),
    )?;
    Ok(json!({ "processed": processed }))
}

fn cancel_failure_verification_attempt(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let attempt = services::verification::cancel_attempt(
        &ctx.state.db,
        CancelVerificationAttemptInput {
            attempt_id: attempt_id(args)?,
            expected_version: required_i64(args, "expected_version")?,
            reason: optional_string(args, "reason")?,
        },
        ide_actor(),
    )?;
    Ok(public_value(&attempt))
}

fn submit_failure_human_verdict(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let completion = services::verification::submit_human_verdict(
        &ctx.state.db,
        SubmitHumanVerdictInput {
            attempt_id: attempt_id(args)?,
            expected_attempt_version: required_i64(args, "expected_attempt_version")?,
            verdict: required_enum::<OutcomeResultValue>(args, "verdict")?,
            notes: optional_string(args, "notes")?,
        },
        ide_actor(),
    )?;
    Ok(public_value(&completion))
}

fn submit_failure_external_validator_result(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let submission = external_submission(required_object(args, "submission")?)?;
    let completion = services::verification::submit_external_validator_result(
        &ctx.state.db,
        SubmitExternalValidatorResultInput {
            attempt_id: attempt_id(args)?,
            expected_attempt_version: required_i64(args, "expected_attempt_version")?,
            submission,
        },
        ide_actor(),
    )?;
    Ok(public_value(&completion))
}

fn evaluate_failure_trace_predicate(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let completion = services::verification::evaluate_trace_predicate(
        &ctx.state.db,
        EvaluateTracePredicateInput {
            attempt_id: attempt_id(args)?,
            expected_attempt_version: required_i64(args, "expected_attempt_version")?,
        },
        ide_actor(),
    )?;
    Ok(public_value(&completion))
}

fn generate_failure_regression(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let detail = services::verification::generate_regression(
        &ctx.state.db,
        GenerateRegressionInput {
            source_attempt_id: VerificationAttemptId::parse(required_string(
                args,
                "source_attempt_id",
            )?)?,
            recipe: regression_recipe(required_object(args, "recipe")?)?,
        },
        ide_actor(),
    )?;
    Ok(public_value(&detail))
}

fn get_failure_regression(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let regression_id = regression_id(args)?;
    let detail = services::verification::get_regression(&ctx.state.db, &regression_id)?
        .ok_or_else(|| FailureServiceError::regression_not_found(regression_id.as_str()))?;
    Ok(public_value(&detail))
}

fn list_failure_regressions(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let regressions = services::verification::list_regressions(&ctx.state.db, &failure_id(args)?)?;
    Ok(json!({ "regressions": public_value(&regressions) }))
}

fn revise_failure_regression_recipe(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let detail = services::verification::revise_regression_recipe(
        &ctx.state.db,
        ReviseRegressionRecipeInput {
            regression_id: regression_id(args)?,
            expected_version: required_i64(args, "expected_version")?,
            recipe: regression_recipe(required_object(args, "recipe")?)?,
        },
        ide_actor(),
    )?;
    Ok(public_value(&detail))
}

fn archive_failure_regression(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let detail = services::verification::archive_regression(
        &ctx.state.db,
        ArchiveRegressionInput {
            regression_id: regression_id(args)?,
            expected_version: required_i64(args, "expected_version")?,
        },
        ide_actor(),
    )?;
    Ok(public_value(&detail))
}

fn start_failure_regression_rerun(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let launch = services::verification::start_regression_rerun(
        &ctx.state.db,
        StartRegressionRerunInput {
            regression_id: regression_id(args)?,
            expected_version: required_i64(args, "expected_version")?,
        },
        ide_actor(),
    )?;
    Ok(public_value(&launch))
}

fn contract_definition(
    contract_type: OutcomeContractType,
    definition: &Map<String, Value>,
) -> Result<Value, FailureServiceError> {
    match contract_type {
        OutcomeContractType::DeterministicTest => {
            ensure_keys(definition, &["test_ref", "instructions"], "definition")?;
            Ok(json!({
                "testRef": required_string_from(definition, "test_ref", "definition.test_ref")?,
                "instructions": optional_string_from(
                    definition,
                    "instructions",
                    "definition.instructions",
                )?,
            }))
        }
        OutcomeContractType::TracePredicate => {
            ensure_keys(
                definition,
                &["subject", "selector", "operator", "expected"],
                "definition",
            )?;
            let selector = required_object_from(definition, "selector", "definition.selector")?;
            ensure_keys(selector, &["attribute"], "definition.selector")?;
            let mut value = json!({
                "subject": required_string_from(definition, "subject", "definition.subject")?,
                "selector": {
                    "attribute": required_string_from(
                        selector,
                        "attribute",
                        "definition.selector.attribute",
                    )?,
                },
                "operator": required_string_from(
                    definition,
                    "operator",
                    "definition.operator",
                )?,
            });
            if let Some(expected) = definition.get("expected") {
                value["expected"] = expected.clone();
            }
            Ok(value)
        }
        OutcomeContractType::StatePredicate => {
            ensure_keys(
                definition,
                &["state_ref", "expression", "instructions"],
                "definition",
            )?;
            Ok(json!({
                "stateRef": required_string_from(
                    definition,
                    "state_ref",
                    "definition.state_ref",
                )?,
                "expression": required_string_from(
                    definition,
                    "expression",
                    "definition.expression",
                )?,
                "instructions": optional_string_from(
                    definition,
                    "instructions",
                    "definition.instructions",
                )?,
            }))
        }
        OutcomeContractType::HumanVerdict => {
            ensure_keys(definition, &["instructions"], "definition")?;
            Ok(json!({
                "instructions": required_string_from(
                    definition,
                    "instructions",
                    "definition.instructions",
                )?,
            }))
        }
        OutcomeContractType::ProbabilisticJudge => {
            ensure_keys(
                definition,
                &["model", "rubric", "threshold", "samples"],
                "definition",
            )?;
            Ok(json!({
                "model": required_string_from(definition, "model", "definition.model")?,
                "rubric": required_string_from(definition, "rubric", "definition.rubric")?,
                "threshold": required_number_from(
                    definition,
                    "threshold",
                    "definition.threshold",
                )?,
                "samples": required_i64_from(definition, "samples", "definition.samples")?,
            }))
        }
    }
}

fn external_submission(
    submission: &Map<String, Value>,
) -> Result<ExternalValidatorSubmission, FailureServiceError> {
    let validator_kind = required_enum_from::<OutcomeContractType>(
        submission,
        "validator_kind",
        "submission.validator_kind",
    )?;
    match validator_kind {
        OutcomeContractType::DeterministicTest => {
            ensure_keys(
                submission,
                &[
                    "validator_kind",
                    "result",
                    "test_ref",
                    "summary",
                    "assertion_ref",
                    "exit_code",
                    "provenance",
                ],
                "submission",
            )?;
            Ok(ExternalValidatorSubmission::DeterministicTest {
                result: required_enum_from(submission, "result", "submission.result")?,
                test_ref: required_string_from(submission, "test_ref", "submission.test_ref")?,
                summary: required_string_from(submission, "summary", "submission.summary")?,
                assertion_ref: optional_string_from(
                    submission,
                    "assertion_ref",
                    "submission.assertion_ref",
                )?,
                exit_code: optional_i64_from(submission, "exit_code", "submission.exit_code")?,
                provenance: external_provenance(required_object_from(
                    submission,
                    "provenance",
                    "submission.provenance",
                )?)?,
            })
        }
        OutcomeContractType::StatePredicate => {
            ensure_keys(
                submission,
                &[
                    "validator_kind",
                    "result",
                    "state_ref",
                    "assertion_ref",
                    "summary",
                    "provenance",
                ],
                "submission",
            )?;
            Ok(ExternalValidatorSubmission::StatePredicate {
                result: required_enum_from(submission, "result", "submission.result")?,
                state_ref: required_string_from(submission, "state_ref", "submission.state_ref")?,
                assertion_ref: required_string_from(
                    submission,
                    "assertion_ref",
                    "submission.assertion_ref",
                )?,
                summary: required_string_from(submission, "summary", "submission.summary")?,
                provenance: external_provenance(required_object_from(
                    submission,
                    "provenance",
                    "submission.provenance",
                )?)?,
            })
        }
        OutcomeContractType::ProbabilisticJudge => {
            ensure_keys(
                submission,
                &[
                    "validator_kind",
                    "model",
                    "scores",
                    "inconclusive_reason",
                    "provenance",
                ],
                "submission",
            )?;
            let scores = submission
                .get("scores")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    FailureServiceError::validation("submission.scores", "must be an array")
                })?
                .iter()
                .map(|value| {
                    value.as_f64().ok_or_else(|| {
                        FailureServiceError::validation(
                            "submission.scores",
                            "must contain only numbers",
                        )
                    })
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(ExternalValidatorSubmission::ProbabilisticJudge {
                model: required_string_from(submission, "model", "submission.model")?,
                scores,
                inconclusive_reason: optional_string_from(
                    submission,
                    "inconclusive_reason",
                    "submission.inconclusive_reason",
                )?,
                provenance: external_provenance(required_object_from(
                    submission,
                    "provenance",
                    "submission.provenance",
                )?)?,
            })
        }
        OutcomeContractType::TracePredicate | OutcomeContractType::HumanVerdict => {
            Err(FailureServiceError::validation(
                "submission.validator_kind",
                "must be deterministic_test, state_predicate, or probabilistic_judge",
            ))
        }
    }
}

fn external_provenance(
    provenance: &Map<String, Value>,
) -> Result<ExternalValidatorProvenance, FailureServiceError> {
    ensure_keys(
        provenance,
        &[
            "execution_owner",
            "producer",
            "run_id",
            "artifact_ref",
            "observed_at",
            "metadata",
        ],
        "submission.provenance",
    )?;
    Ok(ExternalValidatorProvenance {
        execution_owner: required_enum_from(
            provenance,
            "execution_owner",
            "submission.provenance.execution_owner",
        )?,
        producer: required_string_from(provenance, "producer", "submission.provenance.producer")?,
        run_id: required_string_from(provenance, "run_id", "submission.provenance.run_id")?,
        artifact_ref: required_string_from(
            provenance,
            "artifact_ref",
            "submission.provenance.artifact_ref",
        )?,
        observed_at: optional_string_from(
            provenance,
            "observed_at",
            "submission.provenance.observed_at",
        )?,
        metadata: optional_object_from(provenance, "metadata", "submission.provenance.metadata")?
            .map(Value::Object)
            .unwrap_or_else(|| json!({})),
    })
}

fn regression_recipe(
    recipe: &Map<String, Value>,
) -> Result<RegressionRecipeInput, FailureServiceError> {
    ensure_keys(
        recipe,
        &[
            "name",
            "instructions",
            "entrypoint_ref",
            "execution_owner",
            "provenance",
        ],
        "recipe",
    )?;
    Ok(RegressionRecipeInput {
        name: required_string_from(recipe, "name", "recipe.name")?,
        instructions: required_string_from(recipe, "instructions", "recipe.instructions")?,
        entrypoint_ref: optional_string_from(recipe, "entrypoint_ref", "recipe.entrypoint_ref")?,
        execution_owner: required_enum_from::<ExternalExecutionOwner>(
            recipe,
            "execution_owner",
            "recipe.execution_owner",
        )?,
        provenance: optional_object_from(recipe, "provenance", "recipe.provenance")?
            .map(Value::Object)
            .unwrap_or_else(|| json!({})),
    })
}

fn failure_id(args: &Value) -> Result<FailureId, FailureServiceError> {
    FailureId::parse(required_string(args, "failure_id")?)
}

fn attempt_id(args: &Value) -> Result<VerificationAttemptId, FailureServiceError> {
    VerificationAttemptId::parse(required_string(args, "attempt_id")?)
}

fn regression_id(args: &Value) -> Result<RegressionId, FailureServiceError> {
    RegressionId::parse(required_string(args, "regression_id")?)
}

fn required_string(args: &Value, key: &str) -> Result<String, FailureServiceError> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| FailureServiceError::validation(key, "must be a non-empty string"))
}

fn optional_string(args: &Value, key: &str) -> Result<Option<String>, FailureServiceError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(FailureServiceError::validation(
            key,
            "must be a string or omitted",
        )),
    }
}

fn required_i64(args: &Value, key: &str) -> Result<i64, FailureServiceError> {
    args.get(key)
        .and_then(Value::as_i64)
        .ok_or_else(|| FailureServiceError::validation(key, "must be an integer"))
}

fn optional_i64(args: &Value, key: &str) -> Result<Option<i64>, FailureServiceError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_i64()
            .map(Some)
            .ok_or_else(|| FailureServiceError::validation(key, "must be an integer")),
    }
}

fn required_enum<T: serde::de::DeserializeOwned>(
    args: &Value,
    key: &str,
) -> Result<T, FailureServiceError> {
    let value = required_string(args, key)?;
    serde_json::from_value(Value::String(value))
        .map_err(|_| FailureServiceError::validation(key, "has an unsupported value"))
}

fn required_object<'a>(
    args: &'a Value,
    key: &str,
) -> Result<&'a Map<String, Value>, FailureServiceError> {
    args.get(key)
        .and_then(Value::as_object)
        .ok_or_else(|| FailureServiceError::validation(key, "must be an object"))
}

fn optional_object(
    args: &Value,
    key: &str,
) -> Result<Option<Map<String, Value>>, FailureServiceError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Object(value)) => Ok(Some(value.clone())),
        Some(_) => Err(FailureServiceError::validation(
            key,
            "must be an object or omitted",
        )),
    }
}

fn required_string_from(
    args: &Map<String, Value>,
    key: &str,
    field: &str,
) -> Result<String, FailureServiceError> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| FailureServiceError::validation(field, "must be a non-empty string"))
}

fn optional_string_from(
    args: &Map<String, Value>,
    key: &str,
    field: &str,
) -> Result<Option<String>, FailureServiceError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(FailureServiceError::validation(
            field,
            "must be a string or omitted",
        )),
    }
}

fn required_i64_from(
    args: &Map<String, Value>,
    key: &str,
    field: &str,
) -> Result<i64, FailureServiceError> {
    args.get(key)
        .and_then(Value::as_i64)
        .ok_or_else(|| FailureServiceError::validation(field, "must be an integer"))
}

fn optional_i64_from(
    args: &Map<String, Value>,
    key: &str,
    field: &str,
) -> Result<Option<i64>, FailureServiceError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_i64()
            .map(Some)
            .ok_or_else(|| FailureServiceError::validation(field, "must be an integer")),
    }
}

fn required_number_from(
    args: &Map<String, Value>,
    key: &str,
    field: &str,
) -> Result<f64, FailureServiceError> {
    args.get(key)
        .and_then(Value::as_f64)
        .ok_or_else(|| FailureServiceError::validation(field, "must be a number"))
}

fn required_enum_from<T: serde::de::DeserializeOwned>(
    args: &Map<String, Value>,
    key: &str,
    field: &str,
) -> Result<T, FailureServiceError> {
    let value = required_string_from(args, key, field)?;
    serde_json::from_value(Value::String(value))
        .map_err(|_| FailureServiceError::validation(field, "has an unsupported value"))
}

fn required_object_from<'a>(
    args: &'a Map<String, Value>,
    key: &str,
    field: &str,
) -> Result<&'a Map<String, Value>, FailureServiceError> {
    args.get(key)
        .and_then(Value::as_object)
        .ok_or_else(|| FailureServiceError::validation(field, "must be an object"))
}

fn optional_object_from(
    args: &Map<String, Value>,
    key: &str,
    field: &str,
) -> Result<Option<Map<String, Value>>, FailureServiceError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Object(value)) => Ok(Some(value.clone())),
        Some(_) => Err(FailureServiceError::validation(
            field,
            "must be an object or omitted",
        )),
    }
}

fn ensure_keys(
    value: &Map<String, Value>,
    allowed: &[&str],
    field: &str,
) -> Result<(), FailureServiceError> {
    let allowed = allowed.iter().copied().collect::<BTreeSet<_>>();
    if let Some(key) = value.keys().find(|key| !allowed.contains(key.as_str())) {
        return Err(FailureServiceError::validation(
            field,
            &format!("contains unsupported field {key}"),
        ));
    }
    Ok(())
}

fn public_value<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value)
        .map(|value| snake_case_keys(value, false))
        .unwrap_or(Value::Null)
}

fn snake_case_keys(value: Value, preserve_object_keys: bool) -> Value {
    match value {
        Value::Array(values) => Value::Array(
            values
                .into_iter()
                .map(|value| snake_case_keys(value, preserve_object_keys))
                .collect(),
        ),
        Value::Object(values) if preserve_object_keys => Value::Object(values),
        Value::Object(values) => {
            let mut converted = Map::new();
            for (key, value) in values {
                let preserve = matches!(
                    key.as_str(),
                    "before" | "after" | "metadata" | "environment"
                ) || (key == "provenance"
                    && !is_structured_external_provenance(&value));
                converted.insert(snake_case_key(&key), snake_case_keys(value, preserve));
            }
            Value::Object(converted)
        }
        other => other,
    }
}

fn snake_case_key(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for character in value.chars() {
        if character.is_ascii_uppercase() {
            output.push('_');
            output.push(character.to_ascii_lowercase());
        } else {
            output.push(character);
        }
    }
    output
}

fn is_structured_external_provenance(value: &Value) -> bool {
    value.as_object().is_some_and(|value| {
        ["executionOwner", "producer", "runId", "artifactRef"]
            .iter()
            .all(|key| value.contains_key(*key))
    })
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use opentelemetry_proto::tonic::collector::trace::v1::ExportTraceServiceRequest;
    use opentelemetry_proto::tonic::common::v1::any_value::Value as OtlpValue;
    use opentelemetry_proto::tonic::common::v1::{AnyValue, KeyValue};
    use opentelemetry_proto::tonic::resource::v1::Resource;
    use opentelemetry_proto::tonic::trace::v1::{ResourceSpans, ScopeSpans, Span, Status};

    use super::*;
    use crate::db::Db;
    use crate::health::Health;
    use crate::payloads::BlobStore;
    use crate::ports::PortsState;
    use crate::verification::{
        VerificationBindRequest, VerificationExecutionModel, VerificationPurpose,
        VerificationSdkIdentity, VERIFICATION_PROTOCOL_VERSION,
    };

    fn test_state(root: &Path) -> super::super::McpState {
        super::super::McpState {
            db: Db::open(&root.join("debrix.db")).unwrap(),
            blobs: BlobStore::open(root.join("blobs"), 10 * 1024 * 1024).unwrap(),
            health: Health::new(),
            data_dir: root.to_path_buf(),
            app: None,
            ports: PortsState::new(17_418, 17_419),
        }
    }

    fn sdk_actor() -> MutationActor {
        MutationActor {
            kind: ActorKind::System,
            label: "Verification SDK".into(),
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
        attempt_id: &str,
        trace_id: &str,
        root_span_id: &str,
        purpose: VerificationPurpose,
    ) -> ExportTraceServiceRequest {
        let trace_bytes = hex::decode(trace_id).unwrap();
        let root_bytes = hex::decode(root_span_id).unwrap();
        let mut child_bytes = root_bytes.clone();
        *child_bytes.last_mut().unwrap() ^= 1;
        let attributes = || {
            vec![
                otlp_attribute(
                    crate::semconv::attr::SPAN_KIND,
                    OtlpValue::StringValue("agent".into()),
                ),
                otlp_attribute(
                    crate::semconv::attr::VERIFICATION_ATTEMPT_ID,
                    OtlpValue::StringValue(attempt_id.into()),
                ),
                otlp_attribute(
                    crate::semconv::attr::VERIFICATION_PURPOSE,
                    OtlpValue::StringValue(purpose.as_str().into()),
                ),
                otlp_attribute(
                    crate::semconv::attr::VERIFICATION_PROTOCOL_VERSION,
                    OtlpValue::IntValue(VERIFICATION_PROTOCOL_VERSION),
                ),
                otlp_attribute(
                    crate::semconv::attr::VERIFICATION_ROOT_SPAN_ID,
                    OtlpValue::StringValue(root_span_id.into()),
                ),
                otlp_attribute(
                    crate::semconv::attr::VERIFICATION_NO_OVERRIDES,
                    OtlpValue::BoolValue(true),
                ),
            ]
        };
        ExportTraceServiceRequest {
            resource_spans: vec![ResourceSpans {
                resource: Some(Resource {
                    attributes: vec![otlp_attribute(
                        "service.name",
                        OtlpValue::StringValue("fw3-mcp-agent".into()),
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
                            attributes: attributes(),
                            ..Default::default()
                        },
                        Span {
                            trace_id: trace_bytes,
                            span_id: child_bytes,
                            parent_span_id: root_bytes,
                            name: "verification-child".into(),
                            start_time_unix_nano: 20,
                            end_time_unix_nano: 30,
                            attributes: attributes(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }],
                ..Default::default()
            }],
        }
    }

    fn failed_source_export(seed: u8) -> ExportTraceServiceRequest {
        ExportTraceServiceRequest {
            resource_spans: vec![ResourceSpans {
                resource: Some(Resource {
                    attributes: vec![otlp_attribute(
                        "service.name",
                        OtlpValue::StringValue("fw3-mcp-source".into()),
                    )],
                    ..Default::default()
                }),
                scope_spans: vec![ScopeSpans {
                    spans: vec![Span {
                        trace_id: vec![seed; 16],
                        span_id: vec![seed; 8],
                        name: "source-failure".into(),
                        start_time_unix_nano: 1,
                        end_time_unix_nano: 2,
                        attributes: vec![
                            otlp_attribute(
                                crate::semconv::attr::SPAN_KIND,
                                OtlpValue::StringValue("agent".into()),
                            ),
                            otlp_attribute(
                                crate::semconv::attr::AGENT_NAME,
                                OtlpValue::StringValue("fw3-mcp-agent".into()),
                            ),
                        ],
                        status: Some(Status {
                            code: 2,
                            message: "recorded failure".into(),
                        }),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }],
        }
    }

    fn bind_and_ingest(
        state: &super::super::McpState,
        launch: &Value,
        trace_id: &str,
        root_span_id: &str,
        purpose: VerificationPurpose,
        request_id: &str,
    ) {
        let attempt_id = launch["attempt"]["id"].as_str().unwrap();
        let run_token = launch["run_token"].as_str().unwrap();
        services::verification::bind(
            &state.db,
            VerificationBindRequest {
                protocol_version: VERIFICATION_PROTOCOL_VERSION,
                request_id: request_id.into(),
                attempt_id: VerificationAttemptId::parse(attempt_id.to_owned()).unwrap(),
                run_token: run_token.into(),
                trace_id: trace_id.into(),
                runtime_span_id: root_span_id.into(),
                sdk: VerificationSdkIdentity {
                    name: "debrix-python".into(),
                    version: "0.1.0a4".into(),
                    execution_model: VerificationExecutionModel::Sync,
                },
            },
            sdk_actor(),
        )
        .unwrap();
        state
            .db
            .ingest_export(&verification_export(
                attempt_id,
                trace_id,
                root_span_id,
                purpose,
            ))
            .unwrap();
    }

    #[test]
    fn catalog_is_closed_and_describes_only_user_owned_execution() {
        let definitions = tool_defs();
        let names = definitions
            .iter()
            .filter_map(|definition| definition["name"].as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, TOOL_NAMES);
        assert!(definitions.iter().all(|definition| {
            definition["inputSchema"]["additionalProperties"] == Value::Bool(false)
        }));
        let text = serde_json::to_string(&definitions).unwrap();
        assert!(text.contains("does not run the project"));
        assert!(!text.contains("run_command"));
    }

    #[test]
    fn all_contract_definitions_translate_closed_snake_case_to_domain_shape() {
        let cases = [
            (
                OutcomeContractType::DeterministicTest,
                json!({"test_ref":"tests/test_fix.py::test_ok"}),
                "testRef",
            ),
            (
                OutcomeContractType::TracePredicate,
                json!({
                    "subject":"trace",
                    "selector":{"attribute":"app.answer"},
                    "operator":"eq",
                    "expected":"ok"
                }),
                "selector",
            ),
            (
                OutcomeContractType::StatePredicate,
                json!({"state_ref":"orders/latest","expression":"status == 'ok'"}),
                "stateRef",
            ),
            (
                OutcomeContractType::HumanVerdict,
                json!({"instructions":"Confirm the result"}),
                "instructions",
            ),
            (
                OutcomeContractType::ProbabilisticJudge,
                json!({"model":"provider/model","rubric":"Useful","threshold":0.8,"samples":3}),
                "samples",
            ),
        ];
        for (kind, input, expected_key) in cases {
            let translated = contract_definition(kind, input.as_object().unwrap()).unwrap();
            assert!(translated.get(expected_key).is_some());
        }
        let error = contract_definition(
            OutcomeContractType::HumanVerdict,
            json!({"instructions":"Confirm","private_command":"pytest"})
                .as_object()
                .unwrap(),
        )
        .unwrap_err();
        assert_eq!(
            error.code,
            crate::failures::FailureErrorCode::ValidationError
        );
    }

    #[test]
    fn public_values_preserve_secrets_only_inside_launch_and_opaque_keys() {
        let output = public_value(&json!({
            "runToken": "secret",
            "environment": {
                "DEBRIX_VERIFICATION_ATTEMPT_ID": "verification_1",
                "DEBRIX_VERIFICATION_TOKEN": "secret"
            },
            "provenance": { "CIProvider": "local" },
            "validator": {
                "provenance": {
                    "executionOwner": "coding_agent",
                    "producer": "project-ci",
                    "runId": "run-1",
                    "artifactRef": "artifacts/result.json",
                    "metadata": { "CIProvider": "local" }
                }
            },
            "nestedValue": { "currentRevision": 2 }
        }));
        assert_eq!(output["run_token"], "secret");
        assert_eq!(output["environment"]["DEBRIX_VERIFICATION_TOKEN"], "secret");
        assert_eq!(output["provenance"]["CIProvider"], "local");
        assert_eq!(
            output["validator"]["provenance"]["execution_owner"],
            "coding_agent"
        );
        assert_eq!(output["validator"]["provenance"]["run_id"], "run-1");
        assert_eq!(
            output["validator"]["provenance"]["metadata"]["CIProvider"],
            "local"
        );
        assert_eq!(output["nested_value"]["current_revision"], 2);
    }

    #[test]
    fn external_submissions_translate_all_public_variants_and_preserve_metadata() {
        let provenance = json!({
            "execution_owner": "coding_agent",
            "producer": "project-ci",
            "run_id": "run-123",
            "artifact_ref": "artifacts/result.json",
            "metadata": { "CIProvider": "local" }
        });
        let cases = [
            json!({
                "validator_kind": "deterministic_test",
                "result": "passed",
                "test_ref": "tests/test_fix.py::test_ok",
                "summary": "Passed",
                "exit_code": 0,
                "provenance": provenance.clone()
            }),
            json!({
                "validator_kind": "state_predicate",
                "result": "passed",
                "state_ref": "orders/latest",
                "assertion_ref": "assertion-1",
                "summary": "Confirmed",
                "provenance": provenance.clone()
            }),
            json!({
                "validator_kind": "probabilistic_judge",
                "model": "provider/model",
                "scores": [0.9, 0.8, 1.0],
                "provenance": provenance
            }),
        ];
        for input in cases {
            let parsed = external_submission(input.as_object().unwrap()).unwrap();
            match parsed {
                ExternalValidatorSubmission::DeterministicTest { provenance, .. }
                | ExternalValidatorSubmission::StatePredicate { provenance, .. }
                | ExternalValidatorSubmission::ProbabilisticJudge { provenance, .. } => {
                    assert_eq!(provenance.metadata["CIProvider"], "local");
                }
            }
        }
    }

    #[test]
    fn coding_agent_can_finish_fix_and_regression_lifecycle_across_restart() {
        let root = std::env::temp_dir().join(format!(
            "debrix-fw37-mcp-{}-{}",
            std::process::id(),
            ulid::Ulid::new().to_string().to_ascii_lowercase()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let state = test_state(&root);
        state.db.ingest_export(&failed_source_export(0x71)).unwrap();
        let ctx = ToolContext { state: &state };
        let promoted = super::super::failure_tools::call_tool(
            &ctx,
            "promote_trace_to_failure",
            &json!({"trace_id": hex::encode([0x71; 16])}),
        )
        .unwrap();
        let failure_id = promoted["failure"]["id"].as_str().unwrap().to_owned();

        let failure = super::super::failure_tools::call_tool(
            &ctx,
            "get_failure",
            &json!({"failure_id": failure_id}),
        )
        .unwrap();
        let failure_version = failure["failure"]["version"].as_i64().unwrap();

        let contract_args = json!({
            "failure_id": failure_id,
            "intended_behavior": "The real project path returns a useful destination.",
            "contract_type": "human_verdict",
            "definition": {
                "instructions": "Confirm the no-override result is useful."
            },
            "provenance": { "SourceSystem": "coding-agent" }
        });
        let contract = call_tool(&ctx, "put_failure_outcome_contract", &contract_args).unwrap();
        assert_eq!(contract["value"]["current_revision"], 1);
        assert_eq!(contract["activity"]["actor"]["kind"], "ide_agent");
        let mut contract_retry_args = contract_args;
        contract_retry_args["expected_version"] = json!(1);
        let contract_retry =
            call_tool(&ctx, "put_failure_outcome_contract", &contract_retry_args).unwrap();
        assert_eq!(contract_retry["value"]["current_revision"], 1);
        assert!(contract_retry["activity"].is_null());

        let change = call_tool(
            &ctx,
            "put_failure_actual_change",
            &json!({
                "failure_id": failure_id,
                "change_type": "source",
                "summary": "Handle empty destination results.",
                "details": "Return the validated fallback result.",
                "reference": "src/destinations.py",
                "revision_ref": "commit-fw37",
                "provenance": { "SourceSystem": "coding-agent" }
            }),
        )
        .unwrap();
        assert_eq!(change["value"]["current_revision"], 1);

        let launch = call_tool(
            &ctx,
            "arm_failure_verification",
            &json!({
                "failure_id": failure_id,
                "expected_failure_version": failure_version
            }),
        )
        .unwrap();
        let first_token = launch["run_token"].as_str().unwrap().to_owned();
        assert_eq!(first_token.len(), 43);
        assert_eq!(
            launch["environment"]["DEBRIX_VERIFICATION_TOKEN"],
            first_token
        );
        let duplicate_launch = call_tool(
            &ctx,
            "arm_failure_verification",
            &json!({
                "failure_id": failure_id,
                "expected_failure_version": failure_version
            }),
        )
        .unwrap_err();
        match duplicate_launch {
            ToolError::Failure(error) => {
                assert_eq!(
                    error.code,
                    crate::failures::FailureErrorCode::VerificationConflict
                );
                assert!(!serde_json::to_string(&error)
                    .unwrap()
                    .contains(&first_token));
            }
            ToolError::Message(message) => panic!("unexpected string error: {message}"),
        }
        let first_attempt_id = launch["attempt"]["id"].as_str().unwrap().to_owned();
        bind_and_ingest(
            &state,
            &launch,
            "31313131313131313131313131313131",
            "4141414141414141",
            VerificationPurpose::FixVerification,
            "verification_bind_request_fw37000000000001",
        );
        let refreshed =
            call_tool(&ctx, "refresh_failure_verification_evidence", &json!({})).unwrap();
        assert_eq!(refreshed["processed"], 1);

        let awaiting = call_tool(
            &ctx,
            "get_failure_verification_attempt",
            &json!({"attempt_id": first_attempt_id}),
        )
        .unwrap();
        assert_eq!(awaiting["attempt"]["status"], "awaiting_result");
        assert!(awaiting["snapshot"].is_object());
        assert!(!awaiting.to_string().contains(&first_token));
        let awaiting_version = awaiting["attempt"]["version"].as_i64().unwrap();

        let completion = call_tool(
            &ctx,
            "submit_failure_human_verdict",
            &json!({
                "attempt_id": first_attempt_id,
                "expected_attempt_version": awaiting_version,
                "verdict": "passed",
                "notes": "The user-owned no-override run passed."
            }),
        )
        .unwrap();
        assert_eq!(completion["attempt"]["status"], "passed");
        assert_eq!(completion["failure"]["status"], "fixed");
        assert!(completion["fixed_proof"].is_object());
        assert_eq!(completion["outcome_result"]["actor"]["kind"], "ide_agent");

        let recipe = json!({
            "name": "Destination result remains useful",
            "instructions": "Invoke the existing project-owned destination scenario.",
            "entrypoint_ref": "tests/test_destinations.py::test_useful",
            "execution_owner": "coding_agent",
            "provenance": { "SourceSystem": "coding-agent" }
        });
        let regression = call_tool(
            &ctx,
            "generate_failure_regression",
            &json!({
                "source_attempt_id": first_attempt_id,
                "recipe": recipe
            }),
        )
        .unwrap();
        let regression_id = regression["regression"]["id"].as_str().unwrap().to_owned();
        let regression_version = regression["regression"]["version"].as_i64().unwrap();
        let retry = call_tool(
            &ctx,
            "generate_failure_regression",
            &json!({
                "source_attempt_id": first_attempt_id,
                "recipe": {
                    "name": "Destination result remains useful",
                    "instructions": "Invoke the existing project-owned destination scenario.",
                    "entrypoint_ref": "tests/test_destinations.py::test_useful",
                    "execution_owner": "coding_agent",
                    "provenance": { "SourceSystem": "coding-agent" }
                }
            }),
        )
        .unwrap();
        assert_eq!(retry["regression"]["id"], regression_id);

        let failure_after = super::super::failure_tools::call_tool(
            &ctx,
            "get_failure",
            &json!({"failure_id": failure_id}),
        )
        .unwrap();
        assert!(!failure_after.to_string().contains(&first_token));
        drop(state);

        let restarted = test_state(&root);
        let restarted_ctx = ToolContext { state: &restarted };
        let restored = call_tool(
            &restarted_ctx,
            "get_failure_verification",
            &json!({"failure_id": failure_id}),
        )
        .unwrap();
        assert!(restored["fixed_proof"].is_object());
        assert_eq!(
            restored["regressions"][0]["regression"]["id"],
            regression_id
        );
        assert!(!restored.to_string().contains(&first_token));

        let rerun = call_tool(
            &restarted_ctx,
            "start_failure_regression_rerun",
            &json!({
                "regression_id": regression_id,
                "expected_version": regression_version
            }),
        )
        .unwrap();
        let rerun_token = rerun["launch"]["run_token"].as_str().unwrap().to_owned();
        assert_ne!(rerun_token, first_token);
        assert_eq!(
            rerun["launch"]["environment"]["DEBRIX_VERIFICATION_TOKEN"],
            rerun_token
        );
        let rerun_attempt_id = rerun["launch"]["attempt"]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        bind_and_ingest(
            &restarted,
            &rerun["launch"],
            "51515151515151515151515151515151",
            "6161616161616161",
            VerificationPurpose::RegressionRerun,
            "verification_bind_request_fw37000000000002",
        );
        let refreshed = call_tool(
            &restarted_ctx,
            "refresh_failure_verification_evidence",
            &json!({}),
        )
        .unwrap();
        assert_eq!(refreshed["processed"], 1);
        let rerun_awaiting = call_tool(
            &restarted_ctx,
            "get_failure_verification_attempt",
            &json!({"attempt_id": rerun_attempt_id}),
        )
        .unwrap();
        let rerun_version = rerun_awaiting["attempt"]["version"].as_i64().unwrap();
        let recurrence = call_tool(
            &restarted_ctx,
            "submit_failure_human_verdict",
            &json!({
                "attempt_id": rerun_attempt_id,
                "expected_attempt_version": rerun_version,
                "verdict": "failed",
                "notes": "The project-owned regression detected recurrence."
            }),
        )
        .unwrap();
        assert_eq!(recurrence["attempt"]["status"], "failed");
        assert!(recurrence["fixed_proof"].is_null());
        assert_eq!(recurrence["failure"]["status"], "fixed");

        let history = call_tool(
            &restarted_ctx,
            "get_failure_regression",
            &json!({"regression_id": regression_id}),
        )
        .unwrap();
        assert_eq!(history["recurrence_state"], "recurrence_detected");
        assert!(history["source_fixed_proof"].is_object());
        assert!(!history.to_string().contains(&rerun_token));

        drop(restarted);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn one_seeded_failure_crosses_desktop_and_mcp_without_state_drift() {
        let root = std::env::temp_dir().join(format!(
            "debrix-fw38-cross-surface-{}-{}",
            std::process::id(),
            ulid::Ulid::new().to_string().to_ascii_lowercase()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let state = test_state(&root);
        state.db.ingest_export(&failed_source_export(0x72)).unwrap();
        let ctx = ToolContext { state: &state };
        let promoted = super::super::failure_tools::call_tool(
            &ctx,
            "promote_trace_to_failure",
            &json!({"trace_id": hex::encode([0x72; 16])}),
        )
        .unwrap();
        let failure_id =
            FailureId::parse(promoted["failure"]["id"].as_str().unwrap().to_owned()).unwrap();
        let failure_version = promoted["failure"]["version"].as_i64().unwrap();
        let desktop_actor = || MutationActor {
            kind: ActorKind::DesktopUser,
            label: "Desktop user".into(),
        };

        let contract = services::verification::put_outcome_contract(
            &state.db,
            PutOutcomeContractInput {
                failure_id: failure_id.clone(),
                expected_version: None,
                intended_behavior: "The seeded destination scenario returns a useful result."
                    .into(),
                contract_type: OutcomeContractType::HumanVerdict,
                definition_version: 1,
                definition: json!({
                    "instructions": "Confirm the no-override destination result is useful."
                }),
                provenance: json!({"source":"desktop-acceptance"}),
            },
            desktop_actor(),
        )
        .unwrap();
        assert_eq!(contract.value.current_revision, 1);
        let change = services::verification::put_actual_change(
            &state.db,
            PutActualChangeInput {
                failure_id: failure_id.clone(),
                expected_version: None,
                change_type: ActualChangeType::Source,
                summary: "Return the validated fallback destination.".into(),
                details: Some("Applied independently in the seeded project workflow.".into()),
                reference: "src/destinations.py".into(),
                revision_ref: Some("commit-fw38".into()),
                digest_sha256: None,
                provenance: json!({"source":"desktop-acceptance"}),
            },
            desktop_actor(),
        )
        .unwrap();
        assert_eq!(change.value.current_revision, 1);

        let launch = services::verification::arm_fix(
            &state.db,
            ArmFixVerificationInput {
                failure_id: failure_id.clone(),
                expected_failure_version: failure_version,
            },
            desktop_actor(),
        )
        .unwrap();
        let first_attempt_id = launch.attempt.id.clone();
        let first_token = launch.run_token.clone();
        let launch_value = json!({
            "attempt": {"id": first_attempt_id.as_str()},
            "run_token": first_token
        });
        bind_and_ingest(
            &state,
            &launch_value,
            "71717171717171717171717171717171",
            "8181818181818181",
            VerificationPurpose::FixVerification,
            "verification_bind_request_fw38000000000003",
        );
        assert_eq!(
            services::verification::finalize_ready_attempts(
                &state.db,
                &state.blobs,
                desktop_actor(),
            )
            .unwrap(),
            1
        );
        let awaiting = services::verification::get_attempt(&state.db, &first_attempt_id)
            .unwrap()
            .unwrap();
        let completion = services::verification::submit_human_verdict(
            &state.db,
            SubmitHumanVerdictInput {
                attempt_id: first_attempt_id.clone(),
                expected_attempt_version: awaiting.version,
                verdict: OutcomeResultValue::Passed,
                notes: Some("Desktop accepted the managed run.".into()),
            },
            desktop_actor(),
        )
        .unwrap();
        assert_eq!(completion.failure.status.as_str(), "fixed");
        assert!(completion.fixed_proof.is_some());

        let setup = call_tool(
            &ctx,
            "get_failure_verification",
            &json!({"failure_id": failure_id.as_str()}),
        )
        .unwrap();
        assert!(setup["fixed_proof"].is_object());
        assert!(!setup.to_string().contains(&launch.run_token));
        let mcp_failure = super::super::failure_tools::call_tool(
            &ctx,
            "get_failure",
            &json!({"failure_id": failure_id.as_str()}),
        )
        .unwrap();
        assert_eq!(mcp_failure["failure"]["status"], "fixed");

        let regression = call_tool(
            &ctx,
            "generate_failure_regression",
            &json!({
                "source_attempt_id": first_attempt_id.as_str(),
                "recipe": {
                    "name": "Seeded destination stays useful",
                    "instructions": "Invoke the existing seeded destination scenario.",
                    "entrypoint_ref": "tests/test_destinations.py::test_seeded",
                    "execution_owner": "coding_agent",
                    "provenance": {"source":"fw38-cross-surface"}
                }
            }),
        )
        .unwrap();
        let regression_id = regression["regression"]["id"].as_str().unwrap().to_owned();
        let regression_version = regression["regression"]["version"].as_i64().unwrap();
        drop(state);

        let restarted = test_state(&root);
        let restarted_ctx = ToolContext { state: &restarted };
        let rerun = call_tool(
            &restarted_ctx,
            "start_failure_regression_rerun",
            &json!({
                "regression_id": regression_id,
                "expected_version": regression_version
            }),
        )
        .unwrap();
        let rerun_attempt_id = VerificationAttemptId::parse(
            rerun["launch"]["attempt"]["id"]
                .as_str()
                .unwrap()
                .to_owned(),
        )
        .unwrap();
        bind_and_ingest(
            &restarted,
            &rerun["launch"],
            "91919191919191919191919191919191",
            "a1a1a1a1a1a1a1a1",
            VerificationPurpose::RegressionRerun,
            "verification_bind_request_fw38000000000004",
        );
        assert_eq!(
            call_tool(
                &restarted_ctx,
                "refresh_failure_verification_evidence",
                &json!({}),
            )
            .unwrap()["processed"],
            1
        );
        let rerun_attempt = services::verification::get_attempt(&restarted.db, &rerun_attempt_id)
            .unwrap()
            .unwrap();
        let recurrence = call_tool(
            &restarted_ctx,
            "submit_failure_human_verdict",
            &json!({
                "attempt_id": rerun_attempt_id.as_str(),
                "expected_attempt_version": rerun_attempt.version,
                "verdict": "failed",
                "notes": "The same seeded scenario detected recurrence."
            }),
        )
        .unwrap();
        assert_eq!(recurrence["attempt"]["status"], "failed");
        assert_eq!(recurrence["failure"]["status"], "fixed");

        let regression_id = RegressionId::parse(regression_id).unwrap();
        let desktop_read = services::verification::get_regression(&restarted.db, &regression_id)
            .unwrap()
            .unwrap();
        assert_eq!(
            desktop_read.recurrence_state,
            crate::verification::RegressionRecurrenceState::RecurrenceDetected
        );
        assert_eq!(desktop_read.source_fixed_proof.attempt_id, first_attempt_id);
        assert!(
            services::verification::get_latest_fixed_proof(&restarted.db, &failure_id)
                .unwrap()
                .is_some()
        );

        drop(restarted);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn concurrent_desktop_and_mcp_revision_has_one_winner_without_drift() {
        use std::sync::{Arc, Barrier};

        let root = std::env::temp_dir().join(format!(
            "debrix-fw37-concurrency-{}-{}",
            std::process::id(),
            ulid::Ulid::new().to_string().to_ascii_lowercase()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let state = test_state(&root);
        let failure_id = state.db.seed_branch_failure_for_control_test();
        let ctx = ToolContext { state: &state };
        call_tool(
            &ctx,
            "put_failure_actual_change",
            &json!({
                "failure_id": failure_id,
                "change_type": "source",
                "summary": "Initial change",
                "reference": "src/initial.py"
            }),
        )
        .unwrap();
        drop(state);

        let barrier = Arc::new(Barrier::new(2));
        let mcp_root = root.clone();
        let mcp_failure_id = failure_id.to_string();
        let mcp_barrier = barrier.clone();
        let mcp = std::thread::spawn(move || {
            let state = test_state(&mcp_root);
            let ctx = ToolContext { state: &state };
            mcp_barrier.wait();
            call_tool(
                &ctx,
                "put_failure_actual_change",
                &json!({
                    "failure_id": mcp_failure_id,
                    "expected_version": 1,
                    "change_type": "source",
                    "summary": "MCP revision",
                    "reference": "src/mcp.py"
                }),
            )
            .map(|_| "mcp_won".to_owned())
            .map_err(|error| match error {
                ToolError::Failure(error) => format!("{:?}", error.code),
                ToolError::Message(message) => message,
            })
        });

        let desktop_root = root.clone();
        let desktop_failure_id = failure_id.clone();
        let desktop_barrier = barrier;
        let desktop = std::thread::spawn(move || {
            let state = test_state(&desktop_root);
            desktop_barrier.wait();
            services::verification::put_actual_change(
                &state.db,
                PutActualChangeInput {
                    failure_id: desktop_failure_id,
                    expected_version: Some(1),
                    change_type: ActualChangeType::Source,
                    summary: "Desktop revision".into(),
                    details: None,
                    reference: "src/desktop.py".into(),
                    revision_ref: None,
                    digest_sha256: None,
                    provenance: json!({}),
                },
                MutationActor {
                    kind: ActorKind::DesktopUser,
                    label: "Desktop user".into(),
                },
            )
            .map(|_| "desktop_won".to_owned())
            .map_err(|error| format!("{:?}", error.code))
        });

        let outcomes = [mcp.join().unwrap(), desktop.join().unwrap()];
        assert_eq!(outcomes.iter().filter(|result| result.is_ok()).count(), 1);
        assert_eq!(
            outcomes
                .iter()
                .filter(|result| {
                    result
                        .as_ref()
                        .is_err_and(|error| error == "VersionConflict")
                })
                .count(),
            1
        );

        let state = test_state(&root);
        let setup = services::verification::get_setup(&state.db, &failure_id).unwrap();
        let actual_change = setup.actual_change.unwrap();
        assert_eq!(actual_change.version, 2);
        assert_eq!(actual_change.current_revision, 2);
        assert_eq!(actual_change.revisions.len(), 2);
        drop(state);
        let _ = fs::remove_dir_all(root);
    }
}
