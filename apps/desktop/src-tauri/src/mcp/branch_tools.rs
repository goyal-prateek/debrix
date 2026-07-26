use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use crate::branches::{
    ArmBranchInput, ArmExperimentSessionInput, BoundaryKind, BranchAssessmentEvidence,
    BranchAttemptId, BranchFindingEvidence, BranchFindingId, BranchId,
    CancelExperimentSessionInput, ComparisonTarget, CreateBranchFindingInput,
    CreateControlledBranchInput, CreateExperimentSessionInput, DeleteBranchFindingInput,
    DiagnosticAssessmentSource, DiagnosticAssessmentValue, DiscardExperimentSessionInput,
    ExperimentBreakpointSelection, ExperimentSessionId, ExternalValidatorRecord,
    GetBranchComparisonInput, GetBranchWorkspaceNodeInput, GetExperimentControlInput,
    GetExperimentSessionInput, OccurrenceId, PreviewBranchBoundariesInput,
    PromoteExperimentSessionInput, RecordBranchAssessmentInput, ResolveBranchBreakpointInput,
    UpdateBranchFindingInput,
};
use crate::failures::{ActorKind, FailureId, FailureServiceError, MutationActor};
use crate::services;

use super::failure_tools::public_value;
use super::time_util::now_ns;
use super::tools::{ToolContext, ToolError};

const TOOL_NAMES: &[&str] = &[
    "get_failure_workflow",
    "create_experiment_session",
    "get_experiment_session",
    "arm_experiment_session",
    "get_experiment_control",
    "resolve_experiment_breakpoint",
    "cancel_experiment_session",
    "promote_experiment_session",
    "discard_experiment_session",
    "preview_branch_boundaries",
    "create_controlled_branch",
    "get_controlled_branch",
    "get_branch_graph",
    "arm_controlled_branch",
    "retry_controlled_branch",
    "get_branch_control",
    "resolve_branch_breakpoint",
    "cancel_controlled_branch",
    "get_branch_comparison",
    "record_branch_assessment",
    "create_branch_finding",
    "update_branch_finding",
    "delete_branch_finding",
    "get_branch_link",
];

pub fn is_branch_tool(name: &str) -> bool {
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

fn finding_evidence_properties() -> Value {
    json!({
        "baseline_snapshot_id": id("Exact baseline snapshot id from get_branch_comparison"),
        "result_snapshot_id": id("Exact result snapshot id from get_branch_comparison"),
        "comparison_digest": id("Exact canonical comparison digest from get_branch_comparison"),
        "assessment_id": id("Optional same-branch diagnostic assessment id"),
        "boundary_rule_id": id("Optional selected boundary rule id"),
        "baseline_span_id": id("Optional baseline span id from a comparison row"),
        "result_span_id": id("Optional result span id from a comparison row"),
    })
}

pub fn tool_defs() -> Vec<Value> {
    vec![
        tool(
            "get_failure_workflow",
            "Get the canonical Evidence → Experiments → Verify fix workflow state, blockers, active work, recommended next action, and secret-free deep links.",
            strict_object(json!({ "failure_id": id("Owning Failure id") }), &["failure_id"]),
        ),
        tool(
            "create_experiment_session",
            "Create a durable guided experiment from one or more captured breakpoints. The name is generated unless title is supplied; constants are comparison metadata, never agent inputs.",
            strict_object(
                json!({
                    "failure_id": id("failure_<lowercase Crockford ULID>"),
                    "parent_branch_id": id("Optional completed parent branch"),
                    "expected_effect": { "type": "string", "minLength": 1, "maxLength": 50000 },
                    "breakpoints": {
                        "type": "array",
                        "minItems": 1,
                        "maxItems": 20,
                        "items": {
                            "type": "object",
                            "additionalProperties": false,
                            "properties": {
                                "span_id": id("Span id returned by preview_branch_boundaries"),
                                "boundary_kind": {
                                    "type": "string",
                                    "enum": ["input", "result", "error", "messages", "model_output"]
                                }
                            },
                            "required": ["span_id", "boundary_kind"]
                        }
                    },
                    "title": { "type": "string", "minLength": 1, "maxLength": 200 },
                    "constants": {
                        "type": "object",
                        "description": "Optional recorded comparison metadata. These values are not injected into the agent."
                    }
                }),
                &["failure_id", "expected_effect", "breakpoints"],
            ),
        ),
        tool(
            "get_experiment_session",
            "Get one durable experiment session, its ordered interventions, skipped breakpoints, latest attempt, and promotion state.",
            strict_object(
                json!({
                    "failure_id": id("Owning Failure id"),
                    "session_id": id("experiment_<lowercase Crockford ULID>")
                }),
                &["failure_id", "session_id"],
            ),
        ),
        tool(
            "arm_experiment_session",
            "Arm a durable experiment session, then run the existing instrumented agent command normally. Repeating while active returns the current session.",
            strict_object(json!({ "session_id": id("Experiment session to arm") }), &["session_id"]),
        ),
        tool(
            "get_experiment_control",
            "Inspect one experiment's current lifecycle and waiting breakpoint. Poll after starting the existing instrumented agent.",
            strict_object(json!({ "session_id": id("Experiment session id") }), &["session_id"]),
        ),
        tool(
            "resolve_experiment_breakpoint",
            "Continue a paused experiment with the recorded value, apply a type-preserving edit, or cancel the run. A committed terminal decision is immutable.",
            strict_object(
                json!({
                    "occurrence_id": id("Waiting occurrence id from get_experiment_control"),
                    "resolution": {
                        "type": "string",
                        "enum": ["recorded", "live", "edited", "cancel"]
                    },
                    "value": { "description": "Required only for edited; omit for recorded or cancel" }
                }),
                &["occurrence_id", "resolution"],
            ),
        ),
        tool(
            "cancel_experiment_session",
            "Cancel the current run for a session using its latest durable attempt state. Repeated cancellation returns the cancelled session.",
            strict_object(json!({ "session_id": id("Experiment session id") }), &["session_id"]),
        ),
        tool(
            "promote_experiment_session",
            "Freeze a completed edited session as an immutable Controlled branch for one edit or Compound branch for multiple edits.",
            strict_object(
                json!({
                    "session_id": id("Completed experiment session"),
                    "expected_version": { "type": "integer", "minimum": 1 },
                    "title": { "type": "string", "minLength": 1, "maxLength": 200 }
                }),
                &["session_id", "expected_version"],
            ),
        ),
        tool(
            "discard_experiment_session",
            "Explicitly discard an inactive unpromoted experiment session using its current version.",
            strict_object(
                json!({
                    "session_id": id("Experiment session"),
                    "expected_version": { "type": "integer", "minimum": 1 }
                }),
                &["session_id", "expected_version"],
            ),
        ),
        tool(
            "preview_branch_boundaries",
            "Preview eligible typed boundaries from immutable Original evidence or a completed parent branch.",
            strict_object(
                json!({
                    "failure_id": id("failure_<lowercase Crockford ULID>"),
                    "parent_branch_id": id("Optional completed parent branch for a nested experiment"),
                }),
                &["failure_id"],
            ),
        ),
        tool(
            "create_controlled_branch",
            "Create one durable root or nested controlled-branch definition from a previewed boundary. Exact duplicate definitions return the existing branch.",
            strict_object(
                json!({
                    "failure_id": id("failure_<lowercase Crockford ULID>"),
                    "parent_branch_id": id("Optional completed parent branch"),
                    "selected_span_id": id("Span id returned by preview_branch_boundaries"),
                    "selected_boundary_kind": {
                        "type": "string",
                        "enum": ["input", "result", "error", "messages", "model_output"]
                    },
                    "title": { "type": "string", "minLength": 1, "maxLength": 200 },
                    "hypothesis": { "type": "string", "minLength": 1, "maxLength": 50000 },
                    "change_summary": { "type": "string", "minLength": 1, "maxLength": 50000 },
                    "constants": { "type": "object", "description": "Frozen experiment constants; defaults to {}" },
                }),
                &[
                    "failure_id",
                    "selected_span_id",
                    "selected_boundary_kind",
                    "title",
                    "hypothesis",
                ],
            ),
        ),
        tool(
            "get_controlled_branch",
            "Get one controlled branch with complete attempt, occurrence, decision, assessment, and current bounded-finding history.",
            strict_object(
                json!({
                    "failure_id": id("Owning Failure id"),
                    "branch_id": id("branch_<lowercase Crockford ULID>"),
                }),
                &["failure_id", "branch_id"],
            ),
        ),
        tool(
            "get_branch_graph",
            "Get the immutable Original root and arbitrary-depth controlled-branch lineage for one Failure.",
            strict_object(json!({ "failure_id": id("Owning Failure id") }), &["failure_id"]),
        ),
        tool(
            "arm_controlled_branch",
            "Arm a branch attempt, then run the existing instrumented Python agent normally. Repeating this call while the same branch is active returns that attempt.",
            strict_object(json!({ "branch_id": id("Branch to arm") }), &["branch_id"]),
        ),
        tool(
            "retry_controlled_branch",
            "Arm attempt N+1 for a branch with prior terminal history. Repeating while that retry is active returns the same attempt.",
            strict_object(json!({ "branch_id": id("Branch to retry") }), &["branch_id"]),
        ),
        tool(
            "get_branch_control",
            "Inspect current graph, active attempt, latest breakpoint occurrence, and committed decision. Poll after running the existing agent.",
            strict_object(json!({ "failure_id": id("Owning Failure id") }), &["failure_id"]),
        ),
        tool(
            "resolve_branch_breakpoint",
            "Resolve one Waiting breakpoint with its immutable Recorded value before divergence, the observed Live value after divergence, a validated Edited value, or Cancel. Return versus Invoke is derived from the boundary.",
            strict_object(
                json!({
                    "occurrence_id": id("Waiting occurrence id from get_branch_control"),
                    "resolution": {
                        "type": "string",
                        "enum": ["recorded", "live", "edited", "cancel"]
                    },
                    "value": {
                        "description": "Required only for edited; omit for recorded, live, or cancel"
                    },
                }),
                &["occurrence_id", "resolution"],
            ),
        ),
        tool(
            "cancel_controlled_branch",
            "Cancel an armed, replaying, waiting, or running-live attempt using its latest version. A repeated cancellation returns the terminal state.",
            strict_object(
                json!({
                    "attempt_id": id("Active branch attempt id"),
                    "expected_version": { "type": "integer", "minimum": 1 },
                }),
                &["attempt_id", "expected_version"],
            ),
        ),
        tool(
            "get_branch_comparison",
            "Get the deterministic bounded comparison against Parent or Original, including intervention, frozen prefix, path, first observed divergence, provenance, and digest.",
            strict_object(
                json!({
                    "failure_id": id("Owning Failure id"),
                    "branch_id": id("Branch to compare"),
                    "target": {
                        "type": "string",
                        "enum": ["parent", "original"],
                        "description": "Defaults to parent"
                    },
                }),
                &["failure_id", "branch_id"],
            ),
        ),
        tool(
            "record_branch_assessment",
            "Append a Not evaluated, Failed, Inconclusive, or Diagnostic pass assessment tied to exact completed comparison evidence. External validator support records supplied evidence only; Debrix does not run it.",
            strict_object(
                json!({
                    "branch_id": id("Completed branch id"),
                    "value": {
                        "type": "string",
                        "enum": ["not_evaluated", "failed", "inconclusive", "diagnostic_pass"]
                    },
                    "source": {
                        "type": "string",
                        "enum": ["human", "external_validator"]
                    },
                    "label": { "type": "string", "minLength": 1, "maxLength": 200 },
                    "attempt_id": id("Exact completed attempt id"),
                    "result_snapshot_id": id("Exact result snapshot id"),
                    "comparison_digest": id("Exact Parent or Original comparison digest"),
                    "external_validator": {
                        "type": "object",
                        "additionalProperties": false,
                        "properties": {
                            "name": { "type": "string", "minLength": 1, "maxLength": 200 },
                            "record_id": { "type": "string", "minLength": 1, "maxLength": 500 },
                            "reference": { "type": "string", "maxLength": 2000 },
                            "metadata": { "type": "object" }
                        },
                        "required": ["name", "record_id"]
                    },
                }),
                &[
                    "branch_id",
                    "value",
                    "source",
                    "label",
                    "attempt_id",
                    "result_snapshot_id",
                    "comparison_digest",
                ],
            ),
        ),
        tool(
            "create_branch_finding",
            "Create a versioned bounded finding tied to exact immutable comparison evidence. This is a diagnostic record, not a fix claim.",
            strict_object(
                merge_properties(
                    json!({
                        "branch_id": id("Completed branch id"),
                        "body": { "type": "string", "minLength": 1, "maxLength": 50000 },
                    }),
                    finding_evidence_properties(),
                ),
                &[
                    "branch_id",
                    "body",
                    "baseline_snapshot_id",
                    "result_snapshot_id",
                    "comparison_digest",
                ],
            ),
        ),
        tool(
            "update_branch_finding",
            "Update a bounded finding using its expected version and exact current comparison evidence.",
            strict_object(
                merge_properties(
                    json!({
                        "branch_id": id("Owning branch id"),
                        "finding_id": id("Bounded finding id"),
                        "expected_version": { "type": "integer", "minimum": 1 },
                        "body": { "type": "string", "minLength": 1, "maxLength": 50000 },
                    }),
                    finding_evidence_properties(),
                ),
                &[
                    "branch_id",
                    "finding_id",
                    "expected_version",
                    "body",
                    "baseline_snapshot_id",
                    "result_snapshot_id",
                    "comparison_digest",
                ],
            ),
        ),
        tool(
            "delete_branch_finding",
            "Delete the current bounded finding version. A repeated delete reports deleted=false without affecting other evidence.",
            strict_object(
                json!({
                    "branch_id": id("Owning branch id"),
                    "finding_id": id("Bounded finding id"),
                    "expected_version": { "type": "integer", "minimum": 1 },
                }),
                &["branch_id", "finding_id", "expected_version"],
            ),
        ),
        tool(
            "get_branch_link",
            "Return a deep link for an exact controlled branch and optional occurrence, and focus that context if Debrix Desktop is open.",
            strict_object(
                json!({
                    "failure_id": id("Owning Failure id"),
                    "branch_id": id("Branch to focus"),
                    "occurrence_id": id("Optional same-branch occurrence to focus"),
                }),
                &["failure_id", "branch_id"],
            ),
        ),
    ]
}

fn merge_properties(left: Value, right: Value) -> Value {
    let mut merged = left.as_object().cloned().unwrap_or_default();
    if let Some(values) = right.as_object() {
        merged.extend(values.clone());
    }
    Value::Object(merged)
}

pub fn call_tool(ctx: &ToolContext<'_>, name: &str, args: &Value) -> Result<Value, ToolError> {
    let result = match name {
        "get_failure_workflow" => get_failure_workflow(ctx, args),
        "create_experiment_session" => create_experiment_session(ctx, args),
        "get_experiment_session" => get_experiment_session(ctx, args),
        "arm_experiment_session" => arm_experiment_session(ctx, args),
        "get_experiment_control" => get_experiment_control(ctx, args),
        "resolve_experiment_breakpoint" => resolve_experiment_breakpoint(ctx, args),
        "cancel_experiment_session" => cancel_experiment_session(ctx, args),
        "promote_experiment_session" => promote_experiment_session(ctx, args),
        "discard_experiment_session" => discard_experiment_session(ctx, args),
        "preview_branch_boundaries" => preview_branch_boundaries(ctx, args),
        "create_controlled_branch" => create_controlled_branch(ctx, args),
        "get_controlled_branch" => get_controlled_branch(ctx, args),
        "get_branch_graph" => get_branch_graph(ctx, args),
        "arm_controlled_branch" => arm_controlled_branch(ctx, args),
        "retry_controlled_branch" => retry_controlled_branch(ctx, args),
        "get_branch_control" => get_branch_control(ctx, args),
        "resolve_branch_breakpoint" => resolve_branch_breakpoint(ctx, args),
        "cancel_controlled_branch" => cancel_controlled_branch(ctx, args),
        "get_branch_comparison" => get_branch_comparison(ctx, args),
        "record_branch_assessment" => record_branch_assessment(ctx, args),
        "create_branch_finding" => create_branch_finding(ctx, args),
        "update_branch_finding" => update_branch_finding(ctx, args),
        "delete_branch_finding" => delete_branch_finding(ctx, args),
        "get_branch_link" => get_branch_link(ctx, args),
        _ => unreachable!("Branch tool dispatch checked before call"),
    };
    result.map_err(Into::into)
}

fn ide_actor() -> MutationActor {
    MutationActor {
        kind: ActorKind::IdeAgent,
        label: "IDE agent".into(),
    }
}

fn get_failure_workflow(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, FailureServiceError> {
    let failure_id = failure_id(args)?;
    let detail = services::failures::get_failure(&ctx.state.db, &ctx.state.blobs, &failure_id)?;
    let sessions = services::branches::list_experiment_sessions(&ctx.state.db, &failure_id)?;
    let verification = services::verification::get_setup(&ctx.state.db, &failure_id)?;
    let active_session = sessions.sessions.iter().find(|session| {
        !matches!(
            session.status,
            crate::branches::ExperimentSessionStatus::Promoted
                | crate::branches::ExperimentSessionStatus::Discarded
        )
    });
    let (recommended_action, recommended_stage) = match active_session {
        Some(session)
            if matches!(
                session.status,
                crate::branches::ExperimentSessionStatus::Paused
            ) =>
        {
            ("resolve_experiment_breakpoint", "experiments")
        }
        Some(session)
            if matches!(
                session.status,
                crate::branches::ExperimentSessionStatus::Draft
                    | crate::branches::ExperimentSessionStatus::Cancelled
                    | crate::branches::ExperimentSessionStatus::Failed
            ) =>
        {
            ("arm_experiment_session", "experiments")
        }
        Some(session)
            if matches!(
                session.status,
                crate::branches::ExperimentSessionStatus::Completed
            ) && session.edited_breakpoint_count > 0 =>
        {
            ("promote_experiment_session", "experiments")
        }
        Some(session)
            if matches!(
                session.status,
                crate::branches::ExperimentSessionStatus::Completed
            ) =>
        {
            ("discard_experiment_session", "experiments")
        }
        _ if verification.ready_to_arm => ("arm_failure_verification", "verification"),
        _ => ("create_experiment_session", "experiments"),
    };
    let verification_blockers = [
        verification
            .outcome_contract
            .is_none()
            .then_some("Define success"),
        verification
            .actual_change
            .is_none()
            .then_some("Record what changed in the code"),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();
    Ok(json!({
        "failure_id": failure_id,
        "failure": {
            "title": detail.failure.title,
            "status": detail.failure.status,
            "evidence_completeness": detail.snapshot.summary.completeness,
        },
        "stages": [
            {
                "id": "evidence",
                "state": "ready",
                "blockers": [],
                "link": format!("debrix://failure/{failure_id}?view=evidence"),
            },
            {
                "id": "experiments",
                "state": active_session.map(|session| session.status.as_str()).unwrap_or("ready"),
                "blockers": [],
                "active_session_id": active_session.map(|session| session.id.as_str()),
                "link": format!("debrix://failure/{failure_id}?view=experiments"),
            },
            {
                "id": "verification",
                "state": if verification.ready_to_arm { "ready" } else { "blocked" },
                "blockers": verification_blockers,
                "link": format!("debrix://failure/{failure_id}?view=verification"),
            }
        ],
        "active_work": active_session.map(public_value),
        "recommended_next_action": {
            "tool": recommended_action,
            "stage": recommended_stage,
            "link": format!("debrix://failure/{failure_id}?view={recommended_stage}"),
        },
        "links": {
            "evidence": format!("debrix://failure/{failure_id}?view=evidence"),
            "experiments": format!("debrix://failure/{failure_id}?view=experiments"),
            "verification": format!("debrix://failure/{failure_id}?view=verification"),
        }
    }))
}

fn create_experiment_session(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let breakpoints = args
        .get("breakpoints")
        .and_then(Value::as_array)
        .ok_or_else(|| FailureServiceError::validation("breakpoints", "must be an array"))?
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let object = value.as_object().ok_or_else(|| {
                FailureServiceError::validation("breakpoints", "each item must be an object")
            })?;
            Ok(ExperimentBreakpointSelection {
                span_id: required_string_from(
                    object,
                    "span_id",
                    &format!("breakpoints[{index}].span_id"),
                )?,
                boundary_kind: serde_json::from_value::<BoundaryKind>(
                    object.get("boundary_kind").cloned().unwrap_or(Value::Null),
                )
                .map_err(|_| {
                    FailureServiceError::validation("breakpoints", "has an unsupported value")
                })?,
            })
        })
        .collect::<Result<Vec<_>, FailureServiceError>>()?;
    let constants = args.get("constants").cloned().unwrap_or_else(|| json!({}));
    if !constants.is_object() {
        return Err(FailureServiceError::validation(
            "constants",
            "must be a JSON object",
        ));
    }
    Ok(public_value(
        &services::branches::create_experiment_session(
            &ctx.state.db,
            &ctx.state.blobs,
            CreateExperimentSessionInput {
                failure_id: failure_id(args)?,
                parent_branch_id: optional_id(args, "parent_branch_id", BranchId::parse)?,
                expected_effect: required_string(args, "expected_effect")?,
                breakpoints,
                title: optional_string(args, "title")?,
                constants,
            },
            ide_actor(),
        )?,
    ))
}

fn get_experiment_session(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    Ok(public_value(&services::branches::get_experiment_session(
        &ctx.state.db,
        GetExperimentSessionInput {
            failure_id: failure_id(args)?,
            session_id: ExperimentSessionId::parse(required_string(args, "session_id")?)?,
        },
    )?))
}

fn arm_experiment_session(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    Ok(public_value(&services::branches::arm_experiment_session(
        &ctx.state.db,
        ArmExperimentSessionInput {
            session_id: ExperimentSessionId::parse(required_string(args, "session_id")?)?,
        },
        ide_actor(),
    )?))
}

fn get_experiment_control(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    Ok(public_value(&services::branches::get_experiment_control(
        &ctx.state.db,
        GetExperimentControlInput {
            session_id: ExperimentSessionId::parse(required_string(args, "session_id")?)?,
        },
    )?))
}

fn resolve_experiment_breakpoint(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    resolve_branch_breakpoint(ctx, args)
}

fn cancel_experiment_session(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    Ok(public_value(
        &services::branches::cancel_experiment_session(
            &ctx.state.db,
            CancelExperimentSessionInput {
                session_id: ExperimentSessionId::parse(required_string(args, "session_id")?)?,
            },
            ide_actor(),
        )?,
    ))
}

fn promote_experiment_session(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    Ok(public_value(
        &services::branches::promote_experiment_session(
            &ctx.state.db,
            PromoteExperimentSessionInput {
                session_id: ExperimentSessionId::parse(required_string(args, "session_id")?)?,
                expected_version: required_i64(args, "expected_version")?,
                title: optional_string(args, "title")?,
            },
            ide_actor(),
        )?,
    ))
}

fn discard_experiment_session(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    Ok(public_value(
        &services::branches::discard_experiment_session(
            &ctx.state.db,
            DiscardExperimentSessionInput {
                session_id: ExperimentSessionId::parse(required_string(args, "session_id")?)?,
                expected_version: required_i64(args, "expected_version")?,
            },
            ide_actor(),
        )?,
    ))
}

fn preview_branch_boundaries(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let preview = services::branches::preview_boundaries(
        &ctx.state.db,
        &ctx.state.blobs,
        PreviewBranchBoundariesInput {
            failure_id: failure_id(args)?,
            parent_branch_id: optional_id(args, "parent_branch_id", BranchId::parse)?,
        },
    )?;
    Ok(public_value(&preview))
}

fn create_controlled_branch(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let constants = args.get("constants").cloned().unwrap_or_else(|| json!({}));
    if !constants.is_object() {
        return Err(FailureServiceError::validation(
            "constants",
            "must be a JSON object",
        ));
    }
    let branch = services::branches::create_controlled_branch(
        &ctx.state.db,
        &ctx.state.blobs,
        CreateControlledBranchInput {
            failure_id: failure_id(args)?,
            parent_branch_id: optional_id(args, "parent_branch_id", BranchId::parse)?,
            selected_span_id: required_string(args, "selected_span_id")?,
            selected_boundary_kind: required_enum(args, "selected_boundary_kind")?,
            title: required_string(args, "title")?,
            hypothesis: required_string(args, "hypothesis")?,
            change_summary: optional_string(args, "change_summary")?,
            constants,
        },
        ide_actor(),
    )?;
    Ok(public_value(&branch))
}

fn get_controlled_branch(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let node = services::branches::workspace_node(
        &ctx.state.db,
        GetBranchWorkspaceNodeInput {
            failure_id: failure_id(args)?,
            branch_id: branch_id(args)?,
        },
    )?;
    Ok(public_value(&node))
}

fn get_branch_graph(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, FailureServiceError> {
    Ok(public_value(&services::branches::graph(
        &ctx.state.db,
        &failure_id(args)?,
    )?))
}

fn arm_controlled_branch(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    Ok(public_value(&services::branches::arm(
        &ctx.state.db,
        ArmBranchInput {
            branch_id: branch_id(args)?,
        },
        ide_actor(),
    )?))
}

fn retry_controlled_branch(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    Ok(public_value(&services::branches::retry(
        &ctx.state.db,
        ArmBranchInput {
            branch_id: branch_id(args)?,
        },
        ide_actor(),
    )?))
}

fn get_branch_control(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, FailureServiceError> {
    Ok(public_value(&services::branches::control_view(
        &ctx.state.db,
        &failure_id(args)?,
    )?))
}

fn resolve_branch_breakpoint(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let result = services::branches::resolve_breakpoint(
        &ctx.state.db,
        ResolveBranchBreakpointInput {
            occurrence_id: OccurrenceId::parse(required_string(args, "occurrence_id")?)?,
            resolution: required_enum(args, "resolution")?,
            value: args.get("value").cloned(),
        },
        ide_actor(),
    )?;
    Ok(public_value(&result))
}

fn cancel_controlled_branch(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let result = services::branches::cancel_for_controller(
        &ctx.state.db,
        crate::branches::CancelBranchAttemptInput {
            attempt_id: BranchAttemptId::parse(required_string(args, "attempt_id")?)?,
            expected_version: required_i64(args, "expected_version")?,
        },
        ide_actor(),
    )?;
    Ok(public_value(&result))
}

fn get_branch_comparison(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let comparison = services::branch_comparison::compare(
        &ctx.state.db,
        &ctx.state.blobs,
        GetBranchComparisonInput {
            failure_id: failure_id(args)?,
            branch_id: branch_id(args)?,
            target: optional_enum(args, "target")?.unwrap_or(ComparisonTarget::Parent),
        },
    )?;
    Ok(public_value(&comparison))
}

fn record_branch_assessment(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let source: DiagnosticAssessmentSource = required_enum(args, "source")?;
    let external_validator = match args.get("external_validator") {
        None => None,
        Some(Value::Object(value)) => Some(ExternalValidatorRecord {
            name: required_string_from(value, "name", "external_validator.name")?,
            record_id: required_string_from(value, "record_id", "external_validator.record_id")?,
            reference: optional_string_from(value, "reference", "external_validator.reference")?,
            metadata: value.get("metadata").cloned().unwrap_or_else(|| json!({})),
        }),
        Some(_) => {
            return Err(FailureServiceError::validation(
                "external_validator",
                "must be an object",
            ))
        }
    };
    let assessment = services::branch_comparison::record_assessment(
        &ctx.state.db,
        &ctx.state.blobs,
        RecordBranchAssessmentInput {
            branch_id: branch_id(args)?,
            value: required_enum::<DiagnosticAssessmentValue>(args, "value")?,
            source,
            label: required_string(args, "label")?,
            evidence: BranchAssessmentEvidence {
                schema_version: 1,
                attempt_id: BranchAttemptId::parse(required_string(args, "attempt_id")?)?,
                result_snapshot_id: required_string(args, "result_snapshot_id")?,
                comparison_digest: required_string(args, "comparison_digest")?,
                external_validator,
            },
        },
        ide_actor(),
    )?;
    Ok(public_value(&assessment))
}

fn create_branch_finding(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let finding = services::branch_comparison::create_finding(
        &ctx.state.db,
        &ctx.state.blobs,
        CreateBranchFindingInput {
            branch_id: branch_id(args)?,
            body: required_string(args, "body")?,
            evidence: finding_evidence(args)?,
        },
        ide_actor(),
    )?;
    Ok(public_value(&finding))
}

fn update_branch_finding(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let finding = services::branch_comparison::update_finding(
        &ctx.state.db,
        &ctx.state.blobs,
        UpdateBranchFindingInput {
            branch_id: branch_id(args)?,
            finding_id: BranchFindingId::parse(required_string(args, "finding_id")?)?,
            expected_version: required_i64(args, "expected_version")?,
            body: required_string(args, "body")?,
            evidence: finding_evidence(args)?,
        },
        ide_actor(),
    )?;
    Ok(public_value(&finding))
}

fn delete_branch_finding(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let result = services::branch_comparison::delete_finding(
        &ctx.state.db,
        DeleteBranchFindingInput {
            branch_id: branch_id(args)?,
            finding_id: BranchFindingId::parse(required_string(args, "finding_id")?)?,
            expected_version: required_i64(args, "expected_version")?,
        },
        ide_actor(),
    )?;
    Ok(public_value(&result))
}

fn get_branch_link(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, FailureServiceError> {
    let failure_id = failure_id(args)?;
    let branch_id = branch_id(args)?;
    services::branches::workspace_node(
        &ctx.state.db,
        GetBranchWorkspaceNodeInput {
            failure_id: failure_id.clone(),
            branch_id: branch_id.clone(),
        },
    )?;
    let occurrence_id = optional_id(args, "occurrence_id", OccurrenceId::parse)?;
    if let Some(occurrence_id) = occurrence_id.as_ref() {
        let occurrence = services::branches::get_occurrence(&ctx.state.db, occurrence_id)?
            .ok_or_else(|| {
                FailureServiceError::control_conflict(
                    "branch_occurrence",
                    occurrence_id.as_str(),
                    "occurrence does not exist",
                )
            })?;
        let attempt = services::branches::get_attempt(&ctx.state.db, &occurrence.attempt_id)?
            .ok_or_else(|| {
                FailureServiceError::control_conflict(
                    "branch_attempt",
                    occurrence.attempt_id.as_str(),
                    "attempt does not exist",
                )
            })?;
        if attempt.branch_id != branch_id {
            return Err(FailureServiceError::control_conflict(
                "branch_occurrence",
                occurrence_id.as_str(),
                "occurrence belongs to another branch",
            ));
        }
        if attempt.status != crate::branches::BranchAttemptStatus::Waiting
            || occurrence.state != crate::branches::OccurrenceState::Waiting
        {
            return Err(FailureServiceError::control_conflict(
                "branch_occurrence",
                occurrence_id.as_str(),
                "only the current waiting occurrence can be focused",
            ));
        }
    }
    let mut uri = format!("debrix://failure/{failure_id}?view=branches&branch_id={branch_id}");
    if let Some(occurrence_id) = occurrence_id.as_ref() {
        uri.push_str("&occurrence_id=");
        uri.push_str(occurrence_id.as_str());
    }
    ctx.state.emit_select_failure(
        failure_id.as_str(),
        "branches",
        Some(branch_id.as_str()),
        occurrence_id.as_ref().map(OccurrenceId::as_str),
    );
    Ok(json!({
        "failure_id": failure_id,
        "branch_id": branch_id,
        "occurrence_id": occurrence_id,
        "uri": uri,
        "hint": "Open the URI to focus this controlled branch. If Debrix Desktop is running, the same context was selected.",
        "selected_at_ns": now_ns(),
    }))
}

fn finding_evidence(args: &Value) -> Result<BranchFindingEvidence, FailureServiceError> {
    Ok(BranchFindingEvidence {
        schema_version: 1,
        baseline_snapshot_id: required_string(args, "baseline_snapshot_id")?,
        result_snapshot_id: required_string(args, "result_snapshot_id")?,
        comparison_digest: required_string(args, "comparison_digest")?,
        assessment_id: optional_id(
            args,
            "assessment_id",
            crate::branches::BranchAssessmentId::parse,
        )?,
        boundary_rule_id: optional_string(args, "boundary_rule_id")?,
        baseline_span_id: optional_string(args, "baseline_span_id")?,
        result_span_id: optional_string(args, "result_span_id")?,
    })
}

fn failure_id(args: &Value) -> Result<FailureId, FailureServiceError> {
    FailureId::parse(required_string(args, "failure_id")?)
}

fn branch_id(args: &Value) -> Result<BranchId, FailureServiceError> {
    BranchId::parse(required_string(args, "branch_id")?)
}

fn required_string(args: &Value, key: &str) -> Result<String, FailureServiceError> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| FailureServiceError::validation(key, "must be a non-empty string"))
}

fn required_string_from(
    args: &serde_json::Map<String, Value>,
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

fn optional_string_from(
    args: &serde_json::Map<String, Value>,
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

fn required_i64(args: &Value, key: &str) -> Result<i64, FailureServiceError> {
    args.get(key)
        .and_then(Value::as_i64)
        .ok_or_else(|| FailureServiceError::validation(key, "must be an integer"))
}

fn required_enum<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T, FailureServiceError> {
    let value = required_string(args, key)?;
    serde_json::from_value(Value::String(value))
        .map_err(|_| FailureServiceError::validation(key, "has an unsupported value"))
}

fn optional_enum<T: DeserializeOwned>(
    args: &Value,
    key: &str,
) -> Result<Option<T>, FailureServiceError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => required_enum(args, key).map(Some),
    }
}

fn optional_id<T>(
    args: &Value,
    key: &str,
    parse: impl FnOnce(String) -> Result<T, FailureServiceError>,
) -> Result<Option<T>, FailureServiceError> {
    optional_string(args, key)?.map(parse).transpose()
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
    use crate::branches::{
        AcknowledgeDecisionInput, CompleteBranchAttemptInput, MatchBranchBoundaryInput,
        OperationKind, RegisterOccurrenceInput, ReserveControlClaimInput,
    };
    use crate::db::Db;
    use crate::health::Health;
    use crate::payloads::BlobStore;
    use crate::ports::PortsState;

    fn kv(key: &str, value: &str) -> KeyValue {
        KeyValue {
            key: key.into(),
            value: Some(AnyValue {
                value: Some(OtlpValue::StringValue(value.into())),
            }),
            key_strindex: 0,
        }
    }

    fn trace_id(seed: u8) -> String {
        hex::encode([seed; 16])
    }

    fn controlled_trace(seed: u8, root_status: i32, output: &str) -> ExportTraceServiceRequest {
        let root_span_id = vec![seed; 8];
        let tool_span_id = vec![seed ^ 0xff; 8];
        ExportTraceServiceRequest {
            resource_spans: vec![ResourceSpans {
                resource: Some(Resource {
                    attributes: vec![kv("service.name", "fw2-agent-service")],
                    ..Default::default()
                }),
                scope_spans: vec![ScopeSpans {
                    spans: vec![
                        Span {
                            trace_id: vec![seed; 16],
                            span_id: root_span_id.clone(),
                            name: "planner".into(),
                            start_time_unix_nano: 100,
                            end_time_unix_nano: 300,
                            attributes: vec![
                                kv(crate::semconv::attr::SPAN_KIND, "agent"),
                                kv(crate::semconv::attr::AGENT_NAME, "planner"),
                            ],
                            status: Some(Status {
                                code: root_status,
                                message: if root_status == 2 {
                                    "recorded failure".into()
                                } else {
                                    String::new()
                                },
                            }),
                            ..Default::default()
                        },
                        Span {
                            trace_id: vec![seed; 16],
                            span_id: tool_span_id,
                            parent_span_id: root_span_id,
                            name: "lookup".into(),
                            start_time_unix_nano: 150,
                            end_time_unix_nano: 250,
                            attributes: vec![
                                kv(crate::semconv::attr::SPAN_KIND, "tool"),
                                kv(crate::semconv::attr::TOOL_NAME, "lookup"),
                                kv(crate::semconv::attr::REPLAY_SEQUENCE_INDEX, "0"),
                                kv(crate::semconv::attr::REPLAY_OUTPUT, output),
                            ],
                            status: Some(Status {
                                code: 1,
                                message: String::new(),
                            }),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }],
                ..Default::default()
            }],
        }
    }

    fn system_actor(label: &str) -> MutationActor {
        MutationActor {
            kind: ActorKind::System,
            label: label.into(),
        }
    }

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

    fn assert_snake_case_keys(value: &Value) {
        match value {
            Value::Object(values) => {
                for (key, value) in values {
                    assert!(
                        !key.chars().any(|character| character.is_ascii_uppercase()),
                        "public key must be snake_case: {key}"
                    );
                    assert_snake_case_keys(value);
                }
            }
            Value::Array(values) => {
                for value in values {
                    assert_snake_case_keys(value);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn catalog_is_closed_and_diagnostic() {
        let definitions = tool_defs();
        let names = definitions
            .iter()
            .filter_map(|definition| definition["name"].as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, TOOL_NAMES);
        assert!(definitions.iter().all(|definition| {
            definition["inputSchema"]["additionalProperties"] == Value::Bool(false)
        }));
        let copy = serde_json::to_string(&definitions).unwrap();
        assert!(!copy.contains("\"fixed\""));
        assert!(!copy.contains("\"verified\""));
    }

    #[test]
    fn public_enum_parser_rejects_unknown_values() {
        let error = required_enum::<crate::branches::ControllerResolution>(
            &json!({"resolution": "verify"}),
            "resolution",
        )
        .unwrap_err();
        assert_eq!(
            error.code,
            crate::failures::FailureErrorCode::ValidationError
        );
    }

    #[test]
    fn agent_service_surface_is_idempotent_nested_and_restart_safe() {
        let root = std::env::temp_dir().join(format!(
            "debrix-fw2-mcp-{}-{}",
            std::process::id(),
            ulid::Ulid::new().to_string().to_ascii_lowercase()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let state = test_state(&root);
        let source_trace_id = trace_id(0x81);
        state
            .db
            .ingest_export(&controlled_trace(0x81, 2, r#"{"answer":"recorded"}"#))
            .unwrap();
        let ctx = ToolContext { state: &state };

        let promoted = super::super::failure_tools::call_tool(
            &ctx,
            "promote_trace_to_failure",
            &json!({"trace_id": source_trace_id}),
        )
        .unwrap();
        let failure_id = promoted["failure"]["id"].as_str().unwrap().to_owned();

        let workflow = call_tool(
            &ctx,
            "get_failure_workflow",
            &json!({"failure_id": failure_id}),
        )
        .unwrap();
        assert_eq!(
            workflow["recommended_next_action"]["tool"],
            "create_experiment_session"
        );
        assert_eq!(workflow["stages"].as_array().unwrap().len(), 3);
        let workflow_json = serde_json::to_string(&workflow).unwrap();
        assert!(!workflow_json.contains("verification_token"));
        assert!(!workflow_json.contains("DEBRIX_VERIFICATION_TOKEN"));

        let preview = call_tool(
            &ctx,
            "preview_branch_boundaries",
            &json!({"failure_id": failure_id}),
        )
        .unwrap();
        assert_eq!(preview["baseline_kind"], "original");
        assert_eq!(preview["candidates"].as_array().unwrap().len(), 1);
        let selected_span_id = preview["candidates"][0]["span_id"]
            .as_str()
            .unwrap()
            .to_owned();

        let create_args = json!({
            "failure_id": failure_id,
            "selected_span_id": selected_span_id,
            "selected_boundary_kind": "result",
            "title": "Control lookup result",
            "hypothesis": "A different lookup result changes the downstream path.",
            "change_summary": "Return a controlled lookup result.",
            "constants": {"downstream": "live"}
        });
        let branch = call_tool(&ctx, "create_controlled_branch", &create_args).unwrap();
        let duplicate_branch = call_tool(&ctx, "create_controlled_branch", &create_args).unwrap();
        assert_eq!(duplicate_branch["id"], branch["id"]);
        assert_eq!(branch["boundary_rules"][0]["role"], "selected");
        let branch_id = branch["id"].as_str().unwrap().to_owned();

        let armed = call_tool(
            &ctx,
            "arm_controlled_branch",
            &json!({"branch_id": branch_id}),
        )
        .unwrap();
        let duplicate_arm = call_tool(
            &ctx,
            "arm_controlled_branch",
            &json!({"branch_id": branch_id}),
        )
        .unwrap();
        assert_eq!(duplicate_arm["id"], armed["id"]);
        assert_eq!(armed["attempt_number"], 1);
        let attempt_id = BranchAttemptId::parse(armed["id"].as_str().unwrap().to_owned()).unwrap();

        let result_trace_id = trace_id(0x82);
        state
            .db
            .ingest_export(&controlled_trace(0x82, 1, r#"{"answer":42}"#))
            .unwrap();
        let matched = services::branches::match_boundary(
            &state.db,
            MatchBranchBoundaryInput {
                trace_id: result_trace_id.clone(),
                sequence_index: 0,
                operation_kind: OperationKind::Tool,
                operation_name: "lookup".into(),
                operation_server: None,
                agent_scope: Some("planner".into()),
            },
            system_actor("Controlled runtime"),
        )
        .unwrap()
        .unwrap();
        let canonical_request = json!({
            "request_id": "mcp_control_0",
            "trace_id": result_trace_id,
            "operation": {"kind": "tool", "name": "lookup"}
        });
        let claim = services::branches::reserve_claim(
            &state.db,
            ReserveControlClaimInput {
                attempt_id: attempt_id.clone(),
                request_id: "mcp_control_0".into(),
                canonical_request: canonical_request.clone(),
                expires_at: "2099-07-26T00:00:10.000Z".into(),
            },
            system_actor("Controlled runtime"),
        )
        .unwrap();
        let occurrence = services::branches::register_occurrence(
            &state.db,
            RegisterOccurrenceInput {
                claim_id: claim.id,
                claim_token: claim.claim_token,
                attempt_id: attempt_id.clone(),
                boundary_rule_id: matched.rule.id,
                request_id: "mcp_control_0".into(),
                canonical_request,
                trace_id: result_trace_id.clone(),
                runtime_span_id: hex::encode([0x7d; 8]),
                parent_runtime_span_id: Some(hex::encode([0x82; 8])),
                sequence_index: 0,
                current_value: json!({"query": "current"}),
            },
            system_actor("Controlled runtime"),
        )
        .unwrap();

        let control = call_tool(
            &ctx,
            "get_branch_control",
            &json!({"failure_id": failure_id}),
        )
        .unwrap();
        assert_eq!(control["active_attempt"]["status"], "waiting");
        assert_eq!(control["occurrence"]["id"], occurrence.id.as_str());
        assert_snake_case_keys(&control);

        let link = call_tool(
            &ctx,
            "get_branch_link",
            &json!({
                "failure_id": failure_id,
                "branch_id": branch_id,
                "occurrence_id": occurrence.id.as_str()
            }),
        )
        .unwrap();
        assert_eq!(
            link["uri"],
            format!(
                "debrix://failure/{failure_id}?view=branches&branch_id={branch_id}&occurrence_id={}",
                occurrence.id
            )
        );

        let invalid = call_tool(
            &ctx,
            "resolve_branch_breakpoint",
            &json!({
                "occurrence_id": occurrence.id.as_str(),
                "resolution": "edited",
                "value": {"kind": "result", "value": "wrong shape"}
            }),
        )
        .unwrap_err();
        assert_eq!(
            invalid.structured_content().unwrap()["code"],
            "INVALID_EDIT"
        );
        let still_waiting = call_tool(
            &ctx,
            "get_branch_control",
            &json!({"failure_id": failure_id}),
        )
        .unwrap();
        assert_eq!(still_waiting["occurrence"]["state"], "waiting");

        let resolution_args = json!({
            "occurrence_id": occurrence.id.as_str(),
            "resolution": "edited",
            "value": {"kind": "result", "value": {"answer": 42}}
        });
        let resolved = call_tool(&ctx, "resolve_branch_breakpoint", &resolution_args).unwrap();
        let duplicate_resolution =
            call_tool(&ctx, "resolve_branch_breakpoint", &resolution_args).unwrap();
        assert_eq!(
            duplicate_resolution["decision"]["id"],
            resolved["decision"]["id"]
        );
        assert_eq!(resolved["decision"]["actor"]["kind"], "ide_agent");
        assert_eq!(resolved["decision"]["provenance"], "edited");
        let conflict = call_tool(
            &ctx,
            "resolve_branch_breakpoint",
            &json!({
                "occurrence_id": occurrence.id.as_str(),
                "resolution": "edited",
                "value": {"kind": "result", "value": {"answer": 43}}
            }),
        )
        .unwrap_err();
        assert_eq!(
            conflict.structured_content().unwrap()["code"],
            "CONTROL_CONFLICT"
        );

        let decision_id = crate::branches::DecisionId::parse(
            resolved["decision"]["id"].as_str().unwrap().to_owned(),
        )
        .unwrap();
        services::branches::acknowledge_delivery(
            &state.db,
            AcknowledgeDecisionInput {
                occurrence_id: occurrence.id,
                decision_id,
            },
            system_actor("Controlled runtime"),
        )
        .unwrap();
        let live_attempt = services::branches::get_attempt(&state.db, &attempt_id)
            .unwrap()
            .unwrap();
        let snapshot = services::branches::complete_attempt(
            &state.db,
            &state.blobs,
            CompleteBranchAttemptInput {
                attempt_id: attempt_id.clone(),
                expected_version: live_attempt.version,
                result_trace_id,
            },
            system_actor("Branch result ingester"),
        )
        .unwrap();

        let comparison = call_tool(
            &ctx,
            "get_branch_comparison",
            &json!({
                "failure_id": failure_id,
                "branch_id": branch_id,
                "target": "parent"
            }),
        )
        .unwrap();
        assert_eq!(comparison["availability"], "ready");
        assert_eq!(comparison["result"]["id"], snapshot.id);
        assert!(comparison["first_divergence"].is_object());
        let baseline_snapshot_id = comparison["baseline"]["id"].as_str().unwrap().to_owned();
        let comparison_digest = comparison["canonical_digest"].as_str().unwrap().to_owned();

        let assessment_args = json!({
            "branch_id": branch_id,
            "value": "diagnostic_pass",
            "source": "human",
            "label": "Observed path matches the bounded hypothesis.",
            "attempt_id": attempt_id.as_str(),
            "result_snapshot_id": snapshot.id,
            "comparison_digest": comparison_digest
        });
        let assessment = call_tool(&ctx, "record_branch_assessment", &assessment_args).unwrap();
        let duplicate_assessment =
            call_tool(&ctx, "record_branch_assessment", &assessment_args).unwrap();
        assert_eq!(duplicate_assessment["id"], assessment["id"]);
        assert_eq!(assessment["actor"]["kind"], "ide_agent");

        let external_assessment_args = json!({
            "branch_id": branch_id,
            "value": "inconclusive",
            "source": "external_validator",
            "label": "Imported deterministic check record.",
            "attempt_id": attempt_id.as_str(),
            "result_snapshot_id": snapshot.id,
            "comparison_digest": comparison_digest,
            "external_validator": {
                "name": "project-check",
                "record_id": "check-42",
                "reference": "local://checks/check-42",
                "metadata": {"exit_code": 0, "suite": "bounded"}
            }
        });
        let external_assessment =
            call_tool(&ctx, "record_branch_assessment", &external_assessment_args).unwrap();
        let duplicate_external =
            call_tool(&ctx, "record_branch_assessment", &external_assessment_args).unwrap();
        assert_eq!(duplicate_external["id"], external_assessment["id"]);
        assert_eq!(external_assessment["source"], "external_validator");
        assert_eq!(
            external_assessment["evidence"]["external_validator"]["record_id"],
            "check-42"
        );
        assert_eq!(
            external_assessment["evidence"]["external_validator"]["metadata"]["exit_code"],
            0
        );

        let finding_args = json!({
            "branch_id": branch_id,
            "body": "The controlled lookup result changes the first observed downstream path.",
            "baseline_snapshot_id": baseline_snapshot_id,
            "result_snapshot_id": snapshot.id,
            "comparison_digest": comparison_digest,
            "assessment_id": assessment["id"],
            "boundary_rule_id": branch["boundary_rules"][0]["id"]
        });
        let finding = call_tool(&ctx, "create_branch_finding", &finding_args).unwrap();
        let duplicate_finding = call_tool(&ctx, "create_branch_finding", &finding_args).unwrap();
        assert_eq!(duplicate_finding["id"], finding["id"]);
        let update_args = json!({
            "branch_id": branch_id,
            "finding_id": finding["id"],
            "expected_version": 1,
            "body": "The bounded result changes the first observed downstream tool path.",
            "baseline_snapshot_id": baseline_snapshot_id,
            "result_snapshot_id": snapshot.id,
            "comparison_digest": comparison_digest,
            "assessment_id": assessment["id"],
            "boundary_rule_id": branch["boundary_rules"][0]["id"]
        });
        let updated = call_tool(&ctx, "update_branch_finding", &update_args).unwrap();
        let duplicate_update = call_tool(&ctx, "update_branch_finding", &update_args).unwrap();
        assert_eq!(duplicate_update["id"], updated["id"]);
        assert_eq!(duplicate_update["version"], 2);
        let delete_args = json!({
            "branch_id": branch_id,
            "finding_id": finding["id"],
            "expected_version": 2
        });
        assert_eq!(
            call_tool(&ctx, "delete_branch_finding", &delete_args).unwrap()["deleted"],
            true
        );
        assert_eq!(
            call_tool(&ctx, "delete_branch_finding", &delete_args).unwrap()["deleted"],
            false
        );

        let nested_preview = call_tool(
            &ctx,
            "preview_branch_boundaries",
            &json!({
                "failure_id": failure_id,
                "parent_branch_id": branch_id
            }),
        )
        .unwrap();
        assert_eq!(nested_preview["baseline_kind"], "branch_result");
        let nested_args = json!({
            "failure_id": failure_id,
            "parent_branch_id": branch_id,
            "selected_span_id": nested_preview["candidates"][0]["span_id"],
            "selected_boundary_kind": nested_preview["candidates"][0]["boundary_kind"],
            "title": "Nested lookup experiment",
            "hypothesis": "A second bounded intervention changes the child path.",
            "change_summary": "Create a nested diagnostic branch."
        });
        let nested = call_tool(&ctx, "create_controlled_branch", &nested_args).unwrap();
        let nested_duplicate = call_tool(&ctx, "create_controlled_branch", &nested_args).unwrap();
        assert_eq!(nested_duplicate["id"], nested["id"]);
        assert_eq!(nested["parent_branch_id"], branch_id);
        assert_eq!(nested["depth"], 2);
        let nested_id = nested["id"].as_str().unwrap().to_owned();

        let retry = call_tool(
            &ctx,
            "retry_controlled_branch",
            &json!({"branch_id": branch_id}),
        )
        .unwrap();
        let duplicate_retry = call_tool(
            &ctx,
            "retry_controlled_branch",
            &json!({"branch_id": branch_id}),
        )
        .unwrap();
        assert_eq!(duplicate_retry["id"], retry["id"]);
        assert_eq!(retry["attempt_number"], 2);
        let active_conflict = call_tool(
            &ctx,
            "arm_controlled_branch",
            &json!({"branch_id": nested_id}),
        )
        .unwrap_err();
        assert_eq!(
            active_conflict.structured_content().unwrap()["code"],
            "BRANCH_ALREADY_ACTIVE"
        );
        let cancel_args = json!({
            "attempt_id": retry["id"],
            "expected_version": retry["version"]
        });
        let cancelled = call_tool(&ctx, "cancel_controlled_branch", &cancel_args).unwrap();
        assert_eq!(cancelled["attempt"]["status"], "cancelled");
        assert_eq!(
            call_tool(&ctx, "cancel_controlled_branch", &cancel_args).unwrap()["attempt"]["status"],
            "cancelled"
        );

        let nested_attempt = call_tool(
            &ctx,
            "arm_controlled_branch",
            &json!({"branch_id": nested_id}),
        )
        .unwrap();
        let nested_cancel_args = json!({
            "attempt_id": nested_attempt["id"],
            "expected_version": nested_attempt["version"]
        });
        call_tool(&ctx, "cancel_controlled_branch", &nested_cancel_args).unwrap();

        let graph =
            call_tool(&ctx, "get_branch_graph", &json!({"failure_id": failure_id})).unwrap();
        assert_eq!(graph["nodes"].as_array().unwrap().len(), 2);
        assert_snake_case_keys(&graph);
        let branch_link = call_tool(
            &ctx,
            "get_branch_link",
            &json!({"failure_id": failure_id, "branch_id": nested_id}),
        )
        .unwrap();
        assert_eq!(
            branch_link["uri"],
            format!("debrix://failure/{failure_id}?view=branches&branch_id={nested_id}")
        );

        drop(state);
        let restarted = test_state(&root);
        let restarted_ctx = ToolContext { state: &restarted };
        let restarted_graph = call_tool(
            &restarted_ctx,
            "get_branch_graph",
            &json!({"failure_id": failure_id}),
        )
        .unwrap();
        assert_eq!(restarted_graph["nodes"].as_array().unwrap().len(), 2);
        let restarted_comparison = call_tool(
            &restarted_ctx,
            "get_branch_comparison",
            &json!({
                "failure_id": failure_id,
                "branch_id": branch_id,
                "target": "parent"
            }),
        )
        .unwrap();
        assert_eq!(restarted_comparison["availability"], "unavailable");
        assert!(restarted_comparison["canonical_digest"].is_null());
        let restarted_branch = call_tool(
            &restarted_ctx,
            "get_controlled_branch",
            &json!({"failure_id": failure_id, "branch_id": branch_id}),
        )
        .unwrap();
        let restarted_assessments = restarted_branch["assessments"].as_array().unwrap();
        assert_eq!(restarted_assessments.len(), 2);
        assert!(restarted_assessments
            .iter()
            .any(|value| value["id"] == assessment["id"]));
        assert!(restarted_assessments
            .iter()
            .any(|value| value["id"] == external_assessment["id"]));
        assert!(restarted_assessments.iter().all(|value| {
            value["evidence"]["comparison_digest"] == comparison_digest
                && value["actor"]["kind"] == "ide_agent"
        }));
        assert!(restarted_branch["findings"].as_array().unwrap().is_empty());
        drop(restarted);
        let _ = fs::remove_dir_all(root);
    }
}
