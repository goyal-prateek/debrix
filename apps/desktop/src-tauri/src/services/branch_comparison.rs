//! Deterministic, read-only FW v2 branch comparison.
//!
//! Comparisons are derived from immutable evidence on every read. They are not
//! persisted, so a digest always describes exactly the snapshots and algorithm
//! version represented by the returned value.

use std::collections::{BTreeMap, HashMap};

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::branches::{
    BaselineKind, Branch, BranchAssessment, BranchAttemptStatus, BranchComparison,
    BranchExecutionSnapshot, BranchFinding, BranchInterventionComparison, ComparisonAvailability,
    ComparisonChange, ComparisonDivergence, ComparisonFrozenRule, ComparisonOutputSummary,
    ComparisonPathRow, ComparisonSnapshotRef, ComparisonStep, ComparisonTarget,
    CreateBranchFindingInput, DeleteBranchFindingInput, GetBranchComparisonInput, Provenance,
    RecordBranchAssessmentInput, UpdateBranchFindingInput,
};
use crate::db::Db;
use crate::failures::{DeleteResult, MutationActor};
use crate::failures::{EvidencePayloadPin, EvidenceSnapshot, EvidenceSpan, FailureServiceError};
use crate::payloads::{sha256_hex, BlobStore};
use crate::semconv;

const COMPARISON_SCHEMA: &str = "debrix.branch-comparison.v1";
const COMPARISON_SCHEMA_VERSION: i64 = 1;
const OUTPUT_PREVIEW_CHARS: usize = 4_096;

#[derive(Debug, Clone)]
struct NormalizedSpan {
    span_id: String,
    parent_span_id: Option<String>,
    name: String,
    kind: i64,
    debrix_kind: Option<String>,
    status_code: i64,
    status_message: Option<String>,
    start_time_unix_nano: i64,
    service_name: Option<String>,
    attributes: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
struct NormalizedSnapshot {
    reference: ComparisonSnapshotRef,
    spans: Vec<NormalizedSpan>,
    has_error: bool,
}

fn corrupt(component: &str, identifier: &str, reason: &str) -> FailureServiceError {
    FailureServiceError::evidence_corrupt(component, identifier, reason)
}

fn json_string<'a>(
    value: &'a Value,
    key: &str,
    component: &str,
    identifier: &str,
) -> Result<&'a str, FailureServiceError> {
    value.get(key).and_then(Value::as_str).ok_or_else(|| {
        corrupt(
            component,
            identifier,
            &format!("canonical {key} is invalid"),
        )
    })
}

fn json_i64(
    value: &Value,
    key: &str,
    component: &str,
    identifier: &str,
) -> Result<i64, FailureServiceError> {
    value.get(key).and_then(Value::as_i64).ok_or_else(|| {
        corrupt(
            component,
            identifier,
            &format!("canonical {key} is invalid"),
        )
    })
}

fn optional_json_string(
    value: &Value,
    key: &str,
    component: &str,
    identifier: &str,
) -> Result<Option<String>, FailureServiceError> {
    match value.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(corrupt(
            component,
            identifier,
            &format!("canonical {key} is invalid"),
        )),
    }
}

fn validate_blob(
    blobs: &BlobStore,
    sha: &str,
    expected_bytes: i64,
    component: &str,
    identifier: &str,
) -> Result<Vec<u8>, FailureServiceError> {
    let body = blobs
        .read_uncompressed(sha)
        .map_err(|_| corrupt(component, identifier, "a pinned payload could not be read"))?;
    if body.len() as i64 != expected_bytes {
        return Err(corrupt(
            component,
            identifier,
            "a pinned payload failed its size check",
        ));
    }
    if sha256_hex(&body) != sha {
        return Err(corrupt(
            component,
            identifier,
            "a pinned payload failed its digest check",
        ));
    }
    std::str::from_utf8(&body)
        .map_err(|_| corrupt(component, identifier, "a pinned payload is not valid UTF-8"))?;
    Ok(body)
}

fn validate_original_payloads(
    blobs: &BlobStore,
    snapshot_id: &str,
    pins: &[EvidencePayloadPin],
) -> Result<(), FailureServiceError> {
    for pin in pins {
        validate_blob(
            blobs,
            &pin.sha256,
            pin.bytes,
            "evidence_snapshot",
            snapshot_id,
        )?;
    }
    Ok(())
}

fn original_snapshot(
    blobs: &BlobStore,
    snapshot: &EvidenceSnapshot,
) -> Result<NormalizedSnapshot, FailureServiceError> {
    validate_original_payloads(blobs, &snapshot.summary.id, &snapshot.payload_pins)?;
    let spans = snapshot
        .spans
        .iter()
        .map(|span| original_span(span, &snapshot.summary.id))
        .collect::<Result<Vec<_>, _>>()?;
    validate_span_graph(&spans, "evidence_snapshot", &snapshot.summary.id)?;
    Ok(NormalizedSnapshot {
        reference: ComparisonSnapshotRef {
            id: snapshot.summary.id.clone(),
            digest_sha256: snapshot.summary.digest_sha256.clone(),
            kind: BaselineKind::Original,
        },
        has_error: snapshot.trace.has_otel_error
            || snapshot.trace.manual_failed
            || spans.iter().any(|span| span.status_code == 2),
        spans,
    })
}

fn original_span(
    span: &EvidenceSpan,
    snapshot_id: &str,
) -> Result<NormalizedSpan, FailureServiceError> {
    let mut attributes = BTreeMap::new();
    for attribute in &span.attributes {
        if attributes
            .insert(attribute.key.clone(), attribute.value.clone())
            .is_some()
        {
            return Err(corrupt(
                "evidence_snapshot",
                snapshot_id,
                "span contains a duplicate attribute key",
            ));
        }
    }
    Ok(NormalizedSpan {
        span_id: span.span_id.clone(),
        parent_span_id: span.parent_span_id.clone(),
        name: span.name.clone(),
        kind: span.kind,
        debrix_kind: span.debrix_kind.clone(),
        status_code: span.status_code,
        status_message: span.status_message.clone(),
        start_time_unix_nano: span.start_time_unix_nano,
        service_name: span.service_name.clone(),
        attributes,
    })
}

fn execution_snapshot(
    blobs: &BlobStore,
    snapshot: &BranchExecutionSnapshot,
) -> Result<NormalizedSnapshot, FailureServiceError> {
    let component = "branch_execution_snapshot";
    let identifier = snapshot.id.as_str();
    let trace = snapshot
        .canonical
        .get("trace")
        .and_then(Value::as_object)
        .ok_or_else(|| corrupt(component, identifier, "canonical trace is invalid"))?;
    let manual_failed = trace
        .get("manualFailed")
        .and_then(Value::as_bool)
        .ok_or_else(|| corrupt(component, identifier, "canonical manualFailed is invalid"))?;
    let values = snapshot
        .canonical
        .get("spans")
        .and_then(Value::as_array)
        .ok_or_else(|| corrupt(component, identifier, "canonical spans are invalid"))?;
    let mut spans = Vec::with_capacity(values.len());
    for value in values {
        let attribute_values = value
            .get("attributes")
            .and_then(Value::as_array)
            .ok_or_else(|| corrupt(component, identifier, "canonical attributes are invalid"))?;
        let mut attributes = BTreeMap::new();
        for attribute in attribute_values {
            let key = json_string(attribute, "key", component, identifier)?.to_owned();
            let value = json_string(attribute, "value", component, identifier)?.to_owned();
            if attributes.insert(key, value).is_some() {
                return Err(corrupt(
                    component,
                    identifier,
                    "canonical span contains a duplicate attribute key",
                ));
            }
        }
        spans.push(NormalizedSpan {
            span_id: json_string(value, "spanId", component, identifier)?.to_owned(),
            parent_span_id: optional_json_string(value, "parentSpanId", component, identifier)?,
            name: json_string(value, "name", component, identifier)?.to_owned(),
            kind: json_i64(value, "kind", component, identifier)?,
            debrix_kind: optional_json_string(value, "debrixKind", component, identifier)?,
            status_code: json_i64(value, "statusCode", component, identifier)?,
            status_message: optional_json_string(value, "statusMessage", component, identifier)?,
            start_time_unix_nano: json_i64(value, "startTimeUnixNano", component, identifier)?,
            service_name: optional_json_string(value, "serviceName", component, identifier)?,
            attributes,
        });
    }
    let pins = snapshot
        .canonical
        .get("payloads")
        .and_then(Value::as_array)
        .ok_or_else(|| corrupt(component, identifier, "canonical payloads are invalid"))?;
    for pin in pins {
        let sha = json_string(pin, "sha256", component, identifier)?;
        let bytes = json_i64(pin, "bytes", component, identifier)?;
        if bytes < 0 || !pin.get("truncated").is_some_and(Value::is_boolean) {
            return Err(corrupt(
                component,
                identifier,
                "canonical payload metadata is invalid",
            ));
        }
        validate_blob(blobs, sha, bytes, component, identifier)?;
    }
    validate_span_graph(&spans, component, identifier)?;
    Ok(NormalizedSnapshot {
        reference: ComparisonSnapshotRef {
            id: snapshot.id.clone(),
            digest_sha256: snapshot.digest_sha256.clone(),
            kind: BaselineKind::BranchResult,
        },
        has_error: manual_failed || spans.iter().any(|span| span.status_code == 2),
        spans,
    })
}

fn validate_span_graph(
    spans: &[NormalizedSpan],
    component: &str,
    identifier: &str,
) -> Result<(), FailureServiceError> {
    let mut parents = HashMap::with_capacity(spans.len());
    for span in spans {
        if span.span_id.trim().is_empty()
            || parents
                .insert(span.span_id.as_str(), span.parent_span_id.as_deref())
                .is_some()
        {
            return Err(corrupt(
                component,
                identifier,
                "span identities are empty or duplicated",
            ));
        }
    }
    for span in spans {
        let mut visited = std::collections::HashSet::from([span.span_id.as_str()]);
        let mut parent = span.parent_span_id.as_deref();
        while let Some(parent_id) = parent.filter(|value| !value.is_empty()) {
            if !visited.insert(parent_id) {
                return Err(corrupt(
                    component,
                    identifier,
                    "span parent relationship contains a cycle",
                ));
            }
            parent = parents.get(parent_id).copied().ok_or_else(|| {
                corrupt(
                    component,
                    identifier,
                    "span parent is missing from the immutable snapshot",
                )
            })?;
        }
    }
    Ok(())
}

fn provenance(span: &NormalizedSpan) -> Result<Option<Provenance>, FailureServiceError> {
    let value = [
        semconv::attr::CONTROL_RESULT_PROVENANCE,
        semconv::attr::CONTROL_INPUT_PROVENANCE,
        semconv::attr::CONTROL_PROVENANCE,
    ]
    .iter()
    .find_map(|key| span.attributes.get(*key));
    value
        .map(|value| {
            Provenance::from_stored(value)
                .map_err(|_| corrupt("span", &span.span_id, "controlled provenance is invalid"))
        })
        .transpose()
}

fn agent_path(span: &NormalizedSpan, by_id: &HashMap<String, &NormalizedSpan>) -> Vec<String> {
    let mut path = Vec::new();
    let mut current = Some(span);
    let mut visited = std::collections::HashSet::new();
    while let Some(candidate) = current {
        if !visited.insert(candidate.span_id.as_str()) {
            break;
        }
        if candidate.debrix_kind.as_deref() == Some("agent") {
            path.push(
                candidate
                    .attributes
                    .get(semconv::attr::AGENT_NAME)
                    .cloned()
                    .unwrap_or_else(|| candidate.name.clone()),
            );
        }
        current = candidate
            .parent_span_id
            .as_ref()
            .and_then(|parent| by_id.get(parent).copied());
    }
    path.reverse();
    path
}

fn operation_name(span: &NormalizedSpan) -> String {
    match span.debrix_kind.as_deref() {
        Some("tool") => span
            .attributes
            .get(semconv::attr::TOOL_NAME)
            .cloned()
            .unwrap_or_else(|| span.name.clone()),
        Some("mcp") => span
            .attributes
            .get(semconv::attr::MCP_TOOL)
            .cloned()
            .unwrap_or_else(|| span.name.clone()),
        _ => span.name.clone(),
    }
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

fn canonicalize(value: &Value) -> Value {
    match value {
        Value::Array(values) => Value::Array(values.iter().map(canonicalize).collect()),
        Value::Object(object) => Value::Object(
            object
                .iter()
                .map(|(key, value)| (key.clone(), canonicalize(value)))
                .collect::<BTreeMap<_, _>>()
                .into_iter()
                .collect(),
        ),
        _ => value.clone(),
    }
}

fn output_summary(
    span: &NormalizedSpan,
    blobs: &BlobStore,
) -> Result<Option<ComparisonOutputSummary>, FailureServiceError> {
    let raw = if let Some(raw) = span.attributes.get(semconv::attr::REPLAY_OUTPUT) {
        Some(raw.as_bytes().to_vec())
    } else if let Some(raw) = span.attributes.get(semconv::attr::RESPONSE) {
        Some(raw.as_bytes().to_vec())
    } else if let Some(reference) = span.attributes.get(semconv::attr::RESPONSE_BLOB_REF) {
        let sha = reference.strip_prefix("sha256:").ok_or_else(|| {
            corrupt(
                "span",
                &span.span_id,
                "captured response reference is not a sha256 digest",
            )
        })?;
        let body = blobs.read_uncompressed(sha).map_err(|_| {
            corrupt(
                "span",
                &span.span_id,
                "captured response payload could not be read",
            )
        })?;
        if sha256_hex(&body) != sha {
            return Err(corrupt(
                "span",
                &span.span_id,
                "captured response payload failed its digest check",
            ));
        }
        Some(body)
    } else if let Some(error) = span.attributes.get(semconv::attr::ERROR_SUMMARY) {
        Some(
            serde_json::to_vec(&serde_json::json!({"error": error}))
                .map_err(|_| FailureServiceError::internal("serialize_comparison_error", false))?,
        )
    } else {
        None
    };
    let Some(raw) = raw else {
        return Ok(None);
    };
    let value: Value = serde_json::from_slice(&raw)
        .map_err(|_| corrupt("span", &span.span_id, "captured output is not valid JSON"))?;
    let canonical = serde_json::to_vec(&canonicalize(&value))
        .map_err(|_| FailureServiceError::internal("serialize_comparison_output", false))?;
    let rendered = String::from_utf8(canonical.clone())
        .map_err(|_| FailureServiceError::internal("render_comparison_output", false))?;
    let preview = if rendered.chars().count() > OUTPUT_PREVIEW_CHARS {
        format!(
            "{}…",
            rendered
                .chars()
                .take(OUTPUT_PREVIEW_CHARS.saturating_sub(1))
                .collect::<String>()
        )
    } else {
        rendered
    };
    Ok(Some(ComparisonOutputSummary {
        json_kind: json_kind(&value).to_owned(),
        preview,
        digest_sha256: sha256_hex(&canonical),
        bytes: canonical.len() as i64,
    }))
}

fn comparison_steps(
    snapshot: &NormalizedSnapshot,
    blobs: &BlobStore,
) -> Result<Vec<ComparisonStep>, FailureServiceError> {
    let by_id = snapshot
        .spans
        .iter()
        .map(|span| (span.span_id.clone(), span))
        .collect::<HashMap<_, _>>();
    let mut spans = snapshot.spans.iter().collect::<Vec<_>>();
    spans.sort_by(|left, right| {
        left.start_time_unix_nano
            .cmp(&right.start_time_unix_nano)
            .then(left.span_id.cmp(&right.span_id))
    });
    let mut occurrences = HashMap::<String, i64>::new();
    spans
        .into_iter()
        .map(|span| {
            let server = span.attributes.get(semconv::attr::MCP_SERVER).cloned();
            let path = agent_path(span, &by_id);
            let name = operation_name(span);
            let base_key = serde_json::to_string(&(
                span.kind,
                span.debrix_kind.as_deref(),
                name.as_str(),
                server.as_deref(),
                span.service_name.as_deref(),
                path.as_slice(),
            ))
            .map_err(|_| FailureServiceError::internal("serialize_semantic_path_key", false))?;
            let occurrence = occurrences.entry(base_key.clone()).or_default();
            *occurrence += 1;
            Ok(ComparisonStep {
                semantic_key: format!("{base_key}#{}", *occurrence),
                debrix_kind: span.debrix_kind.clone(),
                name,
                server,
                service_name: span.service_name.clone(),
                agent_path: path,
                occurrence: *occurrence,
                status_code: span.status_code,
                status_message: span.status_message.clone(),
                provenance: provenance(span)?,
                output: output_summary(span, blobs)?,
                span_id: span.span_id.clone(),
            })
        })
        .collect()
}

fn same_observation(left: &ComparisonStep, right: &ComparisonStep) -> bool {
    left.semantic_key == right.semantic_key
        && left.status_code == right.status_code
        && left.status_message == right.status_message
        && left.provenance == right.provenance
        && left.output == right.output
}

fn align(baseline: Vec<ComparisonStep>, result: Vec<ComparisonStep>) -> Vec<ComparisonPathRow> {
    let rows = baseline.len();
    let columns = result.len();
    let mut lcs = vec![vec![0usize; columns + 1]; rows + 1];
    for baseline_index in (0..rows).rev() {
        for result_index in (0..columns).rev() {
            lcs[baseline_index][result_index] =
                if baseline[baseline_index].semantic_key == result[result_index].semantic_key {
                    lcs[baseline_index + 1][result_index + 1] + 1
                } else {
                    lcs[baseline_index + 1][result_index].max(lcs[baseline_index][result_index + 1])
                };
        }
    }
    let mut path = Vec::with_capacity(rows.max(columns));
    let (mut baseline_index, mut result_index) = (0usize, 0usize);
    while baseline_index < rows || result_index < columns {
        if baseline_index < rows
            && result_index < columns
            && baseline[baseline_index].semantic_key == result[result_index].semantic_key
        {
            let change = if same_observation(&baseline[baseline_index], &result[result_index]) {
                ComparisonChange::Unchanged
            } else {
                ComparisonChange::Changed
            };
            path.push(ComparisonPathRow {
                change,
                baseline_index: Some(baseline_index as i64),
                result_index: Some(result_index as i64),
                baseline: Some(baseline[baseline_index].clone()),
                result: Some(result[result_index].clone()),
            });
            baseline_index += 1;
            result_index += 1;
        } else if result_index < columns
            && (baseline_index == rows
                || lcs[baseline_index][result_index + 1] > lcs[baseline_index + 1][result_index])
        {
            path.push(ComparisonPathRow {
                change: ComparisonChange::Added,
                baseline_index: None,
                result_index: Some(result_index as i64),
                baseline: None,
                result: Some(result[result_index].clone()),
            });
            result_index += 1;
        } else {
            path.push(ComparisonPathRow {
                change: ComparisonChange::Removed,
                baseline_index: Some(baseline_index as i64),
                result_index: None,
                baseline: Some(baseline[baseline_index].clone()),
                result: None,
            });
            baseline_index += 1;
        }
    }
    path
}

fn comparison_digest(comparison: &BranchComparison) -> Result<String, FailureServiceError> {
    let mut value = serde_json::to_value(comparison)
        .map_err(|_| FailureServiceError::internal("serialize_branch_comparison", false))?;
    let object = value
        .as_object_mut()
        .ok_or_else(|| FailureServiceError::internal("shape_branch_comparison", false))?;
    object.insert("canonicalDigest".into(), Value::Null);
    // These additive presentation fields are deliberately outside the v1
    // comparison digest so existing immutable comparison evidence remains
    // verifiable after upgrading.
    object.remove("interventionMode");
    object.remove("interventionCount");
    object.remove("skippedBoundaryCount");
    object.remove("interventions");
    let canonical = serde_json::to_vec(&canonicalize(&value))
        .map_err(|_| FailureServiceError::internal("digest_branch_comparison", false))?;
    Ok(hex::encode(Sha256::digest(canonical)))
}

fn interventions(
    branch: &Branch,
    workspace: &crate::branches::BranchWorkspaceNode,
) -> Result<Vec<BranchInterventionComparison>, FailureServiceError> {
    let selected = branch
        .boundary_rules
        .iter()
        .filter(|rule| rule.role == crate::branches::BoundaryRole::Selected)
        .collect::<Vec<_>>();
    if selected.is_empty() {
        return Err(corrupt(
            "branch",
            branch.id.as_str(),
            "selected boundary rule is missing",
        ));
    }
    let all = selected
        .into_iter()
        .map(|selected| {
            let latest_decision = workspace.attempts.first().and_then(|attempt| {
                attempt
                    .occurrences
                    .iter()
                    .find(|record| record.occurrence.boundary_rule_id == selected.id)
                    .and_then(|record| record.decision.as_ref())
            });
            BranchInterventionComparison {
                boundary_rule_id: selected.id.clone(),
                boundary_kind: selected.boundary_kind,
                operation_kind: selected.operation_kind,
                operation_name: selected.operation_name.clone(),
                sequence_index: selected.sequence_index,
                recorded_value: selected.recorded_value.clone(),
                resolved_value: latest_decision.map(|decision| decision.payload.clone()),
                decision_kind: latest_decision.map(|decision| decision.kind),
                provenance: latest_decision.and_then(|decision| decision.provenance),
                frozen_rule_count: branch
                    .boundary_rules
                    .iter()
                    .filter(|rule| rule.role == crate::branches::BoundaryRole::Frozen)
                    .count() as i64,
                frozen_rules: branch
                    .boundary_rules
                    .iter()
                    .filter(|rule| rule.role == crate::branches::BoundaryRole::Frozen)
                    .map(|rule| ComparisonFrozenRule {
                        boundary_rule_id: rule.id.clone(),
                        boundary_kind: rule.boundary_kind,
                        operation_kind: rule.operation_kind,
                        operation_name: rule.operation_name.clone(),
                        sequence_index: rule.sequence_index,
                        recorded_digest: rule.recorded_digest.clone(),
                    })
                    .collect(),
                constants: branch.constants.clone(),
            }
        })
        .collect::<Vec<_>>();
    let edited = all
        .iter()
        .filter(|item| item.provenance == Some(Provenance::Edited))
        .cloned()
        .collect::<Vec<_>>();
    Ok(if edited.is_empty() { all } else { edited })
}

fn empty_comparison(
    input: GetBranchComparisonInput,
    branch: &Branch,
    intervention: BranchInterventionComparison,
    interventions: Vec<BranchInterventionComparison>,
    availability: ComparisonAvailability,
    reason: &str,
) -> BranchComparison {
    BranchComparison {
        schema: COMPARISON_SCHEMA.to_owned(),
        schema_version: COMPARISON_SCHEMA_VERSION,
        availability,
        unavailable_reason: Some(reason.to_owned()),
        failure_id: input.failure_id,
        branch_id: input.branch_id,
        target: input.target,
        hypothesis: branch.hypothesis.clone(),
        change_summary: branch.change_summary.clone(),
        intervention_mode: branch.intervention_mode,
        intervention_count: branch.intervention_count,
        skipped_boundary_count: branch.skipped_boundary_count,
        intervention,
        interventions,
        baseline: None,
        result: None,
        path: Vec::new(),
        first_divergence: None,
        baseline_has_error: None,
        result_has_error: None,
        canonical_digest: None,
    }
}

pub fn compare(
    db: &Db,
    blobs: &BlobStore,
    input: GetBranchComparisonInput,
) -> Result<BranchComparison, FailureServiceError> {
    let workspace =
        db.read_branch_workspace_node(crate::branches::GetBranchWorkspaceNodeInput {
            failure_id: input.failure_id.clone(),
            branch_id: input.branch_id.clone(),
        })?;
    let branch = &workspace.branch;
    let interventions = interventions(branch, &workspace)?;
    let intervention = interventions
        .first()
        .cloned()
        .ok_or_else(|| corrupt("branch", branch.id.as_str(), "intervention is missing"))?;
    let Some(latest) = workspace.attempts.first() else {
        return Ok(empty_comparison(
            input,
            branch,
            intervention,
            interventions,
            ComparisonAvailability::Pending,
            "Run this branch to create a result snapshot.",
        ));
    };
    if latest.attempt.status.is_active() {
        return Ok(empty_comparison(
            input,
            branch,
            intervention,
            interventions,
            ComparisonAvailability::Pending,
            "The latest branch attempt is still running.",
        ));
    }
    if latest.attempt.status != BranchAttemptStatus::Completed {
        return Ok(empty_comparison(
            input,
            branch,
            intervention,
            interventions,
            ComparisonAvailability::Unavailable,
            latest
                .attempt
                .failure_message
                .as_deref()
                .unwrap_or("The latest branch attempt ended without a result snapshot."),
        ));
    }
    let result_snapshot_id = latest
        .attempt
        .result_snapshot_id
        .as_deref()
        .ok_or_else(|| {
            corrupt(
                "branch_attempt",
                latest.attempt.id.as_str(),
                "completed attempt has no result snapshot",
            )
        })?;
    let result_record = db
        .read_branch_execution_snapshot(result_snapshot_id)?
        .ok_or_else(|| {
            corrupt(
                "branch_attempt",
                latest.attempt.id.as_str(),
                "completed attempt result snapshot is missing",
            )
        })?;
    if result_record.failure_id != input.failure_id
        || result_record.branch_id != input.branch_id
        || result_record.attempt_id != latest.attempt.id
    {
        return Err(corrupt(
            "branch_execution_snapshot",
            &result_record.id,
            "result snapshot ownership is invalid",
        ));
    }
    let result = execution_snapshot(blobs, &result_record)?;
    let baseline = match input.target {
        ComparisonTarget::Original => {
            let detail = db.get_failure_detail(blobs, &input.failure_id)?;
            original_snapshot(blobs, &detail.snapshot)?
        }
        ComparisonTarget::Parent => match branch.baseline_kind {
            BaselineKind::Original => {
                let detail = db.get_failure_detail(blobs, &input.failure_id)?;
                if detail.snapshot.summary.id != branch.baseline_snapshot_id
                    || detail.snapshot.summary.digest_sha256 != branch.baseline_digest
                {
                    return Err(corrupt(
                        "branch",
                        branch.id.as_str(),
                        "original baseline snapshot no longer matches the branch",
                    ));
                }
                original_snapshot(blobs, &detail.snapshot)?
            }
            BaselineKind::BranchResult => {
                let record = db
                    .read_branch_execution_snapshot(&branch.baseline_snapshot_id)?
                    .ok_or_else(|| {
                        corrupt(
                            "branch",
                            branch.id.as_str(),
                            "parent baseline snapshot is missing",
                        )
                    })?;
                if record.failure_id != input.failure_id
                    || record.digest_sha256 != branch.baseline_digest
                {
                    return Err(corrupt(
                        "branch",
                        branch.id.as_str(),
                        "parent baseline snapshot ownership is invalid",
                    ));
                }
                execution_snapshot(blobs, &record)?
            }
        },
    };
    let baseline_steps = comparison_steps(&baseline, blobs)?;
    let result_steps = comparison_steps(&result, blobs)?;
    let selected = branch
        .boundary_rules
        .iter()
        .filter(|rule| rule.role == crate::branches::BoundaryRole::Selected)
        .collect::<Vec<_>>();
    let path = align(baseline_steps, result_steps);
    let first_divergence = path
        .iter()
        .enumerate()
        .find(|(_, row)| row.change != ComparisonChange::Unchanged)
        .map(|(index, row)| {
            let planned_intervention = selected.iter().any(|selected| {
                row.baseline
                    .as_ref()
                    .is_some_and(|step| step.span_id == selected.baseline_span_id)
                    || row.result.as_ref().is_some_and(|step| {
                        step.name == selected.operation_name
                            && step.server == selected.operation_server
                            && step.agent_path.last().map(String::as_str)
                                == selected.agent_scope.as_deref()
                    })
            });
            ComparisonDivergence {
                row_index: index as i64,
                reason: match row.change {
                    ComparisonChange::Changed => {
                        "The first aligned operation has a different outcome.".to_owned()
                    }
                    ComparisonChange::Added => {
                        "The result introduces the first additional operation.".to_owned()
                    }
                    ComparisonChange::Removed => {
                        "The result omits the first baseline operation.".to_owned()
                    }
                    ComparisonChange::Unchanged => unreachable!(),
                },
                planned_intervention,
            }
        });
    let mut comparison = BranchComparison {
        schema: COMPARISON_SCHEMA.to_owned(),
        schema_version: COMPARISON_SCHEMA_VERSION,
        availability: ComparisonAvailability::Ready,
        unavailable_reason: None,
        failure_id: input.failure_id,
        branch_id: input.branch_id,
        target: input.target,
        hypothesis: branch.hypothesis.clone(),
        change_summary: branch.change_summary.clone(),
        intervention_mode: branch.intervention_mode,
        intervention_count: branch.intervention_count,
        skipped_boundary_count: branch.skipped_boundary_count,
        intervention,
        interventions,
        baseline: Some(baseline.reference),
        result: Some(result.reference),
        path,
        first_divergence,
        baseline_has_error: Some(baseline.has_error),
        result_has_error: Some(result.has_error),
        canonical_digest: None,
    };
    comparison.canonical_digest = Some(comparison_digest(&comparison)?);
    Ok(comparison)
}

fn require_evidence_comparison(
    comparison: BranchComparison,
    baseline_snapshot_id: Option<&str>,
    result_snapshot_id: &str,
    digest: &str,
) -> Result<(), FailureServiceError> {
    if comparison.availability != ComparisonAvailability::Ready
        || comparison
            .result
            .as_ref()
            .map(|snapshot| snapshot.id.as_str())
            != Some(result_snapshot_id)
        || baseline_snapshot_id.is_some_and(|expected| {
            comparison
                .baseline
                .as_ref()
                .map(|snapshot| snapshot.id.as_str())
                != Some(expected)
        })
        || comparison.canonical_digest.as_deref() != Some(digest)
    {
        return Err(FailureServiceError::validation(
            "evidence.comparisonDigest",
            "must match the current immutable branch comparison",
        ));
    }
    Ok(())
}

pub fn record_assessment(
    db: &Db,
    blobs: &BlobStore,
    input: RecordBranchAssessmentInput,
    actor: MutationActor,
) -> Result<BranchAssessment, FailureServiceError> {
    let branch = db
        .read_branch_by_id(&input.branch_id)?
        .ok_or_else(|| FailureServiceError::branch_not_found(input.branch_id.as_str()))?;
    let parent = compare(
        db,
        blobs,
        GetBranchComparisonInput {
            failure_id: branch.failure_id.clone(),
            branch_id: branch.id.clone(),
            target: ComparisonTarget::Parent,
        },
    )?;
    let parent_validation = require_evidence_comparison(
        parent,
        None,
        &input.evidence.result_snapshot_id,
        &input.evidence.comparison_digest,
    );
    match parent_validation {
        Ok(()) => {}
        Err(_) if branch.parent_branch_id.is_some() => {
            require_evidence_comparison(
                compare(
                    db,
                    blobs,
                    GetBranchComparisonInput {
                        failure_id: branch.failure_id,
                        branch_id: branch.id,
                        target: ComparisonTarget::Original,
                    },
                )?,
                None,
                &input.evidence.result_snapshot_id,
                &input.evidence.comparison_digest,
            )?;
        }
        Err(error) => return Err(error),
    }
    db.record_branch_assessment(input, actor)
}

fn verify_finding_comparison(
    db: &Db,
    blobs: &BlobStore,
    branch: &Branch,
    baseline_snapshot_id: &str,
    result_snapshot_id: &str,
    digest: &str,
) -> Result<(), FailureServiceError> {
    let target = if baseline_snapshot_id == branch.baseline_snapshot_id {
        ComparisonTarget::Parent
    } else {
        ComparisonTarget::Original
    };
    require_evidence_comparison(
        compare(
            db,
            blobs,
            GetBranchComparisonInput {
                failure_id: branch.failure_id.clone(),
                branch_id: branch.id.clone(),
                target,
            },
        )?,
        Some(baseline_snapshot_id),
        result_snapshot_id,
        digest,
    )
}

pub fn create_finding(
    db: &Db,
    blobs: &BlobStore,
    input: CreateBranchFindingInput,
    actor: MutationActor,
) -> Result<BranchFinding, FailureServiceError> {
    let branch = db
        .read_branch_by_id(&input.branch_id)?
        .ok_or_else(|| FailureServiceError::branch_not_found(input.branch_id.as_str()))?;
    verify_finding_comparison(
        db,
        blobs,
        &branch,
        &input.evidence.baseline_snapshot_id,
        &input.evidence.result_snapshot_id,
        &input.evidence.comparison_digest,
    )?;
    db.create_branch_finding(input, actor)
}

pub fn update_finding(
    db: &Db,
    blobs: &BlobStore,
    input: UpdateBranchFindingInput,
    actor: MutationActor,
) -> Result<BranchFinding, FailureServiceError> {
    let current = db
        .read_branch_finding_by_id(&input.finding_id)?
        .filter(|finding| finding.branch_id == input.branch_id)
        .ok_or_else(|| FailureServiceError::branch_not_found(input.branch_id.as_str()))?;
    if current.version != input.expected_version {
        if current.body == input.body && current.evidence == input.evidence {
            return Ok(current);
        }
        return Err(FailureServiceError::version_conflict(
            "branch_finding",
            input.finding_id.as_str(),
            input.expected_version,
            current.version,
        ));
    }
    let branch = db
        .read_branch_by_id(&input.branch_id)?
        .ok_or_else(|| FailureServiceError::branch_not_found(input.branch_id.as_str()))?;
    verify_finding_comparison(
        db,
        blobs,
        &branch,
        &input.evidence.baseline_snapshot_id,
        &input.evidence.result_snapshot_id,
        &input.evidence.comparison_digest,
    )?;
    db.update_branch_finding(input, actor)
}

pub fn delete_finding(
    db: &Db,
    input: DeleteBranchFindingInput,
    actor: MutationActor,
) -> Result<DeleteResult, FailureServiceError> {
    db.delete_branch_finding(input, actor)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(key: &str, span_id: &str, status_code: i64) -> ComparisonStep {
        ComparisonStep {
            semantic_key: key.into(),
            debrix_kind: Some("tool".into()),
            name: key.into(),
            server: None,
            service_name: Some("svc".into()),
            agent_path: vec!["planner".into()],
            occurrence: 1,
            status_code,
            status_message: None,
            provenance: None,
            output: None,
            span_id: span_id.into(),
        }
    }

    #[test]
    fn semantic_alignment_ignores_runtime_ids_and_marks_insertions() {
        let path = align(
            vec![step("a#1", "baseline-a", 1), step("b#1", "baseline-b", 1)],
            vec![
                step("a#1", "result-a", 1),
                step("c#1", "result-c", 1),
                step("b#1", "result-b", 2),
            ],
        );
        assert_eq!(
            path.iter().map(|row| row.change).collect::<Vec<_>>(),
            vec![
                ComparisonChange::Unchanged,
                ComparisonChange::Added,
                ComparisonChange::Changed,
            ]
        );
        assert_eq!(path[0].baseline.as_ref().unwrap().span_id, "baseline-a");
        assert_eq!(path[0].result.as_ref().unwrap().span_id, "result-a");
    }

    #[test]
    fn output_summaries_are_canonical_and_bounded() {
        let root = std::env::temp_dir().join(format!(
            "debrix-comparison-output-{}",
            crate::failures::generate_prefixed_id("test")
        ));
        let blobs = BlobStore::open(root.clone(), 10 * 1024 * 1024).unwrap();
        let mut first = NormalizedSpan {
            span_id: "first".into(),
            parent_span_id: None,
            name: "model".into(),
            kind: 1,
            debrix_kind: Some("llm".into()),
            status_code: 1,
            status_message: None,
            start_time_unix_nano: 1,
            service_name: Some("svc".into()),
            attributes: BTreeMap::from([(
                semconv::attr::RESPONSE.into(),
                format!(r#"{{"z":"{}","a":1}}"#, "x".repeat(5_000)),
            )]),
        };
        let first_summary = output_summary(&first, &blobs).unwrap().unwrap();
        first.attributes.insert(
            semconv::attr::RESPONSE.into(),
            format!(r#"{{"a":1,"z":"{}"}}"#, "x".repeat(5_000)),
        );
        let reordered_summary = output_summary(&first, &blobs).unwrap().unwrap();
        assert_eq!(first_summary.digest_sha256, reordered_summary.digest_sha256);
        assert_eq!(first_summary.preview.chars().count(), OUTPUT_PREVIEW_CHARS);
        assert!(first_summary.preview.ends_with('…'));
        let _ = std::fs::remove_dir_all(root);
    }
}
