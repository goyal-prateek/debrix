use serde::Serialize;
use serde_json::{json, Map, Value};

#[cfg(test)]
use crate::db::PayloadUpsert;
use crate::failures::{
    ActorKind, CancelFailureReproductionInput, CreateExperimentPlanInput, CreateHypothesisInput,
    CreateNoteInput, FailureId, FailurePatch, FailurePayloadChunkInput, FailureServiceError,
    ListFailuresInput, MutationActor, OwnerLabelFilter, PreviewFailureReproductionInput,
    PromoteTraceInput, StartFailureReproductionInput, UpdateExperimentPlanInput,
    UpdateFailureInput, UpdateHypothesisInput, UpdateNoteInput,
};
use crate::services;

use super::time_util::now_ns;
use super::tools::{ToolContext, ToolError};

const TOOL_NAMES: &[&str] = &[
    "list_failures",
    "get_failure",
    "get_failure_audit",
    "get_failure_span",
    "get_failure_payload_chunk",
    "get_failure_link",
    "promote_trace_to_failure",
    "update_failure",
    "create_failure_artifact",
    "update_failure_artifact",
    "preview_failure_reproduction",
    "start_failure_reproduction",
    "list_failure_reproductions",
    "cancel_failure_reproduction",
];

pub fn is_failure_tool(name: &str) -> bool {
    TOOL_NAMES.contains(&name)
}

pub fn tool_defs() -> Vec<Value> {
    vec![
        tool(
            "list_failures",
            "List durable Debrix Failures in deterministic last-activity order.",
            json!({
                "type": "object",
                "properties": {
                    "statuses": {
                        "type": "array",
                        "items": { "type": "string", "enum": ["investigating", "paused", "dismissed"] },
                        "description": "Omit or pass [] for all statuses"
                    },
                    "owner_label": {
                        "type": ["string", "null"],
                        "description": "Omit for any owner, null for unassigned, or use an exact owner label"
                    },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 100 },
                    "after": { "type": "string", "description": "Opaque cursor returned by the previous page" }
                }
            }),
        ),
        tool(
            "get_failure",
            "Get a durable Failure, notebook, history, reproduction history, and compact index of its frozen evidence.",
            object_with_required(
                json!({
                    "failure_id": { "type": "string", "description": "failure_<lowercase Crockford ULID>" }
                }),
                &["failure_id"],
            ),
        ),
        tool(
            "get_failure_audit",
            "Get a privacy-safe chronological audit projection for a Failure. Returns stable IDs, closed states, digests, actors, and timestamps—never evidence or payload bodies.",
            object_with_required(
                json!({
                    "failure_id": { "type": "string", "description": "failure_<lowercase Crockford ULID>" }
                }),
                &["failure_id"],
            ),
        ),
        tool(
            "get_failure_span",
            "Get one span with attributes and events from a Failure's immutable evidence snapshot.",
            object_with_required(
                json!({
                    "failure_id": { "type": "string" },
                    "span_id": { "type": "string" }
                }),
                &["failure_id", "span_id"],
            ),
        ),
        tool(
            "get_failure_payload_chunk",
            "Read a bounded UTF-8 chunk from a payload pinned by a Failure's immutable snapshot.",
            object_with_required(
                json!({
                    "failure_id": { "type": "string" },
                    "blob_ref": { "type": "string", "description": "sha256:<64 lowercase hexadecimal characters>" },
                    "offset": { "type": "integer", "minimum": 0 },
                    "limit": { "type": "integer", "minimum": 1024, "maximum": 1048576 }
                }),
                &["failure_id", "blob_ref"],
            ),
        ),
        tool(
            "get_failure_link",
            "Return a Failure deep link and focus Debrix on it when the desktop is running.",
            object_with_required(
                json!({
                    "failure_id": { "type": "string" },
                    "view": {
                        "type": "string",
                        "enum": ["evidence", "notebook", "reproductions", "branches", "verification", "audit"],
                        "description": "Default evidence"
                    }
                }),
                &["failure_id"],
            ),
        ),
        tool(
            "promote_trace_to_failure",
            "Promote an already-failed trace into an immutable durable Failure. Use mark_trace_failed explicitly first when an OTel-OK outcome is wrong.",
            object_with_required(
                json!({ "trace_id": { "type": "string" } }),
                &["trace_id"],
            ),
        ),
        tool(
            "update_failure",
            "Versioned update of a Failure title, owner, or v1-safe status.",
            object_with_required(
                json!({
                    "failure_id": { "type": "string" },
                    "expected_version": { "type": "integer", "minimum": 1 },
                    "title": { "type": "string" },
                    "status": { "type": "string", "enum": ["investigating", "paused", "dismissed"] },
                    "owner_label": {
                        "type": ["string", "null"],
                        "description": "Omit to preserve the owner; null means Unassigned"
                    }
                }),
                &["failure_id", "expected_version"],
            ),
        ),
        tool(
            "create_failure_artifact",
            "Create a Markdown note, hypothesis, or experiment plan on a Failure.",
            object_with_required(
                json!({
                    "failure_id": { "type": "string" },
                    "artifact_type": {
                        "type": "string",
                        "enum": ["note", "hypothesis", "experiment_plan"]
                    },
                    "content": { "type": "string" }
                }),
                &["failure_id", "artifact_type", "content"],
            ),
        ),
        tool(
            "update_failure_artifact",
            "Versioned update of an existing Failure note, hypothesis, or experiment plan.",
            object_with_required(
                json!({
                    "failure_id": { "type": "string" },
                    "artifact_type": {
                        "type": "string",
                        "enum": ["note", "hypothesis", "experiment_plan"]
                    },
                    "artifact_id": { "type": "string" },
                    "expected_version": { "type": "integer", "minimum": 1 },
                    "content": { "type": "string" }
                }),
                &[
                    "failure_id",
                    "artifact_type",
                    "artifact_id",
                    "expected_version",
                    "content",
                ],
            ),
        ),
        tool(
            "preview_failure_reproduction",
            "Preview a Deterministic Replay tape built only from a Failure's frozen evidence.",
            object_with_required(
                json!({
                    "failure_id": { "type": "string" },
                    "mode": {
                        "type": "string",
                        "enum": ["tools", "tools_only", "tools_and_llm", "with_llm"],
                        "description": "Default tools_only"
                    }
                }),
                &["failure_id"],
            ),
        ),
        tool(
            "start_failure_reproduction",
            "Arm a Failure reproduction from frozen evidence; then run the existing instrumented agent normally.",
            object_with_required(
                json!({
                    "failure_id": { "type": "string" },
                    "mode": {
                        "type": "string",
                        "enum": ["tools", "tools_only", "tools_and_llm", "with_llm"],
                        "description": "Default tools_only"
                    },
                    "pinned_llm_span_ids": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "LLM span ids to stub in Tools + LLM mode; omit to pin all"
                    }
                }),
                &["failure_id"],
            ),
        ),
        tool(
            "list_failure_reproductions",
            "List newest-first durable reproduction attempts for a Failure.",
            object_with_required(
                json!({ "failure_id": { "type": "string" } }),
                &["failure_id"],
            ),
        ),
        tool(
            "cancel_failure_reproduction",
            "Cancel an active Failure reproduction and append trusted lifecycle activity.",
            object_with_required(
                json!({
                    "failure_id": { "type": "string" },
                    "replay_session_id": { "type": "string" }
                }),
                &["failure_id", "replay_session_id"],
            ),
        ),
    ]
}

fn tool(name: &str, description: &str, input_schema: Value) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": input_schema,
    })
}

fn object_with_required(properties: Value, required: &[&str]) -> Value {
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
    })
}

pub fn call_tool(ctx: &ToolContext<'_>, name: &str, args: &Value) -> Result<Value, ToolError> {
    let result = match name {
        "list_failures" => list_failures(ctx, args),
        "get_failure" => get_failure(ctx, args),
        "get_failure_audit" => get_failure_audit(ctx, args),
        "get_failure_span" => get_failure_span(ctx, args),
        "get_failure_payload_chunk" => get_failure_payload_chunk(ctx, args),
        "get_failure_link" => get_failure_link(ctx, args),
        "promote_trace_to_failure" => promote_trace_to_failure(ctx, args),
        "update_failure" => update_failure(ctx, args),
        "create_failure_artifact" => create_failure_artifact(ctx, args),
        "update_failure_artifact" => update_failure_artifact(ctx, args),
        "preview_failure_reproduction" => preview_failure_reproduction(ctx, args),
        "start_failure_reproduction" => start_failure_reproduction(ctx, args),
        "list_failure_reproductions" => list_failure_reproductions(ctx, args),
        "cancel_failure_reproduction" => cancel_failure_reproduction(ctx, args),
        _ => unreachable!("Failure tool dispatch checked before call"),
    };
    result.map_err(Into::into)
}

fn ide_actor() -> MutationActor {
    MutationActor {
        kind: ActorKind::IdeAgent,
        label: "IDE agent".into(),
    }
}

fn list_failures(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, FailureServiceError> {
    let statuses = match args.get("statuses") {
        None => vec![],
        Some(Value::Array(values)) => values
            .iter()
            .map(|value| {
                value.as_str().map(str::to_owned).ok_or_else(|| {
                    FailureServiceError::validation("statuses", "must contain only strings")
                })
            })
            .collect::<Result<Vec<_>, _>>()?,
        Some(_) => {
            return Err(FailureServiceError::validation(
                "statuses",
                "must be an array",
            ))
        }
    };
    let owner_label = match args.get("owner_label") {
        None => OwnerLabelFilter::Any,
        Some(Value::Null) => OwnerLabelFilter::Unowned,
        Some(Value::String(value)) => OwnerLabelFilter::Exact(value.clone()),
        Some(_) => {
            return Err(FailureServiceError::validation(
                "ownerLabel",
                "must be a string, null, or omitted",
            ))
        }
    };
    let page = services::failures::list_failures(
        &ctx.state.db,
        ListFailuresInput {
            statuses,
            owner_label,
            limit: optional_i64(args, "limit")?,
            after: optional_string(args, "after")?,
        },
    )?;
    Ok(public_value(&page))
}

fn get_failure(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, FailureServiceError> {
    let failure_id = failure_id(args)?;
    let detail = services::failures::get_failure(&ctx.state.db, &ctx.state.blobs, &failure_id)?;
    let spans = detail
        .snapshot
        .spans
        .iter()
        .map(|span| {
            json!({
                "span_id": span.span_id,
                "parent_span_id": span.parent_span_id,
                "name": span.name,
                "kind": span.kind,
                "debrix_kind": span.debrix_kind,
                "status_code": span.status_code,
                "status_message": span.status_message,
                "start_time_unix_nano": span.start_time_unix_nano,
                "end_time_unix_nano": span.end_time_unix_nano,
                "service_name": span.service_name,
                "attribute_count": span.attributes.len(),
                "event_count": span.events.len(),
            })
        })
        .collect::<Vec<_>>();
    Ok(json!({
        "failure": public_value(&detail.failure),
        "snapshot": {
            "summary": public_value(&detail.snapshot.summary),
            "trace": public_value(&detail.snapshot.trace),
            "payload_pins": public_value(&detail.snapshot.payload_pins),
            "spans": spans,
        },
        "trace_links": public_value(&detail.trace_links),
        "notes": public_value(&detail.notes),
        "hypotheses": public_value(&detail.hypotheses),
        "experiment_plans": public_value(&detail.experiment_plans),
        "reproductions": public_value(&detail.reproductions),
        "activity": public_value(&detail.activity),
    }))
}

fn get_failure_audit(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, FailureServiceError> {
    let failure_id = failure_id(args)?;
    Ok(public_value(&services::audit::get_failure_audit_report(
        &ctx.state.db,
        &failure_id,
    )?))
}

fn get_failure_span(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, FailureServiceError> {
    let failure_id = failure_id(args)?;
    let span_id = required_string(args, "span_id")?;
    let detail = services::failures::get_failure(&ctx.state.db, &ctx.state.blobs, &failure_id)?;
    let span = detail
        .snapshot
        .spans
        .iter()
        .find(|span| span.span_id == span_id)
        .ok_or_else(|| {
            FailureServiceError::failure_not_found(&failure_id, Some(("span", span_id.as_str())))
        })?;
    Ok(json!({
        "failure_id": failure_id,
        "snapshot_id": detail.snapshot.summary.id,
        "span": public_value(span),
    }))
}

fn get_failure_payload_chunk(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let failure_id = failure_id(args)?;
    services::failures::get_failure(&ctx.state.db, &ctx.state.blobs, &failure_id)?;
    let chunk = services::failures::get_failure_payload_chunk(
        &ctx.state.db,
        &ctx.state.blobs,
        FailurePayloadChunkInput {
            failure_id,
            blob_ref: required_string(args, "blob_ref")?,
            offset: optional_u64(args, "offset")?,
            limit: optional_u64(args, "limit")?,
        },
    )?;
    Ok(public_value(&chunk))
}

fn get_failure_link(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, FailureServiceError> {
    let failure_id = failure_id(args)?;
    let view = optional_string(args, "view")?.unwrap_or_else(|| "evidence".into());
    if !matches!(
        view.as_str(),
        "evidence" | "notebook" | "reproductions" | "branches" | "verification" | "audit"
    ) {
        return Err(FailureServiceError::validation(
            "view",
            "must be evidence, notebook, reproductions, branches, verification, or audit",
        ));
    }
    services::failures::get_failure(&ctx.state.db, &ctx.state.blobs, &failure_id)?;
    let uri = if view == "evidence" {
        format!("debrix://failure/{failure_id}")
    } else {
        format!("debrix://failure/{failure_id}?view={view}")
    };
    ctx.state
        .emit_select_failure(failure_id.as_str(), &view, None, None);
    Ok(json!({
        "failure_id": failure_id,
        "view": view,
        "uri": uri,
        "hint": "Open the URI to focus Debrix on this Failure. If the app is already running, it was selected via MCP.",
        "selected_at_ns": now_ns(),
    }))
}

fn promote_trace_to_failure(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let result = services::failures::promote_trace(
        &ctx.state.db,
        &ctx.state.blobs,
        PromoteTraceInput {
            trace_id: required_string(args, "trace_id")?,
            mark_failed_if_needed: false,
        },
        ide_actor(),
    )?;
    Ok(public_value(&result))
}

fn update_failure(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, FailureServiceError> {
    let patch = FailurePatch {
        title: optional_string(args, "title")?,
        status: optional_string(args, "status")?,
        owner_label: optional_nullable_string(args, "owner_label")?,
    };
    let result = services::failures::update_failure(
        &ctx.state.db,
        UpdateFailureInput {
            failure_id: failure_id(args)?,
            expected_version: required_i64(args, "expected_version")?,
            patch,
        },
        ide_actor(),
    )?;
    Ok(public_value(&result))
}

fn create_failure_artifact(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let failure_id = failure_id(args)?;
    let artifact_type = required_artifact_type(args)?;
    let content = required_string_allow_empty(args, "content")?;
    let result = match artifact_type {
        "note" => public_value(&services::failures::create_note(
            &ctx.state.db,
            CreateNoteInput {
                failure_id,
                body: content,
            },
            ide_actor(),
        )?),
        "hypothesis" => public_value(&services::failures::create_hypothesis(
            &ctx.state.db,
            CreateHypothesisInput {
                failure_id,
                statement: content,
            },
            ide_actor(),
        )?),
        "experiment_plan" => public_value(&services::failures::create_experiment_plan(
            &ctx.state.db,
            CreateExperimentPlanInput {
                failure_id,
                description: content,
            },
            ide_actor(),
        )?),
        _ => unreachable!(),
    };
    Ok(json!({ "artifact_type": artifact_type, "result": result }))
}

fn update_failure_artifact(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let failure_id = failure_id(args)?;
    let artifact_type = required_artifact_type(args)?;
    let artifact_id = required_string(args, "artifact_id")?;
    let expected_version = required_i64(args, "expected_version")?;
    let content = required_string_allow_empty(args, "content")?;
    let result = match artifact_type {
        "note" => public_value(&services::failures::update_note(
            &ctx.state.db,
            UpdateNoteInput {
                failure_id,
                note_id: artifact_id,
                expected_version,
                body: content,
            },
            ide_actor(),
        )?),
        "hypothesis" => public_value(&services::failures::update_hypothesis(
            &ctx.state.db,
            UpdateHypothesisInput {
                failure_id,
                hypothesis_id: artifact_id,
                expected_version,
                statement: content,
            },
            ide_actor(),
        )?),
        "experiment_plan" => public_value(&services::failures::update_experiment_plan(
            &ctx.state.db,
            UpdateExperimentPlanInput {
                failure_id,
                plan_id: artifact_id,
                expected_version,
                description: content,
            },
            ide_actor(),
        )?),
        _ => unreachable!(),
    };
    Ok(json!({ "artifact_type": artifact_type, "result": result }))
}

fn preview_failure_reproduction(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let result = services::failures::preview_failure_reproduction(
        &ctx.state.db,
        &ctx.state.blobs,
        &ctx.state.data_dir,
        PreviewFailureReproductionInput {
            failure_id: failure_id(args)?,
            mode: optional_string(args, "mode")?,
        },
    )?;
    Ok(public_value(&result))
}

fn start_failure_reproduction(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let result = services::failures::start_failure_reproduction(
        &ctx.state.db,
        &ctx.state.blobs,
        &ctx.state.data_dir,
        StartFailureReproductionInput {
            failure_id: failure_id(args)?,
            mode: optional_string(args, "mode")?,
            llm_enabled_span_ids: optional_string_array(args, "pinned_llm_span_ids")?,
        },
        ide_actor(),
    )?;
    Ok(public_value(&result))
}

fn list_failure_reproductions(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let failure_id = failure_id(args)?;
    let attempts = services::failures::list_failure_reproductions(&ctx.state.db, &failure_id)?;
    Ok(json!({
        "failure_id": failure_id,
        "reproductions": public_value(&attempts),
        "count": attempts.len(),
    }))
}

fn cancel_failure_reproduction(
    ctx: &ToolContext<'_>,
    args: &Value,
) -> Result<Value, FailureServiceError> {
    let result = services::failures::cancel_failure_reproduction(
        &ctx.state.db,
        CancelFailureReproductionInput {
            failure_id: failure_id(args)?,
            replay_session_id: required_string(args, "replay_session_id")?,
        },
        ide_actor(),
    )?;
    Ok(public_value(&result))
}

fn failure_id(args: &Value) -> Result<FailureId, FailureServiceError> {
    FailureId::parse(required_string(args, "failure_id")?)
}

fn required_artifact_type(args: &Value) -> Result<&str, FailureServiceError> {
    let value = args
        .get("artifact_type")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            FailureServiceError::validation(
                "artifactType",
                "must be note, hypothesis, or experiment_plan",
            )
        })?;
    match value {
        "note" | "hypothesis" | "experiment_plan" => Ok(value),
        _ => Err(FailureServiceError::validation(
            "artifactType",
            "must be note, hypothesis, or experiment_plan",
        )),
    }
}

fn required_string(args: &Value, key: &str) -> Result<String, FailureServiceError> {
    let value = required_string_allow_empty(args, key)?;
    if value.trim().is_empty() {
        return Err(FailureServiceError::validation(
            public_field(key),
            "is required",
        ));
    }
    Ok(value)
}

fn required_string_allow_empty(args: &Value, key: &str) -> Result<String, FailureServiceError> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| FailureServiceError::validation(public_field(key), "must be a string"))
}

fn optional_string(args: &Value, key: &str) -> Result<Option<String>, FailureServiceError> {
    match args.get(key) {
        None => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(FailureServiceError::validation(
            public_field(key),
            "must be a string",
        )),
    }
}

fn optional_nullable_string(
    args: &Value,
    key: &str,
) -> Result<Option<Option<String>>, FailureServiceError> {
    match args.get(key) {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(Value::String(value)) => Ok(Some(Some(value.clone()))),
        Some(_) => Err(FailureServiceError::validation(
            public_field(key),
            "must be a string, null, or omitted",
        )),
    }
}

fn required_i64(args: &Value, key: &str) -> Result<i64, FailureServiceError> {
    args.get(key)
        .and_then(Value::as_i64)
        .ok_or_else(|| FailureServiceError::validation(public_field(key), "must be an integer"))
}

fn optional_i64(args: &Value, key: &str) -> Result<Option<i64>, FailureServiceError> {
    match args.get(key) {
        None => Ok(None),
        Some(value) => value.as_i64().map(Some).ok_or_else(|| {
            FailureServiceError::validation(public_field(key), "must be an integer")
        }),
    }
}

fn optional_u64(args: &Value, key: &str) -> Result<Option<u64>, FailureServiceError> {
    match args.get(key) {
        None => Ok(None),
        Some(value) => value.as_u64().map(Some).ok_or_else(|| {
            FailureServiceError::validation(public_field(key), "must be a non-negative integer")
        }),
    }
}

fn optional_string_array(
    args: &Value,
    key: &str,
) -> Result<Option<Vec<String>>, FailureServiceError> {
    match args.get(key) {
        None => Ok(None),
        Some(Value::Array(values)) => values
            .iter()
            .map(|value| {
                value.as_str().map(str::to_owned).ok_or_else(|| {
                    FailureServiceError::validation(public_field(key), "must contain only strings")
                })
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Some),
        Some(_) => Err(FailureServiceError::validation(
            public_field(key),
            "must be an array",
        )),
    }
}

fn public_field(key: &str) -> &str {
    match key {
        "failure_id" => "failureId",
        "span_id" => "spanId",
        "blob_ref" => "blobRef",
        "trace_id" => "traceId",
        "expected_version" => "expectedVersion",
        "owner_label" => "ownerLabel",
        "artifact_type" => "artifactType",
        "artifact_id" => "artifactId",
        "pinned_llm_span_ids" => "pinnedLlmSpanIds",
        "replay_session_id" => "replaySessionId",
        other => other,
    }
}

pub(super) fn public_value<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value)
        .map(snake_case_keys)
        .unwrap_or(Value::Null)
}

pub(super) fn public_error(error: &FailureServiceError) -> Value {
    public_value(error)
}

fn snake_case_keys(value: Value) -> Value {
    match value {
        Value::Array(values) => Value::Array(values.into_iter().map(snake_case_keys).collect()),
        Value::Object(values) => {
            let mut converted = Map::new();
            for (key, value) in values {
                let preserve_revision = matches!(key.as_str(), "before" | "after");
                converted.insert(
                    snake_case_key(&key),
                    if preserve_revision {
                        value
                    } else {
                        snake_case_keys(value)
                    },
                );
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

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use opentelemetry_proto::tonic::collector::trace::v1::ExportTraceServiceRequest;
    use opentelemetry_proto::tonic::common::v1::any_value::Value as OtlpValue;
    use opentelemetry_proto::tonic::common::v1::{AnyValue, KeyValue};
    use opentelemetry_proto::tonic::resource::v1::Resource;
    use opentelemetry_proto::tonic::trace::v1::{ResourceSpans, ScopeSpans, Span, Status};

    use super::*;
    use crate::db::Db;
    use crate::failures::FailureErrorCode;
    use crate::health::Health;
    use crate::payloads::BlobStore;
    use crate::ports::PortsState;

    struct TestState {
        state: super::super::McpState,
        root: PathBuf,
    }

    impl TestState {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "debrix-fw17-{}-{}",
                std::process::id(),
                ulid::Ulid::new().to_string().to_ascii_lowercase()
            ));
            let blobs = BlobStore::open(root.join("blobs"), 10 * 1024 * 1024).unwrap();
            Self {
                state: super::super::McpState {
                    db: Db::open_in_memory().unwrap(),
                    blobs,
                    health: Health::new(),
                    data_dir: root.clone(),
                    app: None,
                    ports: PortsState::new(17_418, 17_419),
                },
                root,
            }
        }

        fn context(&self) -> ToolContext<'_> {
            ToolContext { state: &self.state }
        }
    }

    impl Drop for TestState {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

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

    fn trace_request(
        seed: u8,
        status_code: i32,
        payload_sha: Option<&str>,
    ) -> ExportTraceServiceRequest {
        let mut attributes = vec![
            kv(crate::semconv::attr::SPAN_KIND, "agent"),
            kv(crate::semconv::attr::AGENT_NAME, "fw17-agent"),
        ];
        if let Some(sha) = payload_sha {
            attributes.push(kv(
                crate::semconv::attr::MESSAGES_BLOB_REF,
                &format!("sha256:{sha}"),
            ));
        }
        ExportTraceServiceRequest {
            resource_spans: vec![ResourceSpans {
                resource: Some(Resource {
                    attributes: vec![kv("service.name", "fw17-service")],
                    ..Default::default()
                }),
                scope_spans: vec![ScopeSpans {
                    spans: vec![Span {
                        trace_id: vec![seed; 16],
                        span_id: vec![seed; 8],
                        name: "root-operation".into(),
                        start_time_unix_nano: 1_000,
                        end_time_unix_nano: 2_000,
                        attributes,
                        status: Some(Status {
                            code: status_code,
                            message: if status_code == 2 {
                                "root exploded".into()
                            } else {
                                String::new()
                            },
                        }),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }],
        }
    }

    #[test]
    fn failure_tool_catalog_excludes_destructive_operations() {
        let names = tool_defs()
            .into_iter()
            .filter_map(|tool| tool["name"].as_str().map(str::to_owned))
            .collect::<Vec<_>>();

        assert!(names.contains(&"get_failure".to_owned()));
        assert!(names.contains(&"get_failure_audit".to_owned()));
        assert!(names.contains(&"cancel_failure_reproduction".to_owned()));
        assert!(!names.iter().any(|name| name.contains("delete_failure")));
        assert!(!names.iter().any(|name| name.contains("delete_artifact")));
    }

    #[test]
    fn ide_actor_is_trusted_and_not_caller_supplied() {
        let actor = ide_actor();
        assert_eq!(actor.kind, ActorKind::IdeAgent);
        assert_eq!(actor.label, "IDE agent");
    }

    #[test]
    fn public_values_are_snake_case_but_revisions_remain_canonical() {
        let value = snake_case_keys(json!({
            "lastActivityAt": "now",
            "activity": [{
                "subjectType": "failure",
                "before": { "ownerLabel": "Runtime" },
                "after": { "ownerLabel": null }
            }]
        }));

        assert_eq!(value["last_activity_at"], "now");
        assert_eq!(value["activity"][0]["subject_type"], "failure");
        assert_eq!(value["activity"][0]["before"]["ownerLabel"], "Runtime");
        assert!(value["activity"][0]["after"]["ownerLabel"].is_null());
    }

    #[test]
    fn owner_filter_preserves_omitted_null_and_exact_semantics() {
        let omitted = json!({});
        let unowned = json!({"owner_label": null});
        let exact = json!({"owner_label": " Runtime "});

        let parse = |args: &Value| match args.get("owner_label") {
            None => OwnerLabelFilter::Any,
            Some(Value::Null) => OwnerLabelFilter::Unowned,
            Some(Value::String(value)) => OwnerLabelFilter::Exact(value.clone()),
            _ => unreachable!(),
        };

        assert_eq!(parse(&omitted), OwnerLabelFilter::Any);
        assert_eq!(parse(&unowned), OwnerLabelFilter::Unowned);
        assert_eq!(
            parse(&exact),
            OwnerLabelFilter::Exact(" Runtime ".to_owned())
        );
    }

    #[test]
    fn mcp_promote_read_and_mutate_use_the_shared_failure_services() {
        let test = TestState::new();
        let body = br#"[{"role":"user","content":"frozen context"}]"#;
        let (sha, bytes) = test.state.blobs.put_uncompressed(body).unwrap();
        let trace_id = trace_id(0xF1);
        test.state
            .db
            .ingest_export(&trace_request(0xF1, 2, Some(&sha)))
            .unwrap();
        test.state
            .db
            .upsert_payload(PayloadUpsert {
                sha256: &sha,
                path: test.state.blobs.path_for_sha(&sha).to_str().unwrap(),
                bytes: bytes as i64,
                kind: Some("messages"),
                service_name: Some("fw17-service"),
                agent_name: Some("fw17-agent"),
                trace_id: Some(&trace_id),
            })
            .unwrap();
        let ctx = test.context();

        let promoted = call_tool(
            &ctx,
            "promote_trace_to_failure",
            &json!({"trace_id": trace_id.clone()}),
        )
        .unwrap();
        let failure_id = promoted["failure"]["id"].as_str().unwrap().to_owned();
        assert_eq!(promoted["already_existed"], false);

        let listed = call_tool(&ctx, "list_failures", &json!({})).unwrap();
        assert_eq!(listed["items"].as_array().unwrap().len(), 1);
        assert_eq!(listed["items"][0]["id"], failure_id);

        let detail = call_tool(&ctx, "get_failure", &json!({"failure_id": failure_id})).unwrap();
        assert_eq!(detail["failure"]["version"], 1);
        assert_eq!(detail["snapshot"]["spans"][0]["attribute_count"], 3);
        assert!(detail["snapshot"]["spans"][0].get("attributes").is_none());
        assert_eq!(
            detail["activity"][0]["actor"]["kind"],
            Value::String("ide_agent".into())
        );

        let span_id = hex::encode([0xF1; 8]);
        let span = call_tool(
            &ctx,
            "get_failure_span",
            &json!({"failure_id": failure_id, "span_id": span_id}),
        )
        .unwrap();
        let blob_attribute = span["span"]["attributes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|attribute| attribute["key"] == crate::semconv::attr::MESSAGES_BLOB_REF)
            .unwrap();
        assert_eq!(blob_attribute["value"], format!("sha256:{sha}"));

        let payload = call_tool(
            &ctx,
            "get_failure_payload_chunk",
            &json!({
                "failure_id": failure_id,
                "blob_ref": format!("sha256:{sha}")
            }),
        )
        .unwrap();
        assert_eq!(
            payload["text"].as_str().unwrap(),
            String::from_utf8_lossy(body)
        );
        assert_eq!(payload["done"], true);

        let updated = call_tool(
            &ctx,
            "update_failure",
            &json!({
                "failure_id": failure_id,
                "expected_version": 1,
                "title": "Investigate frozen context",
                "owner_label": "Runtime"
            }),
        )
        .unwrap();
        assert_eq!(updated["value"]["version"], 2);
        assert_eq!(updated["value"]["owner_label"], "Runtime");
        assert_eq!(updated["activity"]["actor"]["kind"], "ide_agent");
        assert!(updated["activity"]["before"]["ownerLabel"].is_null());
        assert_eq!(updated["activity"]["after"]["ownerLabel"], "Runtime");

        let hypothesis = call_tool(
            &ctx,
            "create_failure_artifact",
            &json!({
                "failure_id": failure_id,
                "artifact_type": "hypothesis",
                "content": "The recorded tool input may be malformed."
            }),
        )
        .unwrap();
        assert_eq!(hypothesis["artifact_type"], "hypothesis");
        assert_eq!(
            hypothesis["result"]["value"]["statement"],
            "The recorded tool input may be malformed."
        );
        assert_eq!(
            hypothesis["result"]["activity"]["actor"]["kind"],
            "ide_agent"
        );

        let audit = call_tool(
            &ctx,
            "get_failure_audit",
            &json!({"failure_id": failure_id}),
        )
        .unwrap();
        assert_eq!(audit["schema"], "debrix.failure-audit.v1");
        assert_eq!(audit["subject"]["failure_id"], failure_id);
        assert!(audit.get("activity").is_none());

        let link = call_tool(
            &ctx,
            "get_failure_link",
            &json!({"failure_id": failure_id, "view": "notebook"}),
        )
        .unwrap();
        assert_eq!(
            link["uri"],
            format!("debrix://failure/{failure_id}?view=notebook")
        );
        let verification_link = call_tool(
            &ctx,
            "get_failure_link",
            &json!({"failure_id": failure_id, "view": "verification"}),
        )
        .unwrap();
        assert_eq!(
            verification_link["uri"],
            format!("debrix://failure/{failure_id}?view=verification")
        );
        let audit_link = call_tool(
            &ctx,
            "get_failure_link",
            &json!({"failure_id": failure_id, "view": "audit"}),
        )
        .unwrap();
        assert_eq!(
            audit_link["uri"],
            format!("debrix://failure/{failure_id}?view=audit")
        );

        test.state.db.delete_trace(&trace_id).unwrap();
        let frozen_span = call_tool(
            &ctx,
            "get_failure_span",
            &json!({"failure_id": failure_id, "span_id": span_id}),
        )
        .unwrap();
        assert_eq!(frozen_span["span"]["name"], "root-operation");
        let frozen_payload = call_tool(
            &ctx,
            "get_failure_payload_chunk",
            &json!({
                "failure_id": failure_id,
                "blob_ref": format!("sha256:{sha}")
            }),
        )
        .unwrap();
        assert_eq!(frozen_payload["done"], true);
    }

    #[test]
    fn mcp_promotion_is_fail_closed_for_unmarked_otel_ok_traces() {
        let test = TestState::new();
        let trace_id = trace_id(0xF2);
        test.state
            .db
            .ingest_export(&trace_request(0xF2, 1, None))
            .unwrap();
        let error = call_tool(
            &test.context(),
            "promote_trace_to_failure",
            &json!({"trace_id": trace_id}),
        )
        .unwrap_err();

        match error {
            ToolError::Failure(error) => {
                assert_eq!(error.code, FailureErrorCode::TraceNotFailed);
            }
            ToolError::Message(message) => panic!("unexpected string error: {message}"),
        }
    }

    #[test]
    fn structured_failure_errors_preserve_safe_details() {
        let error = ToolError::Failure(FailureServiceError::internal("mcp_failure_test", true));
        let structured = error.structured_content().unwrap();

        assert_eq!(structured["code"], "INTERNAL_ERROR");
        assert_eq!(
            structured["message"],
            "Debrix could not complete the Failure operation."
        );
        assert_eq!(structured["details"]["operation"], "mcp_failure_test");
        assert_eq!(structured["details"]["retryable"], true);
        assert_eq!(structured["details"].as_object().unwrap().len(), 2);
    }

    #[test]
    fn structured_failure_error_details_use_public_snake_case() {
        let error = ToolError::Failure(FailureServiceError::version_conflict(
            "failure",
            "failure_01arz3ndektsv4rrffq69g5fav",
            2,
            3,
        ));
        let structured = error.structured_content().unwrap();

        assert_eq!(structured["details"]["resource_type"], "failure");
        assert_eq!(structured["details"]["expected_version"], 2);
        assert_eq!(structured["details"]["actual_version"], 3);
        assert!(structured["details"].get("expectedVersion").is_none());
    }
}
