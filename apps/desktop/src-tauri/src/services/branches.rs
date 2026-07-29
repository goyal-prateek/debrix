//! Shared FW v2 controlled-branch use cases.
//!
//! Desktop, MCP, and the local SDK HTTP adapter call this module rather than
//! reaching into SQLite. Protocol-specific naming and serialization stay in
//! those adapters.

use crate::branches::*;
use crate::db::Db;
use crate::failures::{generate_prefixed_id, FailureId, FailureServiceError, MutationActor};
use crate::payloads::BlobStore;
use crate::semconv;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
struct BaselineSpan {
    span_id: String,
    parent_span_id: Option<String>,
    name: String,
    debrix_kind: Option<String>,
    status_code: i64,
    status_message: Option<String>,
    attributes: HashMap<String, String>,
}

fn json_kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn same_recursive_json_shape(recorded: &Value, current: &Value) -> bool {
    if json_kind(recorded) != json_kind(current) {
        return false;
    }
    match (recorded, current) {
        (Value::Array(recorded), Value::Array(current)) => {
            recorded.len() == current.len()
                && recorded
                    .iter()
                    .zip(current)
                    .all(|(recorded, current)| same_recursive_json_shape(recorded, current))
        }
        (Value::Object(recorded), Value::Object(current)) => {
            recorded.keys().collect::<HashSet<_>>() == current.keys().collect::<HashSet<_>>()
                && recorded.iter().all(|(key, value)| {
                    current
                        .get(key)
                        .is_some_and(|current| same_recursive_json_shape(value, current))
                })
        }
        _ => true,
    }
}

fn message_roles_match(recorded: &Value, current: &Value) -> bool {
    let Some(recorded) = recorded.get("messages").and_then(Value::as_array) else {
        return false;
    };
    let Some(current) = current.get("messages").and_then(Value::as_array) else {
        return false;
    };
    recorded.len() == current.len()
        && recorded.iter().zip(current).all(|(recorded, current)| {
            recorded.get("role").and_then(Value::as_str)
                == current.get("role").and_then(Value::as_str)
        })
}

fn error_envelope(value: &Value) -> Option<Value> {
    let object = value.as_object()?;
    if object.keys().any(|key| key != "error" && key != "message") {
        return None;
    }
    let kind = object.get("error")?.as_str()?.trim();
    if kind.is_empty() {
        return None;
    }
    let message = match object.get("message") {
        Some(Value::String(message)) => Some(message.clone()),
        Some(Value::Null) | None => None,
        _ => return None,
    };
    Some(json!({
        "kind": "error",
        "error": {
            "kind": kind,
            "message": message,
        }
    }))
}

fn error_from_summary(summary: &str, fallback: Option<&str>) -> Option<Value> {
    let summary = summary.trim();
    if summary.is_empty() {
        return None;
    }
    let (kind, message) = summary
        .split_once(':')
        .map(|(kind, message)| (kind.trim(), Some(message.trim())))
        .unwrap_or((summary, fallback.map(str::trim)));
    if kind.is_empty() {
        return None;
    }
    Some(json!({
        "kind": "error",
        "error": {
            "kind": kind,
            "message": message.filter(|value| !value.is_empty()),
        }
    }))
}

fn agent_scope(span: &BaselineSpan, by_id: &HashMap<String, BaselineSpan>) -> Option<String> {
    let mut parent = span.parent_span_id.as_deref();
    let mut visited = HashSet::new();
    while let Some(parent_id) = parent {
        if !visited.insert(parent_id.to_owned()) {
            return None;
        }
        let candidate = by_id.get(parent_id)?;
        if candidate.debrix_kind.as_deref() == Some("agent") {
            return candidate
                .attributes
                .get(semconv::attr::AGENT_NAME)
                .cloned()
                .or_else(|| Some(candidate.name.clone()));
        }
        parent = candidate.parent_span_id.as_deref();
    }
    None
}

fn preview_text(value: &Value) -> Result<String, FailureServiceError> {
    let serialized = serde_json::to_string(value)
        .map_err(|_| FailureServiceError::internal("serialize_boundary_preview", false))?;
    Ok(if serialized.chars().count() > 240 {
        format!("{}…", serialized.chars().take(239).collect::<String>())
    } else {
        serialized
    })
}

fn tool_candidates_from_span(
    span: &BaselineSpan,
    by_id: &HashMap<String, BaselineSpan>,
) -> Result<
    (
        Option<BranchBoundaryCandidate>,
        Option<BranchBoundaryCandidate>,
    ),
    FailureServiceError,
> {
    let operation_kind = match span.debrix_kind.as_deref() {
        Some("tool") => OperationKind::Tool,
        Some("mcp") => OperationKind::Mcp,
        _ => return Ok((None, None)),
    };
    let sequence_index = span
        .attributes
        .get(semconv::attr::REPLAY_SEQUENCE_INDEX)
        .ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "span",
                &span.span_id,
                "controlled result evidence is missing its replay sequence",
            )
        })?
        .parse::<i64>()
        .ok()
        .filter(|value| *value >= 0)
        .ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "span",
                &span.span_id,
                "controlled result evidence has an invalid replay sequence",
            )
        })?;
    let operation_name = span
        .attributes
        .get(if operation_kind == OperationKind::Mcp {
            semconv::attr::MCP_TOOL
        } else {
            semconv::attr::TOOL_NAME
        })
        .cloned()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| span.name.clone());
    if operation_name.trim().is_empty() {
        return Err(FailureServiceError::evidence_corrupt(
            "span",
            &span.span_id,
            "controlled result evidence has no operation name",
        ));
    }
    let operation_server = span
        .attributes
        .get(semconv::attr::MCP_SERVER)
        .cloned()
        .filter(|value| !value.trim().is_empty());
    let scope = agent_scope(span, by_id);

    let input_candidate = if let Some(raw_input) = span.attributes.get(semconv::attr::REPLAY_INPUT)
    {
        let recorded_value = serde_json::from_str::<Value>(raw_input).map_err(|_| {
            FailureServiceError::evidence_corrupt(
                "span",
                &span.span_id,
                "recorded replay input is not valid JSON",
            )
        })?;
        if !recorded_value.is_object() {
            return Err(FailureServiceError::evidence_corrupt(
                "span",
                &span.span_id,
                "recorded replay input must be a JSON object",
            ));
        }
        let descriptor =
            if let Some(raw) = span.attributes.get(semconv::attr::REPLAY_INPUT_DESCRIPTOR) {
                let descriptor = serde_json::from_str::<Value>(raw).map_err(|_| {
                    FailureServiceError::evidence_corrupt(
                        "span",
                        &span.span_id,
                        "recorded input descriptor is not valid JSON",
                    )
                })?;
                let object = descriptor.as_object().ok_or_else(|| {
                    FailureServiceError::evidence_corrupt(
                        "span",
                        &span.span_id,
                        "recorded input descriptor must be an object",
                    )
                })?;
                if object.get("schemaVersion").and_then(Value::as_u64) != Some(1)
                    || object.get("operationKind").and_then(Value::as_str)
                        != Some(operation_kind.as_str())
                    || object.get("jsonKind").and_then(Value::as_str) != Some("object")
                    || !object.get("parameters").is_some_and(Value::is_array)
                {
                    return Err(FailureServiceError::evidence_corrupt(
                        "span",
                        &span.span_id,
                        "recorded input descriptor is incompatible",
                    ));
                }
                descriptor
            } else {
                json!({
                    "schemaVersion": 1,
                    "operationKind": operation_kind.as_str(),
                    "jsonKind": "object",
                    "parameters": [],
                })
            };
        Some(BranchBoundaryCandidate {
            span_id: span.span_id.clone(),
            boundary_kind: BoundaryKind::Input,
            operation_kind,
            operation_name: operation_name.clone(),
            operation_server: operation_server.clone(),
            agent_scope: scope.clone(),
            sequence_index,
            preview: preview_text(&recorded_value)?,
            recorded_value,
            descriptor,
        })
    } else {
        None
    };

    let outcome = if let Some(raw) = span.attributes.get(semconv::attr::REPLAY_OUTPUT) {
        let value = serde_json::from_str::<Value>(raw).map_err(|_| {
            FailureServiceError::evidence_corrupt(
                "span",
                &span.span_id,
                "recorded replay output is not valid JSON",
            )
        })?;
        if let Some(envelope) = error_envelope(&value) {
            Some((BoundaryKind::Error, envelope))
        } else {
            Some((
                BoundaryKind::Result,
                json!({"kind": "result", "value": value}),
            ))
        }
    } else if span.status_code == 2 {
        let summary = span
            .attributes
            .get(semconv::attr::ERROR_SUMMARY)
            .map(String::as_str)
            .or(span.status_message.as_deref());
        let Some(summary) = summary else {
            return Ok((input_candidate, None));
        };
        let Some(envelope) = error_from_summary(summary, span.status_message.as_deref()) else {
            return Ok((input_candidate, None));
        };
        Some((BoundaryKind::Error, envelope))
    } else {
        None
    };

    let Some((boundary_kind, recorded_value)) = outcome else {
        return Ok((input_candidate, None));
    };
    let value_kind = if boundary_kind == BoundaryKind::Result {
        recorded_value.get("value").map(json_kind).unwrap_or("null")
    } else {
        "error"
    };
    let descriptor = json!({
        "schemaVersion": 1,
        "envelopeKind": boundary_kind.as_str(),
        "jsonKind": value_kind,
        "allowKindChange": false,
    });
    let output_candidate = BranchBoundaryCandidate {
        span_id: span.span_id.clone(),
        boundary_kind,
        operation_kind,
        operation_name,
        operation_server,
        agent_scope: scope,
        sequence_index,
        preview: preview_text(&recorded_value)?,
        recorded_value,
        descriptor,
    };

    Ok((input_candidate, Some(output_candidate)))
}

fn parse_full_payload(
    span: &BaselineSpan,
    inline_key: &str,
    blob_key: &str,
    legacy_key: Option<&str>,
    resolve_payload: &impl Fn(&str) -> Result<String, FailureServiceError>,
) -> Result<Option<Value>, FailureServiceError> {
    let raw = if let Some(raw) = span.attributes.get(inline_key) {
        Some(raw.clone())
    } else if let Some(blob_ref) = span.attributes.get(blob_key) {
        Some(resolve_payload(blob_ref)?)
    } else {
        legacy_key.and_then(|key| span.attributes.get(key).cloned())
    };
    raw.map(|raw| {
        serde_json::from_str(&raw).map_err(|_| {
            FailureServiceError::evidence_corrupt(
                "span",
                &span.span_id,
                "captured LLM payload is not valid JSON",
            )
        })
    })
    .transpose()
}

fn validate_captured_messages(span_id: &str, value: &Value) -> Result<(), FailureServiceError> {
    let messages = value.as_array().ok_or_else(|| {
        FailureServiceError::evidence_corrupt(
            "span",
            span_id,
            "captured LLM messages must be a JSON array",
        )
    })?;
    for (index, message) in messages.iter().enumerate() {
        let object = message.as_object().ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "span",
                span_id,
                &format!("captured LLM message {index} must be an object"),
            )
        })?;
        if object
            .get("role")
            .and_then(Value::as_str)
            .is_none_or(|role| role.trim().is_empty())
        {
            return Err(FailureServiceError::evidence_corrupt(
                "span",
                span_id,
                &format!("captured LLM message {index} has no role"),
            ));
        }
    }
    Ok(())
}

fn llm_candidates_from_span(
    span: &BaselineSpan,
    by_id: &HashMap<String, BaselineSpan>,
    resolve_payload: &impl Fn(&str) -> Result<String, FailureServiceError>,
) -> Result<
    (
        Option<BranchBoundaryCandidate>,
        Option<BranchBoundaryCandidate>,
    ),
    FailureServiceError,
> {
    let sequence_index = span
        .attributes
        .get(semconv::attr::REPLAY_SEQUENCE_INDEX)
        .and_then(|value| value.parse::<i64>().ok())
        .filter(|value| *value >= 0)
        .ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "span",
                &span.span_id,
                "captured LLM evidence is missing a valid replay sequence",
            )
        })?;
    let operation_name = span.name.trim();
    if operation_name.is_empty() {
        return Err(FailureServiceError::evidence_corrupt(
            "span",
            &span.span_id,
            "captured LLM evidence has no operation name",
        ));
    }
    let scope = agent_scope(span, by_id);
    let captured_messages = parse_full_payload(
        span,
        semconv::attr::MESSAGES,
        semconv::attr::MESSAGES_BLOB_REF,
        None,
        resolve_payload,
    )?;
    let captured_request = span
        .attributes
        .get(semconv::attr::REPLAY_INPUT)
        .map(|raw| {
            serde_json::from_str::<Value>(raw).map_err(|_| {
                FailureServiceError::evidence_corrupt(
                    "span",
                    &span.span_id,
                    "captured LLM request is not valid JSON",
                )
            })
        })
        .transpose()?;
    let request = match (captured_messages, captured_request) {
        (Some(messages), request) => {
            let messages = messages.get("messages").cloned().unwrap_or(messages);
            validate_captured_messages(&span.span_id, &messages)?;
            let mut request = request
                .and_then(|value| value.as_object().cloned())
                .unwrap_or_default();
            request.insert("messages".into(), messages);
            Some(Value::Object(request))
        }
        (None, Some(request)) => {
            let messages = request
                .get("messages")
                .cloned()
                .unwrap_or_else(|| request.clone());
            validate_captured_messages(&span.span_id, &messages)?;
            Some(if request.is_object() {
                request
            } else {
                json!({"messages": messages})
            })
        }
        (None, None) => None,
    };
    let message_candidate = request
        .map(|recorded_value| {
            let parameters = recorded_value
                .as_object()
                .into_iter()
                .flatten()
                .map(|(name, value)| {
                    json!({
                        "name": name,
                        "kind": if name == "messages" { "sequence" } else { "model_request_field" },
                        "required": true,
                        "hasDefault": false,
                        "editable": true,
                        "jsonKind": json_kind(value),
                    })
                })
                .collect::<Vec<_>>();
            Ok::<_, FailureServiceError>(BranchBoundaryCandidate {
                span_id: span.span_id.clone(),
                boundary_kind: BoundaryKind::Messages,
                operation_kind: OperationKind::Llm,
                operation_name: operation_name.to_owned(),
                operation_server: None,
                agent_scope: scope.clone(),
                sequence_index,
                preview: preview_text(&recorded_value)?,
                recorded_value,
                descriptor: json!({
                    "schemaVersion": 1,
                    "operationKind": "llm",
                    "jsonKind": "object",
                    "parameters": parameters,
                }),
            })
        })
        .transpose()?;

    let response = parse_full_payload(
        span,
        semconv::attr::RESPONSE,
        semconv::attr::RESPONSE_BLOB_REF,
        Some(semconv::attr::REPLAY_OUTPUT),
        resolve_payload,
    )?
    .map(|value| {
        let object = value.as_object().ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "span",
                &span.span_id,
                "captured model output must be a JSON object",
            )
        })?;
        if !object.get("content").is_some_and(Value::is_string) {
            return Err(FailureServiceError::evidence_corrupt(
                "span",
                &span.span_id,
                "captured model output content must be a string",
            ));
        }
        Ok::<_, FailureServiceError>(value)
    })
    .transpose()?;
    let output_candidate = response
        .map(|response| {
            let recorded_value = json!({"kind":"result","value":response});
            Ok::<_, FailureServiceError>(BranchBoundaryCandidate {
                span_id: span.span_id.clone(),
                boundary_kind: BoundaryKind::ModelOutput,
                operation_kind: OperationKind::Llm,
                operation_name: operation_name.to_owned(),
                operation_server: None,
                agent_scope: scope,
                sequence_index,
                preview: preview_text(&recorded_value)?,
                recorded_value,
                descriptor: json!({
                    "schemaVersion": 1,
                    "envelopeKind": "result",
                    "jsonKind": "object",
                    "allowKindChange": false,
                    "shapePolicy": "recorded_recursive",
                }),
            })
        })
        .transpose()?;
    Ok((message_candidate, output_candidate))
}

fn candidates_from_spans_with_payloads(
    spans: Vec<BaselineSpan>,
    resolve_payload: &impl Fn(&str) -> Result<String, FailureServiceError>,
) -> Result<Vec<BranchBoundaryCandidate>, FailureServiceError> {
    let by_id = spans
        .iter()
        .cloned()
        .map(|span| (span.span_id.clone(), span))
        .collect::<HashMap<_, _>>();
    let mut operations = spans
        .iter()
        .filter(|span| matches!(span.debrix_kind.as_deref(), Some("tool" | "mcp" | "llm")))
        .map(|span| {
            let sequence = span
                .attributes
                .get(semconv::attr::REPLAY_SEQUENCE_INDEX)
                .and_then(|value| value.parse::<i64>().ok())
                .filter(|value| *value >= 0)
                .ok_or_else(|| {
                    FailureServiceError::evidence_corrupt(
                        "span",
                        &span.span_id,
                        "controlled result evidence is missing a valid replay sequence",
                    )
                })?;
            Ok((sequence, span))
        })
        .collect::<Result<Vec<_>, FailureServiceError>>()?;
    operations.sort_by(|left, right| {
        left.0
            .cmp(&right.0)
            .then(left.1.span_id.cmp(&right.1.span_id))
    });
    if operations.windows(2).any(|pair| pair[0].0 == pair[1].0) {
        return Err(FailureServiceError::evidence_corrupt(
            "snapshot",
            "replay_sequence",
            "multiple controlled spans share one replay sequence",
        ));
    }

    let mut candidates = Vec::new();
    for (_, span) in operations {
        let (input, outcome) = if span.debrix_kind.as_deref() == Some("llm") {
            llm_candidates_from_span(span, &by_id, resolve_payload)?
        } else {
            tool_candidates_from_span(span, &by_id)?
        };
        if let Some(input) = input {
            candidates.push(input);
        }
        let Some(outcome) = outcome else {
            // A later breakpoint cannot be reached deterministically when an
            // earlier controlled outcome cannot be frozen.
            break;
        };
        candidates.push(outcome);
    }
    Ok(candidates)
}

#[cfg(test)]
fn candidates_from_spans(
    spans: Vec<BaselineSpan>,
) -> Result<Vec<BranchBoundaryCandidate>, FailureServiceError> {
    candidates_from_spans_with_payloads(spans, &|blob_ref| {
        Err(FailureServiceError::evidence_corrupt(
            "payload_pin",
            blob_ref,
            "captured payload resolver is unavailable",
        ))
    })
}

fn compile_boundary_rules(
    candidates: Vec<BranchBoundaryCandidate>,
    selected_span_id: &str,
    selected_boundary_kind: BoundaryKind,
) -> Result<Vec<CreateBoundaryRuleInput>, FailureServiceError> {
    let selected = candidates
        .iter()
        .find(|candidate| {
            candidate.span_id == selected_span_id
                && candidate.boundary_kind == selected_boundary_kind
        })
        .ok_or_else(|| {
            FailureServiceError::validation(
                "selectedBoundary",
                "must identify an eligible captured input, result, or error",
            )
        })?;
    let selected_sequence = selected.sequence_index;
    Ok(candidates
        .into_iter()
        .filter(|candidate| {
            (candidate.sequence_index < selected_sequence
                && matches!(
                    candidate.boundary_kind,
                    BoundaryKind::Result | BoundaryKind::Error | BoundaryKind::ModelOutput
                ))
                || (candidate.sequence_index == selected_sequence
                    && candidate.span_id == selected_span_id
                    && candidate.boundary_kind == selected_boundary_kind)
        })
        .map(|candidate| CreateBoundaryRuleInput {
            role: if candidate.sequence_index == selected_sequence {
                BoundaryRole::Selected
            } else {
                BoundaryRole::Frozen
            },
            boundary_kind: candidate.boundary_kind,
            operation_kind: candidate.operation_kind,
            operation_name: candidate.operation_name,
            operation_server: candidate.operation_server,
            agent_scope: candidate.agent_scope,
            sequence_index: candidate.sequence_index,
            baseline_span_id: candidate.span_id,
            baseline_event_id: None,
            recorded_value: candidate.recorded_value,
            descriptor: candidate.descriptor,
        })
        .collect())
}

fn compile_experiment_boundary_rules(
    candidates: Vec<BranchBoundaryCandidate>,
    selections: &[(String, BoundaryKind)],
) -> Result<Vec<CreateBoundaryRuleInput>, FailureServiceError> {
    if selections.is_empty() {
        return Err(FailureServiceError::validation(
            "breakpoints",
            "must contain at least one captured boundary",
        ));
    }
    if selections.len() > 20 {
        return Err(FailureServiceError::validation(
            "breakpoints",
            "must contain at most 20 captured boundaries",
        ));
    }

    let requested = selections.iter().cloned().collect::<HashSet<_>>();
    if requested.len() != selections.len() {
        return Err(FailureServiceError::validation(
            "breakpoints",
            "must not contain duplicate boundaries",
        ));
    }
    let selected_candidates = candidates
        .iter()
        .filter(|candidate| {
            requested.contains(&(candidate.span_id.clone(), candidate.boundary_kind))
        })
        .collect::<Vec<_>>();
    if selected_candidates.len() != requested.len() {
        return Err(FailureServiceError::validation(
            "breakpoints",
            "must identify eligible captured Tool, MCP, or LLM boundaries",
        ));
    }
    let selected_sequences = selected_candidates
        .iter()
        .map(|candidate| candidate.sequence_index)
        .collect::<HashSet<_>>();
    if selected_sequences.len() != selected_candidates.len() {
        return Err(FailureServiceError::validation(
            "breakpoints",
            "must contain at most one boundary for each recorded operation",
        ));
    }
    let first_sequence = selected_candidates
        .iter()
        .map(|candidate| candidate.sequence_index)
        .min()
        .expect("non-empty selected candidates");

    Ok(candidates
        .into_iter()
        .filter(|candidate| {
            requested.contains(&(candidate.span_id.clone(), candidate.boundary_kind))
                || (candidate.sequence_index < first_sequence
                    && matches!(
                        candidate.boundary_kind,
                        BoundaryKind::Result | BoundaryKind::Error | BoundaryKind::ModelOutput
                    ))
        })
        .map(|candidate| CreateBoundaryRuleInput {
            role: if requested.contains(&(candidate.span_id.clone(), candidate.boundary_kind)) {
                BoundaryRole::Selected
            } else {
                BoundaryRole::Frozen
            },
            boundary_kind: candidate.boundary_kind,
            operation_kind: candidate.operation_kind,
            operation_name: candidate.operation_name,
            operation_server: candidate.operation_server,
            agent_scope: candidate.agent_scope,
            sequence_index: candidate.sequence_index,
            baseline_span_id: candidate.span_id,
            baseline_event_id: None,
            recorded_value: candidate.recorded_value,
            descriptor: candidate.descriptor,
        })
        .collect())
}

fn original_spans(snapshot: &crate::failures::EvidenceSnapshot) -> Vec<BaselineSpan> {
    snapshot
        .spans
        .iter()
        .map(|span| BaselineSpan {
            span_id: span.span_id.clone(),
            parent_span_id: span.parent_span_id.clone(),
            name: span.name.clone(),
            debrix_kind: span.debrix_kind.clone(),
            status_code: span.status_code,
            status_message: span.status_message.clone(),
            attributes: span
                .attributes
                .iter()
                .map(|attribute| (attribute.key.clone(), attribute.value.clone()))
                .collect(),
        })
        .collect()
}

fn execution_spans(
    snapshot: &BranchExecutionSnapshot,
) -> Result<Vec<BaselineSpan>, FailureServiceError> {
    let spans = snapshot
        .canonical
        .get("spans")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "branch_execution_snapshot",
                &snapshot.id,
                "canonical spans are missing",
            )
        })?;
    spans
        .iter()
        .map(|span| {
            let object = span.as_object().ok_or_else(|| {
                FailureServiceError::evidence_corrupt(
                    "branch_execution_snapshot",
                    &snapshot.id,
                    "canonical span is not an object",
                )
            })?;
            let span_id = object
                .get("spanId")
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .ok_or_else(|| {
                    FailureServiceError::evidence_corrupt(
                        "branch_execution_snapshot",
                        &snapshot.id,
                        "canonical span ID is missing",
                    )
                })?
                .to_owned();
            let attributes = object
                .get("attributes")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    FailureServiceError::evidence_corrupt(
                        "branch_execution_snapshot",
                        &snapshot.id,
                        "canonical span attributes are missing",
                    )
                })?
                .iter()
                .filter_map(|attribute| {
                    Some((
                        attribute.get("key")?.as_str()?.to_owned(),
                        attribute.get("value")?.as_str()?.to_owned(),
                    ))
                })
                .collect();
            Ok(BaselineSpan {
                span_id,
                parent_span_id: object
                    .get("parentSpanId")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                name: object
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                debrix_kind: object
                    .get("debrixKind")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                status_code: object
                    .get("statusCode")
                    .and_then(Value::as_i64)
                    .unwrap_or_default(),
                status_message: object
                    .get("statusMessage")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                attributes,
            })
        })
        .collect()
}

fn execution_payloads(
    snapshot: &BranchExecutionSnapshot,
) -> Result<HashMap<String, bool>, FailureServiceError> {
    snapshot
        .canonical
        .get("payloads")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "branch_execution_snapshot",
                &snapshot.id,
                "canonical payload pins are missing",
            )
        })?
        .iter()
        .map(|payload| {
            let sha = payload
                .get("sha256")
                .and_then(Value::as_str)
                .filter(|sha| {
                    sha.len() == 64
                        && sha
                            .bytes()
                            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
                })
                .ok_or_else(|| {
                    FailureServiceError::evidence_corrupt(
                        "branch_execution_snapshot",
                        &snapshot.id,
                        "canonical payload pin has an invalid digest",
                    )
                })?
                .to_owned();
            let truncated = payload
                .get("truncated")
                .and_then(Value::as_bool)
                .ok_or_else(|| {
                    FailureServiceError::evidence_corrupt(
                        "branch_execution_snapshot",
                        &snapshot.id,
                        "canonical payload pin has no truncation state",
                    )
                })?;
            Ok((sha, truncated))
        })
        .collect()
}

pub fn preview_boundaries(
    db: &Db,
    blobs: &BlobStore,
    input: PreviewBranchBoundariesInput,
) -> Result<BranchBoundaryPreview, FailureServiceError> {
    let (baseline_kind, baseline_snapshot_id, baseline_digest, spans, payloads) =
        if let Some(parent_branch_id) = input.parent_branch_id.as_ref() {
            let graph = db.read_branch_graph(&input.failure_id)?;
            let parent = graph
                .nodes
                .iter()
                .find(|node| node.branch.id == *parent_branch_id)
                .ok_or_else(|| {
                    FailureServiceError::invalid_parent(
                        Some(parent_branch_id.as_str()),
                        "parent branch does not exist in this Failure",
                    )
                })?;
            let snapshot_id = parent
                .latest_attempt
                .as_ref()
                .filter(|attempt| attempt.status == BranchAttemptStatus::Completed)
                .and_then(|attempt| attempt.result_snapshot_id.as_ref())
                .ok_or_else(|| FailureServiceError::parent_not_complete(parent_branch_id.as_str()))?
                .clone();
            let snapshot = db
                .read_branch_execution_snapshot(&snapshot_id)?
                .ok_or_else(|| {
                    FailureServiceError::parent_not_complete(parent_branch_id.as_str())
                })?;
            if snapshot.failure_id != input.failure_id || snapshot.branch_id != *parent_branch_id {
                return Err(FailureServiceError::invalid_parent(
                    Some(parent_branch_id.as_str()),
                    "parent result snapshot ownership is invalid",
                ));
            }
            (
                BaselineKind::BranchResult,
                snapshot.id.clone(),
                snapshot.digest_sha256.clone(),
                execution_spans(&snapshot)?,
                execution_payloads(&snapshot)?,
            )
        } else {
            let detail = db.get_failure_detail(blobs, &input.failure_id)?;
            let payloads = detail
                .snapshot
                .payload_pins
                .iter()
                .map(|pin| (pin.sha256.clone(), pin.truncated))
                .collect();
            (
                BaselineKind::Original,
                detail.snapshot.summary.id.clone(),
                detail.snapshot.summary.digest_sha256.clone(),
                original_spans(&detail.snapshot),
                payloads,
            )
        };
    let candidates = candidates_from_spans_with_payloads(spans, &|blob_ref| {
        let sha = blob_ref.strip_prefix("sha256:").ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "payload_pin",
                blob_ref,
                "captured payload reference is not a sha256 digest",
            )
        })?;
        let truncated = payloads.get(sha).ok_or_else(|| {
            FailureServiceError::evidence_corrupt(
                "payload_pin",
                sha,
                "captured payload is not pinned by the immutable baseline",
            )
        })?;
        if *truncated {
            return Err(FailureServiceError::evidence_corrupt(
                "payload_pin",
                sha,
                "truncated payload cannot be used as an editable boundary",
            ));
        }
        let bytes = blobs.read_uncompressed(sha).map_err(|_| {
            FailureServiceError::evidence_corrupt(
                "payload_pin",
                sha,
                "captured payload could not be read",
            )
        })?;
        String::from_utf8(bytes).map_err(|_| {
            FailureServiceError::evidence_corrupt(
                "payload_pin",
                sha,
                "captured payload is not UTF-8",
            )
        })
    })?;
    if candidates.is_empty() {
        return Err(FailureServiceError::replay_not_available(
            "the selected baseline has no complete deterministic Tool, MCP, or LLM boundaries",
        ));
    }
    Ok(BranchBoundaryPreview {
        failure_id: input.failure_id,
        parent_branch_id: input.parent_branch_id,
        baseline_kind,
        baseline_snapshot_id,
        baseline_digest,
        candidates,
    })
}

pub fn create_controlled_branch(
    db: &Db,
    blobs: &BlobStore,
    input: CreateControlledBranchInput,
    actor: MutationActor,
) -> Result<Branch, FailureServiceError> {
    let preview = preview_boundaries(
        db,
        blobs,
        PreviewBranchBoundariesInput {
            failure_id: input.failure_id.clone(),
            parent_branch_id: input.parent_branch_id.clone(),
        },
    )?;
    let boundary_rules = compile_boundary_rules(
        preview.candidates,
        &input.selected_span_id,
        input.selected_boundary_kind,
    )?;
    create(
        db,
        CreateBranchInput {
            failure_id: input.failure_id,
            parent_branch_id: input.parent_branch_id,
            title: input.title,
            hypothesis: input.hypothesis,
            change_summary: input.change_summary,
            constants: input.constants,
            boundary_rules,
        },
        actor,
    )
}

pub fn create_experiment_session(
    db: &Db,
    blobs: &BlobStore,
    input: CreateExperimentSessionInput,
    actor: MutationActor,
) -> Result<ExperimentSession, FailureServiceError> {
    let preview = preview_boundaries(
        db,
        blobs,
        PreviewBranchBoundariesInput {
            failure_id: input.failure_id.clone(),
            parent_branch_id: input.parent_branch_id.clone(),
        },
    )?;
    let selections = input
        .breakpoints
        .iter()
        .map(|breakpoint| (breakpoint.span_id.clone(), breakpoint.boundary_kind))
        .collect::<Vec<_>>();
    let boundary_rules =
        compile_experiment_boundary_rules(preview.candidates.clone(), &selections)?;
    let first = preview
        .candidates
        .iter()
        .find(|candidate| {
            selections
                .iter()
                .any(|selection| selection == &(candidate.span_id.clone(), candidate.boundary_kind))
        })
        .ok_or_else(|| {
            FailureServiceError::validation(
                "breakpoints",
                "must identify at least one eligible captured boundary",
            )
        })?;
    let title = input.title.unwrap_or_else(|| {
        let suffix = if selections.len() == 1 {
            format!("{} {}", first.operation_name, first.boundary_kind.as_str())
        } else {
            format!(
                "{} breakpoints from {}",
                selections.len(),
                first.operation_name
            )
        };
        format!("Experiment · {suffix}")
    });
    let session_id = ExperimentSessionId::parse(generate_prefixed_id("experiment"))?;
    db.create_experiment_session_record(
        CreateBranchInput {
            failure_id: input.failure_id,
            parent_branch_id: input.parent_branch_id,
            title,
            hypothesis: input.expected_effect.clone(),
            change_summary: None,
            constants: input.constants,
            boundary_rules,
        },
        session_id,
        input.expected_effect,
        actor,
    )
}

pub fn get_experiment_session(
    db: &Db,
    input: GetExperimentSessionInput,
) -> Result<ExperimentSession, FailureServiceError> {
    db.read_experiment_session(input)?
        .ok_or_else(|| FailureServiceError::validation("sessionId", "does not exist"))
}

pub fn list_experiment_sessions(
    db: &Db,
    failure_id: &FailureId,
) -> Result<ExperimentSessionList, FailureServiceError> {
    db.list_experiment_sessions(failure_id)
}

pub fn arm_experiment_session(
    db: &Db,
    input: ArmExperimentSessionInput,
    actor: MutationActor,
) -> Result<ExperimentSession, FailureServiceError> {
    let session = db
        .read_experiment_session_by_id(&input.session_id)?
        .ok_or_else(|| FailureServiceError::validation("sessionId", "does not exist"))?;
    if matches!(
        session.status,
        ExperimentSessionStatus::Promoted | ExperimentSessionStatus::Discarded
    ) {
        return Err(FailureServiceError::validation(
            "sessionId",
            "must identify an unpromoted experiment session",
        ));
    }
    arm(
        db,
        ArmBranchInput {
            branch_id: session.branch.id.clone(),
        },
        actor,
    )?;
    db.read_experiment_session_by_id(&input.session_id)?
        .ok_or_else(|| FailureServiceError::internal("read_armed_experiment_session", false))
}

pub fn get_experiment_control(
    db: &Db,
    input: GetExperimentControlInput,
) -> Result<ExperimentControlView, FailureServiceError> {
    let session = db
        .read_experiment_session_by_id(&input.session_id)?
        .ok_or_else(|| FailureServiceError::validation("sessionId", "does not exist"))?;
    let occurrence = session
        .latest_attempt
        .as_ref()
        .map(|attempt| db.read_latest_control_occurrence(&attempt.id))
        .transpose()?
        .flatten();
    let decision = occurrence
        .as_ref()
        .map(|occurrence| get_decision(db, &occurrence.id))
        .transpose()?
        .flatten();
    Ok(ExperimentControlView {
        session,
        occurrence,
        decision,
    })
}

pub fn cancel_experiment_session(
    db: &Db,
    input: CancelExperimentSessionInput,
    actor: MutationActor,
) -> Result<ExperimentSession, FailureServiceError> {
    let session = db
        .read_experiment_session_by_id(&input.session_id)?
        .ok_or_else(|| FailureServiceError::validation("sessionId", "does not exist"))?;
    let Some(attempt) = session.latest_attempt.as_ref() else {
        return Err(FailureServiceError::validation(
            "sessionId",
            "must identify an experiment session with a run to cancel",
        ));
    };
    cancel_for_controller(
        db,
        CancelBranchAttemptInput {
            attempt_id: attempt.id.clone(),
            expected_version: attempt.version,
        },
        actor,
    )?;
    db.read_experiment_session_by_id(&input.session_id)?
        .ok_or_else(|| FailureServiceError::internal("read_cancelled_experiment_session", false))
}

pub fn promote_experiment_session(
    db: &Db,
    input: PromoteExperimentSessionInput,
    actor: MutationActor,
) -> Result<PromoteExperimentSessionResult, FailureServiceError> {
    db.promote_experiment_session_record(input, actor)
}

pub fn discard_experiment_session(
    db: &Db,
    input: DiscardExperimentSessionInput,
    actor: MutationActor,
) -> Result<ExperimentSession, FailureServiceError> {
    db.discard_experiment_session_record(input, actor)
}

pub fn create(
    db: &Db,
    input: CreateBranchInput,
    actor: MutationActor,
) -> Result<Branch, FailureServiceError> {
    db.create_branch_record(input, actor)
}

pub fn graph(db: &Db, failure_id: &FailureId) -> Result<BranchGraph, FailureServiceError> {
    db.read_branch_graph(failure_id)
}

pub fn control_view(
    db: &Db,
    failure_id: &FailureId,
) -> Result<BranchControlView, FailureServiceError> {
    let graph = graph(db, failure_id)?;
    let active_attempt = graph
        .nodes
        .iter()
        .filter_map(|node| node.latest_attempt.as_ref())
        .find(|attempt| attempt.status.is_active())
        .map(|summary| get_attempt(db, &summary.id))
        .transpose()?
        .flatten();
    let occurrence = active_attempt
        .as_ref()
        .map(|attempt| db.read_latest_control_occurrence(&attempt.id))
        .transpose()?
        .flatten();
    let decision = occurrence
        .as_ref()
        .map(|occurrence| get_decision(db, &occurrence.id))
        .transpose()?
        .flatten();
    let after_divergence = if let Some(attempt) = active_attempt.as_ref() {
        db.read_branch_workspace_node(GetBranchWorkspaceNodeInput {
            failure_id: failure_id.clone(),
            branch_id: attempt.branch_id.clone(),
        })?
        .attempts
        .into_iter()
        .find(|record| record.attempt.id == attempt.id)
        .is_some_and(|record| {
            record.occurrences.iter().any(|record| {
                record
                    .decision
                    .as_ref()
                    .is_some_and(|decision| decision.provenance == Some(Provenance::Edited))
            })
        })
    } else {
        false
    };
    Ok(BranchControlView {
        graph,
        active_attempt,
        occurrence,
        decision,
        after_divergence,
    })
}

pub fn workspace_node(
    db: &Db,
    input: GetBranchWorkspaceNodeInput,
) -> Result<BranchWorkspaceNode, FailureServiceError> {
    db.read_branch_workspace_node(input)
}

pub fn arm(
    db: &Db,
    input: ArmBranchInput,
    actor: MutationActor,
) -> Result<BranchAttempt, FailureServiceError> {
    db.arm_branch_record(input, actor)
}

pub fn retry(
    db: &Db,
    input: ArmBranchInput,
    actor: MutationActor,
) -> Result<BranchAttempt, FailureServiceError> {
    let branch = db
        .read_branch_by_id(&input.branch_id)?
        .ok_or_else(|| FailureServiceError::branch_not_found(input.branch_id.as_str()))?;
    let graph = db.read_branch_graph(&branch.failure_id)?;
    let latest = graph
        .nodes
        .iter()
        .find(|node| node.branch.id == input.branch_id)
        .and_then(|node| node.latest_attempt.as_ref())
        .ok_or_else(|| {
            FailureServiceError::validation(
                "branchId",
                "must have a prior terminal attempt before it can be retried",
            )
        })?;
    if latest.status.is_active() {
        return get_attempt(db, &latest.id)?
            .ok_or_else(|| FailureServiceError::internal("read_active_branch_retry", false));
    }
    arm(db, input, actor)
}

pub fn get_attempt(
    db: &Db,
    attempt_id: &BranchAttemptId,
) -> Result<Option<BranchAttempt>, FailureServiceError> {
    db.read_branch_attempt(attempt_id)
}

pub fn transition_attempt(
    db: &Db,
    input: TransitionBranchAttemptInput,
    actor: MutationActor,
) -> Result<BranchAttempt, FailureServiceError> {
    db.transition_branch_attempt_record(input, actor)
}

pub fn cancel_attempt(
    db: &Db,
    input: CancelBranchAttemptInput,
    actor: MutationActor,
) -> Result<BranchAttempt, FailureServiceError> {
    transition_attempt(
        db,
        TransitionBranchAttemptInput {
            attempt_id: input.attempt_id,
            expected_version: input.expected_version,
            next_status: BranchAttemptStatus::Cancelled,
            bound_trace_id: None,
            failure_code: None,
            failure_message: None,
        },
        actor,
    )
}

pub fn match_boundary(
    db: &Db,
    input: MatchBranchBoundaryInput,
    actor: MutationActor,
) -> Result<Option<MatchedBranchBoundary>, FailureServiceError> {
    db.match_active_branch_boundary(input, actor)
}

pub fn validate_runtime_input_contract(
    rule: &BranchBoundaryRule,
    current_input: &Value,
    current_descriptor: Option<&Value>,
) -> Result<(), FailureServiceError> {
    if !matches!(
        rule.boundary_kind,
        BoundaryKind::Input | BoundaryKind::Messages
    ) {
        return Ok(());
    }
    let Some(current_descriptor) = current_descriptor else {
        return Err(FailureServiceError::new(
            crate::failures::FailureErrorCode::SdkIncompatible,
            "The runtime did not provide the frozen input descriptor.",
            json!({"boundaryRuleId": rule.id}),
        ));
    };
    if descriptor_contract(&rule.descriptor) != descriptor_contract(current_descriptor) {
        return Err(FailureServiceError::new(
            crate::failures::FailureErrorCode::SdkIncompatible,
            "The runtime input descriptor no longer matches the frozen boundary.",
            json!({
                "boundaryRuleId": rule.id,
                "expected": rule.descriptor,
                "actual": current_descriptor,
            }),
        ));
    }

    let Some(recorded) = rule.recorded_value.as_object() else {
        return Err(FailureServiceError::evidence_corrupt(
            "branch_boundary_rule",
            &rule.id,
            "the frozen runtime input is not an object",
        ));
    };
    let Some(current) = current_input.as_object() else {
        return Err(FailureServiceError::new(
            crate::failures::FailureErrorCode::SdkIncompatible,
            "The runtime input is not compatible with the frozen boundary.",
            json!({"boundaryRuleId": rule.id, "reason": "input must be an object"}),
        ));
    };
    let shape_matches = if rule.boundary_kind == BoundaryKind::Messages {
        same_recursive_json_shape(&rule.recorded_value, current_input)
            && message_roles_match(&rule.recorded_value, current_input)
    } else {
        let recorded_keys = recorded.keys().collect::<HashSet<_>>();
        let current_keys = current.keys().collect::<HashSet<_>>();
        let kinds_match = recorded.iter().all(|(key, value)| {
            current
                .get(key)
                .is_some_and(|current| json_kind(current) == json_kind(value))
        });
        recorded_keys == current_keys && kinds_match
    };
    if !shape_matches {
        return Err(FailureServiceError::new(
            crate::failures::FailureErrorCode::SdkIncompatible,
            "The runtime input shape no longer matches the frozen boundary.",
            json!({
                "boundaryRuleId": rule.id,
                "expected": rule.recorded_value,
                "actual": current_input,
            }),
        ));
    }
    Ok(())
}

fn descriptor_contract(value: &Value) -> Value {
    match value {
        Value::Array(values) => Value::Array(values.iter().map(descriptor_contract).collect()),
        Value::Object(values) => Value::Object(
            values
                .iter()
                .filter(|(key, _)| {
                    !matches!(
                        key.as_str(),
                        "pythonType" | "editable" | "required" | "hasDefault"
                    )
                })
                .map(|(key, value)| (key.clone(), descriptor_contract(value)))
                .collect(),
        ),
        _ => value.clone(),
    }
}

pub fn is_running_live_trace(db: &Db, trace_id: &str) -> Result<bool, FailureServiceError> {
    db.is_running_live_branch_trace(trace_id)
}

pub fn finalize_ready_attempts(db: &Db, blobs: &BlobStore) -> Result<usize, FailureServiceError> {
    let attempts = db.read_ready_branch_attempts()?;
    let mut completed = 0;
    for attempt in attempts {
        let Some(result_trace_id) = attempt.bound_trace_id.clone() else {
            continue;
        };
        match complete_attempt(
            db,
            blobs,
            CompleteBranchAttemptInput {
                attempt_id: attempt.id.clone(),
                expected_version: attempt.version,
                result_trace_id,
            },
            MutationActor {
                kind: crate::failures::ActorKind::System,
                label: "Branch result ingester".into(),
            },
        ) {
            Ok(_) => completed += 1,
            Err(error) if error.code == crate::failures::FailureErrorCode::VersionConflict => {}
            Err(error) => {
                let _ = transition_attempt(
                    db,
                    TransitionBranchAttemptInput {
                        attempt_id: attempt.id,
                        expected_version: attempt.version,
                        next_status: BranchAttemptStatus::Failed,
                        bound_trace_id: None,
                        failure_code: Some("result_snapshot_failed".into()),
                        failure_message: Some(error.message.clone()),
                    },
                    MutationActor {
                        kind: crate::failures::ActorKind::System,
                        label: "Branch result ingester".into(),
                    },
                );
                return Err(error);
            }
        }
    }
    Ok(completed)
}

pub fn reserve_claim(
    db: &Db,
    input: ReserveControlClaimInput,
    actor: MutationActor,
) -> Result<ControlClaimReservation, FailureServiceError> {
    db.reserve_control_claim(input, actor)
}

pub fn register_occurrence(
    db: &Db,
    input: RegisterOccurrenceInput,
    actor: MutationActor,
) -> Result<BreakpointOccurrence, FailureServiceError> {
    db.register_control_occurrence(input, actor)
}

pub fn abandon_claim(
    db: &Db,
    input: AbandonControlClaimInput,
    actor: MutationActor,
) -> Result<BranchAttempt, FailureServiceError> {
    db.abandon_control_claim(input, actor)
}

pub fn get_occurrence(
    db: &Db,
    occurrence_id: &OccurrenceId,
) -> Result<Option<BreakpointOccurrence>, FailureServiceError> {
    db.read_control_occurrence(occurrence_id)
}

pub fn get_occurrence_for_request(
    db: &Db,
    attempt_id: &BranchAttemptId,
    request_id: &str,
) -> Result<Option<BreakpointOccurrence>, FailureServiceError> {
    db.read_control_occurrence_for_request(attempt_id, request_id)
}

pub fn get_boundary_rule(
    db: &Db,
    boundary_rule_id: &str,
) -> Result<Option<BranchBoundaryRule>, FailureServiceError> {
    db.read_branch_boundary_rule(boundary_rule_id)
}

pub fn submit_decision(
    db: &Db,
    input: SubmitDecisionInput,
    actor: MutationActor,
) -> Result<BranchDecision, FailureServiceError> {
    db.submit_branch_decision(input, actor)
}

pub fn resolve_breakpoint(
    db: &Db,
    input: ResolveBranchBreakpointInput,
    actor: MutationActor,
) -> Result<BranchControllerResult, FailureServiceError> {
    let occurrence = get_occurrence(db, &input.occurrence_id)?.ok_or_else(|| {
        FailureServiceError::control_conflict(
            "branch_occurrence",
            input.occurrence_id.as_str(),
            "occurrence does not exist",
        )
    })?;
    let rule = get_boundary_rule(db, &occurrence.boundary_rule_id)?.ok_or_else(|| {
        FailureServiceError::evidence_corrupt(
            "branch_boundary_rule",
            &occurrence.boundary_rule_id,
            "the selected occurrence no longer has a boundary rule",
        )
    })?;

    let (kind, provenance, payload) = match input.resolution {
        ControllerResolution::Recorded => {
            if input.value.is_some() {
                return Err(FailureServiceError::validation(
                    "value",
                    "must be omitted when resolution is recorded",
                ));
            }
            (
                if matches!(
                    rule.boundary_kind,
                    BoundaryKind::Input | BoundaryKind::Messages
                ) {
                    DecisionKind::Invoke
                } else {
                    DecisionKind::Return
                },
                Some(Provenance::Recorded),
                occurrence.recorded_value.clone(),
            )
        }
        ControllerResolution::Live => {
            if input.value.is_some() {
                return Err(FailureServiceError::validation(
                    "value",
                    "must be omitted when resolution is live",
                ));
            }
            (
                if matches!(
                    rule.boundary_kind,
                    BoundaryKind::Input | BoundaryKind::Messages
                ) {
                    DecisionKind::Invoke
                } else {
                    DecisionKind::Return
                },
                Some(Provenance::Live),
                occurrence.current_value.clone(),
            )
        }
        ControllerResolution::Edited => (
            if matches!(
                rule.boundary_kind,
                BoundaryKind::Input | BoundaryKind::Messages
            ) {
                DecisionKind::Invoke
            } else {
                DecisionKind::Return
            },
            Some(Provenance::Edited),
            input.value.ok_or_else(|| {
                FailureServiceError::validation("value", "is required when resolution is edited")
            })?,
        ),
        ControllerResolution::Cancel => {
            if input.value.is_some() {
                return Err(FailureServiceError::validation(
                    "value",
                    "must be omitted when resolution is cancel",
                ));
            }
            (
                DecisionKind::Cancel,
                None,
                json!({"reason": "cancelled_by_controller"}),
            )
        }
    };
    let decision = submit_decision(
        db,
        SubmitDecisionInput {
            occurrence_id: input.occurrence_id,
            kind,
            provenance,
            payload,
        },
        actor,
    )?;
    let attempt = get_attempt(db, &occurrence.attempt_id)?.ok_or_else(|| {
        FailureServiceError::control_conflict(
            "branch_attempt",
            occurrence.attempt_id.as_str(),
            "attempt does not exist",
        )
    })?;
    let occurrence = get_occurrence(db, &occurrence.id)?;
    Ok(BranchControllerResult {
        attempt,
        occurrence,
        decision: Some(decision),
    })
}

pub fn cancel_for_controller(
    db: &Db,
    input: CancelBranchAttemptInput,
    actor: MutationActor,
) -> Result<BranchControllerResult, FailureServiceError> {
    let attempt = get_attempt(db, &input.attempt_id)?.ok_or_else(|| {
        FailureServiceError::control_conflict(
            "branch_attempt",
            input.attempt_id.as_str(),
            "attempt does not exist",
        )
    })?;
    let occurrence = db.read_latest_control_occurrence(&attempt.id)?;
    let decision = occurrence
        .as_ref()
        .map(|value| get_decision(db, &value.id))
        .transpose()?
        .flatten();

    if attempt.status == BranchAttemptStatus::Cancelled {
        return Ok(BranchControllerResult {
            attempt,
            occurrence,
            decision,
        });
    }
    if attempt.status == BranchAttemptStatus::Waiting {
        let occurrence = occurrence.ok_or_else(|| {
            FailureServiceError::control_conflict(
                "branch_attempt",
                attempt.id.as_str(),
                "waiting attempt has no occurrence",
            )
        })?;
        // A terminal invoke/return decision is immutable once committed. If the
        // SDK disappears before collecting it, cancellation must still close
        // the active attempt without trying to replace that decision.
        if decision.is_some() {
            let attempt = cancel_attempt(db, input, actor)?;
            return Ok(BranchControllerResult {
                attempt,
                occurrence: Some(occurrence),
                decision,
            });
        }
        return resolve_breakpoint(
            db,
            ResolveBranchBreakpointInput {
                occurrence_id: occurrence.id,
                resolution: ControllerResolution::Cancel,
                value: None,
            },
            actor,
        );
    }

    let attempt = cancel_attempt(db, input, actor)?;
    Ok(BranchControllerResult {
        attempt,
        occurrence,
        decision,
    })
}

pub fn get_decision(
    db: &Db,
    occurrence_id: &OccurrenceId,
) -> Result<Option<BranchDecision>, FailureServiceError> {
    db.read_branch_decision(occurrence_id)
}

pub fn acknowledge_delivery(
    db: &Db,
    input: AcknowledgeDecisionInput,
    actor: MutationActor,
) -> Result<BreakpointOccurrence, FailureServiceError> {
    db.acknowledge_branch_decision(input, actor)
}

pub fn complete_attempt(
    db: &Db,
    blobs: &BlobStore,
    input: CompleteBranchAttemptInput,
    actor: MutationActor,
) -> Result<BranchExecutionSnapshot, FailureServiceError> {
    db.complete_branch_attempt(blobs, input, actor)
}

pub fn get_execution_snapshot(
    db: &Db,
    snapshot_id: &str,
) -> Result<Option<BranchExecutionSnapshot>, FailureServiceError> {
    db.read_branch_execution_snapshot(snapshot_id)
}

pub fn recover(
    db: &Db,
    input: RecoverBranchControlInput,
    actor: MutationActor,
) -> Result<BranchRecoverySummary, FailureServiceError> {
    db.recover_branch_control(input, actor)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::failures::ActorKind;

    fn span(
        id: &str,
        parent: Option<&str>,
        kind: &str,
        name: &str,
        sequence: Option<i64>,
        output: Option<&str>,
    ) -> BaselineSpan {
        let mut attributes = HashMap::new();
        if kind == "agent" {
            attributes.insert(semconv::attr::AGENT_NAME.into(), name.into());
        } else {
            attributes.insert(
                if kind == "mcp" {
                    semconv::attr::MCP_TOOL
                } else {
                    semconv::attr::TOOL_NAME
                }
                .into(),
                name.into(),
            );
        }
        if let Some(sequence) = sequence {
            attributes.insert(
                semconv::attr::REPLAY_SEQUENCE_INDEX.into(),
                sequence.to_string(),
            );
        }
        if let Some(output) = output {
            attributes.insert(semconv::attr::REPLAY_OUTPUT.into(), output.into());
        }
        BaselineSpan {
            span_id: id.into(),
            parent_span_id: parent.map(str::to_owned),
            name: name.into(),
            debrix_kind: Some(kind.into()),
            status_code: 0,
            status_message: None,
            attributes,
        }
    }

    fn with_input(mut span: BaselineSpan, input: &str) -> BaselineSpan {
        span.attributes
            .insert(semconv::attr::REPLAY_INPUT.into(), input.into());
        span.attributes.insert(
            semconv::attr::REPLAY_INPUT_DESCRIPTOR.into(),
            serde_json::to_string(&json!({
                "schemaVersion": 1,
                "operationKind": span.debrix_kind.as_deref().unwrap(),
                "jsonKind": "object",
                "parameters": []
            }))
            .unwrap(),
        );
        span
    }

    #[test]
    fn result_candidates_are_ordered_enveloped_and_scoped() {
        let mut mcp = span(
            "0000000000000003",
            Some("0000000000000001"),
            "mcp",
            "fetch",
            Some(1),
            Some(r#"{"error":"timeout","message":"slow"}"#),
        );
        mcp.attributes
            .insert(semconv::attr::MCP_SERVER.into(), "demo".into());
        let candidates = candidates_from_spans(vec![
            mcp,
            span("0000000000000001", None, "agent", "planner", None, None),
            span(
                "0000000000000002",
                Some("0000000000000001"),
                "tool",
                "lookup",
                Some(0),
                Some(r#"{"answer":1}"#),
            ),
        ])
        .unwrap();

        assert_eq!(candidates.len(), 2);
        assert_eq!(candidates[0].operation_kind, OperationKind::Tool);
        assert_eq!(candidates[0].agent_scope.as_deref(), Some("planner"));
        assert_eq!(
            candidates[0].recorded_value,
            json!({"kind":"result","value":{"answer":1}})
        );
        assert_eq!(candidates[1].boundary_kind, BoundaryKind::Error);
        assert_eq!(candidates[1].operation_server.as_deref(), Some("demo"));
        assert_eq!(
            candidates[1].recorded_value,
            json!({
                "kind":"error",
                "error":{"kind":"timeout","message":"slow"}
            })
        );
    }

    #[test]
    fn input_selection_compiles_prior_outcomes_then_one_selected_input() {
        let candidates = candidates_from_spans(vec![
            with_input(
                span(
                    "0000000000000001",
                    None,
                    "tool",
                    "first",
                    Some(0),
                    Some(r#"{"answer":1}"#),
                ),
                r#"{"query":"recorded"}"#,
            ),
            with_input(
                span(
                    "0000000000000002",
                    None,
                    "mcp",
                    "second",
                    Some(1),
                    Some(r#"{"rows":[]}"#),
                ),
                r#"{"sql":"select 1"}"#,
            ),
        ])
        .unwrap();

        assert_eq!(
            candidates
                .iter()
                .map(|candidate| (candidate.operation_name.as_str(), candidate.boundary_kind,))
                .collect::<Vec<_>>(),
            vec![
                ("first", BoundaryKind::Input),
                ("first", BoundaryKind::Result),
                ("second", BoundaryKind::Input),
                ("second", BoundaryKind::Result),
            ]
        );

        let rules =
            compile_boundary_rules(candidates, "0000000000000002", BoundaryKind::Input).unwrap();
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0].role, BoundaryRole::Frozen);
        assert_eq!(rules[0].boundary_kind, BoundaryKind::Result);
        assert_eq!(rules[1].role, BoundaryRole::Selected);
        assert_eq!(rules[1].boundary_kind, BoundaryKind::Input);
        assert_eq!(rules[1].recorded_value, json!({"sql":"select 1"}));
    }

    #[test]
    fn experiment_selection_freezes_prefix_then_keeps_every_selected_boundary() {
        let candidates = candidates_from_spans(vec![
            with_input(
                span(
                    "0000000000000001",
                    None,
                    "tool",
                    "first",
                    Some(0),
                    Some(r#"{"answer":1}"#),
                ),
                r#"{"query":"recorded"}"#,
            ),
            with_input(
                span(
                    "0000000000000002",
                    None,
                    "mcp",
                    "second",
                    Some(1),
                    Some(r#"{"rows":[]}"#),
                ),
                r#"{"sql":"select 1"}"#,
            ),
            with_input(
                span(
                    "0000000000000003",
                    None,
                    "tool",
                    "third",
                    Some(2),
                    Some(r#"{"done":true}"#),
                ),
                r#"{"topic":"recorded"}"#,
            ),
        ])
        .unwrap();

        let rules = compile_experiment_boundary_rules(
            candidates,
            &[
                ("0000000000000002".to_owned(), BoundaryKind::Input),
                ("0000000000000003".to_owned(), BoundaryKind::Result),
            ],
        )
        .unwrap();

        assert_eq!(
            rules
                .iter()
                .map(|rule| { (rule.operation_name.as_str(), rule.boundary_kind, rule.role,) })
                .collect::<Vec<_>>(),
            vec![
                ("first", BoundaryKind::Result, BoundaryRole::Frozen),
                ("second", BoundaryKind::Input, BoundaryRole::Selected),
                ("third", BoundaryKind::Result, BoundaryRole::Selected),
            ]
        );
    }

    #[test]
    fn experiment_selection_supports_five_ordered_breakpoints_in_one_run() {
        let spans = (0..5)
            .map(|index| {
                span(
                    &format!("{:016x}", index + 1),
                    None,
                    "tool",
                    &format!("step_{}", index + 1),
                    Some(index),
                    Some(r#"{"ok":true}"#),
                )
            })
            .collect::<Vec<_>>();
        let candidates = candidates_from_spans(spans).unwrap();
        let selections = (0..5)
            .map(|index| (format!("{:016x}", index + 1), BoundaryKind::Result))
            .collect::<Vec<_>>();

        let rules = compile_experiment_boundary_rules(candidates, &selections).unwrap();

        assert_eq!(rules.len(), 5);
        assert!(rules.iter().all(|rule| rule.role == BoundaryRole::Selected));
        assert_eq!(
            rules
                .iter()
                .map(|rule| rule.sequence_index)
                .collect::<Vec<_>>(),
            vec![0, 1, 2, 3, 4]
        );
    }

    #[test]
    fn llm_candidates_preserve_complete_messages_and_model_output() {
        let mut llm = span(
            "0000000000000002",
            Some("0000000000000001"),
            "llm",
            "complete",
            Some(0),
            None,
        );
        llm.attributes.insert(
            semconv::attr::MESSAGES.into(),
            serde_json::to_string(&json!([
                {"role":"developer","content":"Use tools","metadata":{"priority":2}},
                {
                    "role":"assistant",
                    "content":"",
                    "tool_calls":[{"id":"call_1","arguments":{"query":"Paris"}}]
                }
            ]))
            .unwrap(),
        );
        llm.attributes.insert(
            semconv::attr::REPLAY_INPUT.into(),
            serde_json::to_string(&json!({
                "messages": [],
                "model": "provider-model",
                "temperature": 0.2
            }))
            .unwrap(),
        );
        llm.attributes.insert(
            semconv::attr::RESPONSE.into(),
            serde_json::to_string(&json!({
                "content":"Recorded answer",
                "model":"provider-model",
                "usage":{"input_tokens":2,"output_tokens":3},
                "metadata":{"finish_reason":"stop"}
            }))
            .unwrap(),
        );
        let candidates = candidates_from_spans(vec![
            span("0000000000000001", None, "agent", "planner", None, None),
            llm,
        ])
        .unwrap();

        assert_eq!(candidates.len(), 2);
        assert_eq!(candidates[0].boundary_kind, BoundaryKind::Messages);
        assert_eq!(candidates[0].operation_kind, OperationKind::Llm);
        assert_eq!(candidates[0].agent_scope.as_deref(), Some("planner"));
        assert_eq!(
            candidates[0].recorded_value["messages"][0]["role"],
            "developer"
        );
        assert_eq!(
            candidates[0].descriptor["parameters"][0]["jsonKind"],
            "array"
        );
        assert_eq!(candidates[0].recorded_value["model"], "provider-model");
        assert_eq!(candidates[0].recorded_value["temperature"], 0.2);
        assert_eq!(candidates[1].boundary_kind, BoundaryKind::ModelOutput);
        assert_eq!(
            candidates[1].recorded_value["value"]["usage"]["output_tokens"],
            3
        );
    }

    #[test]
    fn llm_blob_candidates_require_full_resolved_payloads() {
        let mut llm = span("0000000000000001", None, "llm", "complete", Some(0), None);
        llm.attributes.insert(
            semconv::attr::MESSAGES_BLOB_REF.into(),
            "sha256:messages".into(),
        );
        llm.attributes.insert(
            semconv::attr::RESPONSE_BLOB_REF.into(),
            "sha256:response".into(),
        );
        let candidates =
            candidates_from_spans_with_payloads(vec![llm.clone()], &|reference| match reference {
                "sha256:messages" => Ok(serde_json::to_string(&json!([
                    {"role":"provider_custom","content":[{"type":"text","text":"hi"}]}
                ]))
                .unwrap()),
                "sha256:response" => Ok(serde_json::to_string(&json!({
                    "content":"answer",
                    "model":"provider",
                    "usage":{}
                }))
                .unwrap()),
                _ => unreachable!(),
            })
            .unwrap();
        assert_eq!(candidates.len(), 2);

        let error = candidates_from_spans(vec![llm]).unwrap_err();
        assert_eq!(
            error.code,
            crate::failures::FailureErrorCode::EvidenceCorrupt
        );
        assert!(error.message.contains("source evidence"));
    }

    #[test]
    fn message_selection_compiles_prior_outcomes_then_one_llm_boundary() {
        let mut llm = span("0000000000000002", None, "llm", "complete", Some(1), None);
        llm.attributes.insert(
            semconv::attr::MESSAGES.into(),
            r#"[{"role":"user","content":"question"}]"#.into(),
        );
        llm.attributes.insert(
            semconv::attr::RESPONSE.into(),
            r#"{"content":"answer","model":"provider","usage":{}}"#.into(),
        );
        let candidates = candidates_from_spans(vec![
            span(
                "0000000000000001",
                None,
                "tool",
                "lookup",
                Some(0),
                Some(r#"{"fact":"recorded"}"#),
            ),
            llm,
        ])
        .unwrap();
        let rules =
            compile_boundary_rules(candidates, "0000000000000002", BoundaryKind::Messages).unwrap();

        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0].boundary_kind, BoundaryKind::Result);
        assert_eq!(rules[0].role, BoundaryRole::Frozen);
        assert_eq!(rules[1].boundary_kind, BoundaryKind::Messages);
        assert_eq!(rules[1].role, BoundaryRole::Selected);
    }

    #[test]
    fn runtime_message_contract_accepts_equivalent_descriptor_metadata() {
        let descriptor = json!({
            "schemaVersion": 1,
            "operationKind": "llm",
            "jsonKind": "object",
            "parameters": [{
                "name": "messages",
                "kind": "sequence",
                "jsonKind": "array",
                "pythonType": "builtins.list"
            }]
        });
        let frozen_descriptor = json!({
            "schemaVersion": 1,
            "operationKind": "llm",
            "jsonKind": "object",
            "parameters": [{
                "name": "messages",
                "kind": "sequence",
                "required": true,
                "hasDefault": false,
                "editable": true,
                "jsonKind": "array"
            }]
        });
        let recorded_value = json!({
            "messages": [
                {"role":"developer","content":"Use tools","metadata":{"priority":2}},
                {
                    "role":"assistant",
                    "content":"",
                    "tool_calls":[{"id":"call_1","arguments":{"limit":2}}]
                }
            ]
        });
        let rule = BranchBoundaryRule {
            id: "rule_llm_messages".into(),
            ordinal: 0,
            role: BoundaryRole::Selected,
            boundary_kind: BoundaryKind::Messages,
            operation_kind: OperationKind::Llm,
            operation_name: "complete".into(),
            operation_server: None,
            agent_scope: None,
            sequence_index: 0,
            baseline_span_id: "0000000000000001".into(),
            baseline_event_id: None,
            recorded_value: recorded_value.clone(),
            descriptor: frozen_descriptor,
            recorded_digest: "a".repeat(64),
        };
        let edited = json!({
            "messages": [
                {"role":"developer","content":"Use approved tools","metadata":{"priority":3}},
                {
                    "role":"assistant",
                    "content":"Calling lookup",
                    "tool_calls":[{"id":"call_2","arguments":{"limit":3}}]
                }
            ]
        });
        validate_runtime_input_contract(&rule, &edited, Some(&descriptor)).unwrap();

        let mut wrong_descriptor = descriptor.clone();
        wrong_descriptor["parameters"][0]["jsonKind"] = Value::String("object".into());
        assert_eq!(
            validate_runtime_input_contract(&rule, &edited, Some(&wrong_descriptor))
                .unwrap_err()
                .code,
            crate::failures::FailureErrorCode::SdkIncompatible
        );

        let mut wrong_role = edited.clone();
        wrong_role["messages"][0]["role"] = Value::String("system".into());
        assert_eq!(
            validate_runtime_input_contract(&rule, &wrong_role, Some(&descriptor))
                .unwrap_err()
                .code,
            crate::failures::FailureErrorCode::SdkIncompatible
        );

        let mut wrong_nested_kind = edited;
        wrong_nested_kind["messages"][1]["tool_calls"][0]["arguments"]["limit"] =
            Value::String("three".into());
        assert_eq!(
            validate_runtime_input_contract(&rule, &wrong_nested_kind, Some(&descriptor))
                .unwrap_err()
                .code,
            crate::failures::FailureErrorCode::SdkIncompatible
        );
    }

    #[test]
    fn captured_exception_summary_becomes_supported_error_envelope() {
        let mut failed = span("0000000000000002", None, "tool", "lookup", Some(0), None);
        failed.status_code = 2;
        failed.attributes.insert(
            semconv::attr::ERROR_SUMMARY.into(),
            "RuntimeError: boom".into(),
        );
        let candidates = candidates_from_spans(vec![failed]).unwrap();
        assert_eq!(
            candidates[0].recorded_value,
            json!({
                "kind":"error",
                "error":{"kind":"RuntimeError","message":"boom"}
            })
        );
    }

    #[test]
    fn missing_prefix_outcome_makes_later_boundary_ineligible() {
        let candidates = candidates_from_spans(vec![
            span(
                "0000000000000001",
                None,
                "tool",
                "first",
                Some(0),
                Some("1"),
            ),
            span("0000000000000002", None, "tool", "gap", Some(1), None),
            span(
                "0000000000000003",
                None,
                "tool",
                "later",
                Some(2),
                Some("3"),
            ),
        ])
        .unwrap();
        assert_eq!(
            candidates
                .iter()
                .map(|candidate| candidate.operation_name.as_str())
                .collect::<Vec<_>>(),
            vec!["first"]
        );
    }

    #[test]
    fn duplicate_sequence_is_rejected_instead_of_ambiguously_replayed() {
        let error = candidates_from_spans(vec![
            span(
                "0000000000000001",
                None,
                "tool",
                "first",
                Some(0),
                Some("1"),
            ),
            span(
                "0000000000000002",
                None,
                "mcp",
                "second",
                Some(0),
                Some("2"),
            ),
        ])
        .unwrap_err();
        assert_eq!(
            error.code,
            crate::failures::FailureErrorCode::EvidenceCorrupt
        );
    }

    #[test]
    fn experiment_control_reads_the_draft_sessions_waiting_occurrence() {
        let db = Db::open_in_memory().unwrap();
        let failure_id = db.seed_branch_failure_for_control_test();
        let actor = MutationActor {
            kind: ActorKind::DesktopUser,
            label: "Desktop user".into(),
        };
        let session = db
            .create_experiment_session_record(
                CreateBranchInput {
                    failure_id,
                    parent_branch_id: None,
                    title: "Inspect lookup".into(),
                    hypothesis: "Changing the lookup should change the result".into(),
                    change_summary: None,
                    constants: json!({}),
                    boundary_rules: vec![CreateBoundaryRuleInput {
                        role: BoundaryRole::Selected,
                        boundary_kind: BoundaryKind::Input,
                        operation_kind: OperationKind::Tool,
                        operation_name: "lookup".into(),
                        operation_server: None,
                        agent_scope: Some("planner".into()),
                        sequence_index: 0,
                        baseline_span_id: "0000000000000001".into(),
                        baseline_event_id: None,
                        recorded_value: json!({"topic":"recorded"}),
                        descriptor: json!({
                            "schemaVersion": 1,
                            "operationKind": "tool",
                            "jsonKind": "object",
                            "parameters": []
                        }),
                    }],
                },
                ExperimentSessionId::parse(generate_prefixed_id("experiment")).unwrap(),
                "Changing the lookup should change the result".into(),
                actor.clone(),
            )
            .unwrap();
        let armed = arm_experiment_session(
            &db,
            ArmExperimentSessionInput {
                session_id: session.id.clone(),
            },
            actor.clone(),
        )
        .unwrap()
        .latest_attempt
        .unwrap();
        let trace_id = "a".repeat(32);
        transition_attempt(
            &db,
            TransitionBranchAttemptInput {
                attempt_id: armed.id.clone(),
                expected_version: armed.version,
                next_status: BranchAttemptStatus::Replaying,
                bound_trace_id: Some(trace_id.clone()),
                failure_code: None,
                failure_message: None,
            },
            MutationActor {
                kind: ActorKind::System,
                label: "Control test".into(),
            },
        )
        .unwrap();
        let canonical_request = json!({
            "request_id": "experiment_waiting",
            "trace_id": trace_id,
            "operation": {"kind": "tool", "name": "lookup"}
        });
        let claim = reserve_claim(
            &db,
            ReserveControlClaimInput {
                attempt_id: armed.id.clone(),
                request_id: "experiment_waiting".into(),
                canonical_request: canonical_request.clone(),
                expires_at: "2099-07-26T00:00:10.000Z".into(),
            },
            MutationActor {
                kind: ActorKind::System,
                label: "Control test".into(),
            },
        )
        .unwrap();
        let occurrence = register_occurrence(
            &db,
            RegisterOccurrenceInput {
                claim_id: claim.id,
                claim_token: claim.claim_token,
                attempt_id: armed.id,
                boundary_rule_id: session.branch.boundary_rules[0].id.clone(),
                request_id: "experiment_waiting".into(),
                canonical_request,
                trace_id,
                runtime_span_id: "0000000000000010".into(),
                parent_runtime_span_id: None,
                sequence_index: 0,
                current_value: json!({"topic":"recorded"}),
            },
            MutationActor {
                kind: ActorKind::System,
                label: "Control test".into(),
            },
        )
        .unwrap();

        let view = get_experiment_control(
            &db,
            GetExperimentControlInput {
                session_id: session.id,
            },
        )
        .unwrap();

        assert_eq!(view.occurrence.unwrap().id, occurrence.id);
        assert!(view.decision.is_none());
    }

    #[test]
    fn controller_can_cancel_when_committed_decision_was_not_delivered() {
        let db = Db::open_in_memory().unwrap();
        let failure_id = db.seed_branch_failure_for_control_test();
        let branch = db
            .create_branch_record(
                CreateBranchInput {
                    failure_id,
                    parent_branch_id: None,
                    title: "Pending delivery".into(),
                    hypothesis: "The SDK can disappear after a decision".into(),
                    change_summary: None,
                    constants: json!({}),
                    boundary_rules: vec![CreateBoundaryRuleInput {
                        role: BoundaryRole::Selected,
                        boundary_kind: BoundaryKind::Input,
                        operation_kind: OperationKind::Tool,
                        operation_name: "lookup".into(),
                        operation_server: None,
                        agent_scope: Some("planner".into()),
                        sequence_index: 0,
                        baseline_span_id: "0000000000000001".into(),
                        baseline_event_id: None,
                        recorded_value: json!({"topic":"does-not-exist"}),
                        descriptor: json!({
                            "schemaVersion": 1,
                            "operationKind": "tool",
                            "jsonKind": "object",
                            "parameters": [{
                                "name": "topic",
                                "kind": "positional_or_keyword",
                                "required": true,
                                "hasDefault": false,
                                "editable": true,
                                "jsonKind": "string",
                                "pythonType": "builtins.str"
                            }]
                        }),
                    }],
                },
                MutationActor {
                    kind: ActorKind::DesktopUser,
                    label: "Desktop user".into(),
                },
            )
            .unwrap();
        let armed = db
            .arm_branch_record(
                ArmBranchInput {
                    branch_id: branch.id.clone(),
                },
                MutationActor {
                    kind: ActorKind::DesktopUser,
                    label: "Desktop user".into(),
                },
            )
            .unwrap();
        let trace_id = "a".repeat(32);
        let replaying = transition_attempt(
            &db,
            TransitionBranchAttemptInput {
                attempt_id: armed.id.clone(),
                expected_version: armed.version,
                next_status: BranchAttemptStatus::Replaying,
                bound_trace_id: Some(trace_id.clone()),
                failure_code: None,
                failure_message: None,
            },
            MutationActor {
                kind: ActorKind::System,
                label: "Control test".into(),
            },
        )
        .unwrap();
        let canonical_request = json!({
            "request_id": "pending_delivery",
            "trace_id": trace_id,
            "operation": {"kind": "tool", "name": "lookup"}
        });
        let claim = reserve_claim(
            &db,
            ReserveControlClaimInput {
                attempt_id: armed.id.clone(),
                request_id: "pending_delivery".into(),
                canonical_request: canonical_request.clone(),
                expires_at: "2099-07-26T00:00:10.000Z".into(),
            },
            MutationActor {
                kind: ActorKind::System,
                label: "Control test".into(),
            },
        )
        .unwrap();
        let occurrence = register_occurrence(
            &db,
            RegisterOccurrenceInput {
                claim_id: claim.id,
                claim_token: claim.claim_token,
                attempt_id: armed.id.clone(),
                boundary_rule_id: branch.boundary_rules[0].id.clone(),
                request_id: "pending_delivery".into(),
                canonical_request,
                trace_id,
                runtime_span_id: "0000000000000010".into(),
                parent_runtime_span_id: None,
                sequence_index: 0,
                current_value: json!({"topic":"does-not-exist"}),
            },
            MutationActor {
                kind: ActorKind::System,
                label: "Control test".into(),
            },
        )
        .unwrap();
        let decision = resolve_breakpoint(
            &db,
            ResolveBranchBreakpointInput {
                occurrence_id: occurrence.id.clone(),
                resolution: ControllerResolution::Recorded,
                value: None,
            },
            MutationActor {
                kind: ActorKind::DesktopUser,
                label: "Desktop user".into(),
            },
        )
        .unwrap()
        .decision
        .unwrap();

        let cancelled = cancel_for_controller(
            &db,
            CancelBranchAttemptInput {
                attempt_id: armed.id,
                expected_version: replaying.version + 1,
            },
            MutationActor {
                kind: ActorKind::DesktopUser,
                label: "Desktop user".into(),
            },
        )
        .unwrap();

        assert_eq!(cancelled.attempt.status, BranchAttemptStatus::Cancelled);
        assert_eq!(cancelled.decision.unwrap().id, decision.id);
        assert_eq!(
            cancelled.occurrence.unwrap().state,
            OccurrenceState::Decided
        );
    }
}
