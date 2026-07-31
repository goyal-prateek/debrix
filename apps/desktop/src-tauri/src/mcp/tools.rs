//! MCP tool definitions and handlers.
//!
//! Observe tools talk to the DB with MCP-specific limits. Write/control tools
//! call `crate::services::*` so behavior matches Tauri.

use std::sync::OnceLock;

use chrono::{SecondsFormat, TimeZone, Utc};
use serde_json::{json, Value};

use crate::db::{FindSpansFilter, MockRuleUpsert, TraceListFilter};
use crate::failures::FailureServiceError;
use crate::semconv;
use crate::services;
use crate::services::status::AppSettingsPublic;

use super::schema;
use super::time_util::{now_ns, resolve_time_window};
use super::{branch_tools, failure_tools, verification_tools};
use super::{
    McpState, MCP_DEFAULT_LOOKBACK_SECS, MCP_FIND_SPANS_LIMIT, MCP_MAX_TRACES, MCP_QUERY_LIMIT,
};

/// Cached `tools/list` payload — rebuilt only once per process.
pub fn cached_tool_defs() -> &'static Vec<Value> {
    static DEFS: OnceLock<Vec<Value>> = OnceLock::new();
    DEFS.get_or_init(tool_defs)
}

pub struct ToolContext<'a> {
    pub state: &'a McpState,
}

#[derive(Debug)]
pub enum ToolError {
    Message(String),
    Failure(FailureServiceError),
}

impl ToolError {
    pub fn text(&self) -> String {
        match self {
            Self::Message(message) => message.clone(),
            Self::Failure(error) => error.message.clone(),
        }
    }

    pub fn structured_content(&self) -> Option<Value> {
        match self {
            Self::Message(_) => None,
            Self::Failure(error) => Some(failure_tools::public_error(error)),
        }
    }
}

impl From<String> for ToolError {
    fn from(value: String) -> Self {
        Self::Message(value)
    }
}

impl From<&str> for ToolError {
    fn from(value: &str) -> Self {
        Self::Message(value.to_owned())
    }
}

impl From<FailureServiceError> for ToolError {
    fn from(value: FailureServiceError) -> Self {
        Self::Failure(value)
    }
}

pub fn tool_defs() -> Vec<Value> {
    let mut defs = vec![
        tool(
            "list_traces",
            "List recent Debrix agent traces with optional filters.",
            json!({
                "type": "object",
                "properties": {
                    "agent_name": { "type": "string", "description": "Substring match on debrix.agent.name" },
                    "status": { "type": "string", "enum": ["ok", "error", "any"], "description": "Filter by failure status (default any)" },
                    "start_timestamp": { "type": "string", "description": "ISO 8601 start (default: lookback window)" },
                    "end_timestamp": { "type": "string", "description": "ISO 8601 end (default: now)" },
                    "text": { "type": "string", "description": "Optional text filter on agent name / service" },
                    "limit": { "type": "integer", "description": "Max traces (default/capped)" }
                }
            }),
        ),
        tool(
            "get_trace",
            "Get full span tree + details for a trace_id.",
            json!({
                "type": "object",
                "properties": {
                    "trace_id": { "type": "string" }
                },
                "required": ["trace_id"]
            }),
        ),
        tool(
            "get_latest_failed_trace",
            "Convenience: latest failed trace (OTel ERROR or manually marked).",
            json!({
                "type": "object",
                "properties": {
                    "agent_name": { "type": "string" },
                    "start_timestamp": { "type": "string" },
                    "end_timestamp": { "type": "string" }
                }
            }),
        ),
        tool(
            "find_spans",
            "Find spans by name, agent, kind, status, trace_id, and time range.",
            json!({
                "type": "object",
                "properties": {
                    "span_name": { "type": "string" },
                    "agent_name": { "type": "string" },
                    "trace_id": { "type": "string" },
                    "debrix_kind": { "type": "string", "description": "agent|llm|tool|mcp|memory|evaluation|human|custom" },
                    "has_error": { "type": "boolean" },
                    "start_timestamp": { "type": "string" },
                    "end_timestamp": { "type": "string" },
                    "limit": { "type": "integer" }
                }
            }),
        ),
        tool(
            "get_span_messages",
            "Fetch system/user/assistant/tool message payloads for a span.",
            json!({
                "type": "object",
                "properties": {
                    "span_id": { "type": "string" },
                    "trace_id": { "type": "string", "description": "If span_id omitted, pick first span with messages in this trace" }
                }
            }),
        ),
        tool(
            "get_trace_link",
            "Deep-link hint into the Debrix UI for a trace (also selects it if the app is open).",
            json!({
                "type": "object",
                "properties": {
                    "trace_id": { "type": "string" }
                },
                "required": ["trace_id"]
            }),
        ),
        tool(
            "query_schema",
            "Return SQLite schema + query handbook. Call before `query`.",
            json!({ "type": "object", "properties": {} }),
        ),
        tool(
            "query",
            "Read-only SQL SELECT against the local store (prefer `records`).",
            json!({
                "type": "object",
                "properties": {
                    "sql": { "type": "string" },
                    "start_timestamp": { "type": "string" },
                    "end_timestamp": { "type": "string" },
                    "limit": { "type": "integer" }
                },
                "required": ["sql"]
            }),
        ),
        // --- Write / control (shared services) ---
        tool(
            "get_status",
            "Debrix connectivity + health: ports, ingest/payload errors, disk usage, mocks master switch, active replay.",
            json!({ "type": "object", "properties": {} }),
        ),
        tool(
            "get_settings",
            "Read mocks master switch, replay availability, and listen ports.",
            json!({ "type": "object", "properties": {} }),
        ),
        tool(
            "mark_trace_failed",
            "Mark or clear a trace as manually failed (IDE convenience when OTel status is OK but the outcome is wrong).",
            json!({
                "type": "object",
                "properties": {
                    "trace_id": { "type": "string" },
                    "failed": { "type": "boolean", "description": "true to mark failed, false to clear" }
                },
                "required": ["trace_id", "failed"]
            }),
        ),
        tool(
            "list_mocks",
            "List Tool Mocker rules and the master mocks_enabled switch.",
            json!({ "type": "object", "properties": {} }),
        ),
        tool(
            "upsert_mock",
            "Create or update a Tool Mocker rule (local tool or MCP tool).",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Omit to create" },
                    "kind": { "type": "string", "enum": ["tool", "mcp"], "description": "Default tool" },
                    "name": { "type": "string", "description": "Tool name" },
                    "server": { "type": "string", "description": "MCP server id when kind=mcp" },
                    "enabled": { "type": "boolean" },
                    "match_args": {
                        "description": "JSON object for subset match; {} or omit = wildcard",
                        "type": ["object", "string"]
                    },
                    "mode": { "type": "string", "enum": ["fixed", "error", "timeout", "partial"] },
                    "delay_ms": { "type": "integer" },
                    "result": { "description": "Fixed/partial result (object or JSON string)" },
                    "error_kind": { "type": "string" },
                    "error_message": { "type": "string" }
                },
                "required": ["name", "mode"]
            }),
        ),
        tool(
            "set_mock_enabled",
            "Enable or disable a single mock rule by id.",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "enabled": { "type": "boolean" }
                },
                "required": ["id", "enabled"]
            }),
        ),
        tool(
            "delete_mock",
            "Delete a mock rule by id.",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string" }
                },
                "required": ["id"]
            }),
        ),
        tool(
            "set_mocks_enabled",
            "Master Tool Mocker switch. When false, all mocks passthrough; per-rule flags are preserved.",
            json!({
                "type": "object",
                "properties": {
                    "enabled": { "type": "boolean" }
                },
                "required": ["enabled"]
            }),
        ),
        tool(
            "discover_tools",
            "Discover tool/MCP names from recent spans (for writing mocks).",
            json!({
                "type": "object",
                "properties": {
                    "limit": { "type": "integer" }
                }
            }),
        ),
        tool(
            "preview_replay",
            "Preview the Deterministic Replay tape for a source trace (tools only, or tools + LLM stubs).",
            json!({
                "type": "object",
                "properties": {
                    "trace_id": { "type": "string" },
                    "mode": {
                        "type": "string",
                        "enum": ["tools", "tools_only", "tools_and_llm", "with_llm"],
                        "description": "Default tools_only"
                    }
                },
                "required": ["trace_id"]
            }),
        ),
        tool(
            "start_replay",
            "Arm a Deterministic Replay session from a source trace. Re-run the agent locally; replay beats mocks for matching tools.",
            json!({
                "type": "object",
                "properties": {
                    "trace_id": { "type": "string" },
                    "mode": {
                        "type": "string",
                        "enum": ["tools", "tools_only", "tools_and_llm", "with_llm"],
                        "description": "Default tools_only"
                    },
                    "pinned_llm_span_ids": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "LLM span ids to stub when mode is tools_and_llm; omit to pin all"
                    }
                },
                "required": ["trace_id"]
            }),
        ),
        tool(
            "cancel_replay",
            "Cancel a replay session by id, or the active session if id is omitted.",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string" }
                }
            }),
        ),
        tool(
            "get_replay_status",
            "Active replay session (if any), including result_trace_id when the replay run completed.",
            json!({ "type": "object", "properties": {} }),
        ),
        tool(
            "memory_summary",
            "Disk / payload usage summary by agent (read-only).",
            json!({ "type": "object", "properties": {} }),
        ),
    ];
    defs.extend(failure_tools::tool_defs());
    defs.extend(branch_tools::tool_defs());
    defs.extend(verification_tools::tool_defs());
    defs
}

fn tool(name: &str, description: &str, input_schema: Value) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": input_schema
    })
}

pub fn call_tool(ctx: &ToolContext<'_>, name: &str, args: &Value) -> Result<Value, ToolError> {
    if failure_tools::is_failure_tool(name) {
        return failure_tools::call_tool(ctx, name, args);
    }
    if branch_tools::is_branch_tool(name) {
        return branch_tools::call_tool(ctx, name, args);
    }
    if verification_tools::is_verification_tool(name) {
        return verification_tools::call_tool(ctx, name, args);
    }
    match name {
        "list_traces" => list_traces(ctx, args).map_err(Into::into),
        "get_trace" => get_trace(ctx, args).map_err(Into::into),
        "get_latest_failed_trace" => get_latest_failed_trace(ctx, args).map_err(Into::into),
        "find_spans" => find_spans(ctx, args).map_err(Into::into),
        "get_span_messages" => get_span_messages(ctx, args).map_err(Into::into),
        "get_trace_link" => get_trace_link(ctx, args).map_err(Into::into),
        "query_schema" => Ok(json!({ "handbook": schema::handbook() })),
        "query" => query(ctx, args).map_err(Into::into),
        "get_status" => get_status(ctx).map_err(Into::into),
        "get_settings" => get_settings(ctx).map_err(Into::into),
        "mark_trace_failed" => mark_trace_failed(ctx, args).map_err(Into::into),
        "list_mocks" => list_mocks(ctx).map_err(Into::into),
        "upsert_mock" => upsert_mock(ctx, args).map_err(Into::into),
        "set_mock_enabled" => set_mock_enabled(ctx, args).map_err(Into::into),
        "delete_mock" => delete_mock(ctx, args).map_err(Into::into),
        "set_mocks_enabled" => set_mocks_enabled(ctx, args).map_err(Into::into),
        "discover_tools" => discover_tools(ctx, args).map_err(Into::into),
        "preview_replay" => preview_replay(ctx, args).map_err(Into::into),
        "start_replay" => start_replay(ctx, args).map_err(Into::into),
        "cancel_replay" => cancel_replay(ctx, args).map_err(Into::into),
        "get_replay_status" => get_replay_status(ctx).map_err(Into::into),
        "memory_summary" => memory_summary(ctx).map_err(Into::into),
        other => Err(ToolError::Message(format!("unknown tool: {other}"))),
    }
}

fn arg_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
}

fn arg_i64(args: &Value, key: &str) -> Option<i64> {
    args.get(key)
        .and_then(|v| v.as_i64().or_else(|| v.as_u64().map(|u| u as i64)))
}

fn arg_bool(args: &Value, key: &str) -> Option<bool> {
    args.get(key).and_then(|v| v.as_bool())
}

fn list_traces(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, String> {
    let (from_ns, to_ns) = resolve_time_window(
        arg_str(args, "start_timestamp"),
        arg_str(args, "end_timestamp"),
        MCP_DEFAULT_LOOKBACK_SECS,
    )?;
    let status = arg_str(args, "status").unwrap_or("any");
    let failed_only = matches!(status, "error" | "failed");
    let mut agent = arg_str(args, "agent_name").map(|s| s.to_string());
    if agent.is_none() {
        if let Some(text) = arg_str(args, "text") {
            agent = Some(text.to_string());
        }
    }
    let limit = arg_i64(args, "limit")
        .unwrap_or(MCP_MAX_TRACES)
        .clamp(1, MCP_MAX_TRACES);

    let rows = ctx
        .state
        .db
        .list_traces(
            limit,
            TraceListFilter {
                failed_only,
                agent_name: agent,
                from_ns,
                to_ns,
            },
        )
        .map_err(|e| e.to_string())?;

    // Optional post-filter for status=ok
    let rows: Vec<_> = if status == "ok" {
        rows.into_iter().filter(|t| !t.has_error).collect()
    } else {
        rows
    };
    let count = rows.len();

    Ok(json!({
        "traces": rows,
        "count": count,
        "window": { "from_ns": from_ns, "to_ns": to_ns },
        "limit": limit
    }))
}

fn get_latest_failed_trace(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, String> {
    let (from_ns, to_ns) = resolve_time_window(
        arg_str(args, "start_timestamp"),
        arg_str(args, "end_timestamp"),
        MCP_DEFAULT_LOOKBACK_SECS,
    )?;
    let agent = arg_str(args, "agent_name").map(|s| s.to_string());
    let rows = ctx
        .state
        .db
        .list_traces(
            1,
            TraceListFilter {
                failed_only: true,
                agent_name: agent,
                from_ns,
                to_ns,
            },
        )
        .map_err(|e| e.to_string())?;
    let Some(summary) = rows.into_iter().next() else {
        return Ok(json!({
            "trace": null,
            "message": "No failed traces in the current window"
        }));
    };
    let detail = build_trace_detail(ctx, &summary.trace_id)?;
    Ok(json!({
        "summary": summary,
        "trace": detail
    }))
}

fn get_trace(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, String> {
    let trace_id = arg_str(args, "trace_id").ok_or("trace_id is required")?;
    build_trace_detail(ctx, trace_id)
}

fn build_trace_detail(ctx: &ToolContext<'_>, trace_id: &str) -> Result<Value, String> {
    let spans = ctx
        .state
        .db
        .list_spans_for_trace(trace_id)
        .map_err(|e| e.to_string())?;
    if spans.is_empty() {
        return Err(format!("trace not found: {trace_id}"));
    }
    let mut details = Vec::new();
    for span in &spans {
        let detail = ctx
            .state
            .db
            .get_span_detail(&span.span_id)
            .map_err(|e| e.to_string())?;
        // Compact attributes: drop huge legacy message bodies from tree (use get_span_messages).
        if let Some(mut d) = detail {
            d.attributes
                .retain(|a| a.key != semconv::attr::MESSAGES && a.key != semconv::attr::RESPONSE);
            details.push(d);
        }
    }
    Ok(json!({
        "trace_id": trace_id,
        "span_count": spans.len(),
        "spans": details
    }))
}

fn find_spans(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, String> {
    let (from_ns, to_ns) = resolve_time_window(
        arg_str(args, "start_timestamp"),
        arg_str(args, "end_timestamp"),
        MCP_DEFAULT_LOOKBACK_SECS,
    )?;
    let limit = arg_i64(args, "limit")
        .unwrap_or(MCP_FIND_SPANS_LIMIT)
        .clamp(1, MCP_FIND_SPANS_LIMIT);
    let rows = ctx
        .state
        .db
        .find_spans(
            limit,
            FindSpansFilter {
                span_name: arg_str(args, "span_name").map(|s| s.to_string()),
                agent_name: arg_str(args, "agent_name").map(|s| s.to_string()),
                trace_id: arg_str(args, "trace_id").map(|s| s.to_string()),
                debrix_kind: arg_str(args, "debrix_kind").map(|s| s.to_string()),
                has_error: arg_bool(args, "has_error"),
                from_ns,
                to_ns,
            },
        )
        .map_err(|e| e.to_string())?;
    let count = rows.len();
    Ok(json!({
        "spans": rows,
        "count": count,
        "window": { "from_ns": from_ns, "to_ns": to_ns }
    }))
}

fn get_span_messages(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, String> {
    let span_id = if let Some(id) = arg_str(args, "span_id") {
        id.to_string()
    } else if let Some(tid) = arg_str(args, "trace_id") {
        find_span_with_messages(ctx, tid)?
    } else {
        return Err("span_id or trace_id is required".into());
    };

    let detail = ctx
        .state
        .db
        .get_span_detail(&span_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("span not found: {span_id}"))?;

    let attr = |key: &str| {
        detail
            .attributes
            .iter()
            .find(|a| a.key == key)
            .map(|a| a.value.clone())
    };

    let messages_blob = attr(semconv::attr::MESSAGES_BLOB_REF);
    let response_blob = attr(semconv::attr::RESPONSE_BLOB_REF);
    let legacy_messages = attr(semconv::attr::MESSAGES);
    let preview = attr(semconv::attr::MESSAGES_PREVIEW);
    let response_preview = attr(semconv::attr::RESPONSE_PREVIEW);

    let messages_body = if let Some(ref bref) = messages_blob {
        Some(read_blob_text(ctx, bref)?)
    } else {
        legacy_messages.clone()
    };
    let response_body = if let Some(ref bref) = response_blob {
        Some(read_blob_text(ctx, bref)?)
    } else {
        attr(semconv::attr::RESPONSE)
    };

    Ok(json!({
        "span_id": span_id,
        "trace_id": detail.span.trace_id,
        "span_name": detail.span.name,
        "debrix_kind": detail.span.debrix_kind,
        "messages": {
            "blob_ref": messages_blob,
            "preview": preview,
            "body": messages_body,
            "truncated": attr(semconv::attr::MESSAGES_TRUNCATED),
        },
        "response": {
            "blob_ref": response_blob,
            "preview": response_preview,
            "body": response_body,
            "truncated": attr(semconv::attr::RESPONSE_TRUNCATED),
        },
        "error_summary": attr(semconv::attr::ERROR_SUMMARY),
        "status_message": detail.span.status_message,
    }))
}

fn find_span_with_messages(ctx: &ToolContext<'_>, trace_id: &str) -> Result<String, String> {
    let spans = ctx
        .state
        .db
        .list_spans_for_trace(trace_id)
        .map_err(|e| e.to_string())?;
    for span in spans {
        if let Ok(Some(detail)) = ctx.state.db.get_span_detail(&span.span_id) {
            let has = detail.attributes.iter().any(|a| {
                a.key == semconv::attr::MESSAGES_BLOB_REF
                    || a.key == semconv::attr::MESSAGES
                    || a.key == semconv::attr::MESSAGES_PREVIEW
            });
            if has {
                return Ok(span.span_id);
            }
        }
    }
    Err(format!(
        "no span with recorded messages in trace {trace_id}"
    ))
}

fn read_blob_text(ctx: &ToolContext<'_>, blob_ref: &str) -> Result<String, String> {
    let hex = parse_blob_ref(blob_ref)?;
    let _meta = ctx
        .state
        .db
        .get_payload_meta(&hex)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("payload not found: {blob_ref}"))?;
    let bytes = ctx.state.blobs.read_uncompressed(&hex)?;
    // Cap MCP payload text to 256 KiB
    const MAX: usize = 256 * 1024;
    if bytes.len() > MAX {
        let mut s = String::from_utf8_lossy(&bytes[..MAX]).into_owned();
        s.push_str("\n…[truncated for MCP]");
        return Ok(s);
    }
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

fn parse_blob_ref(blob_ref: &str) -> Result<String, String> {
    let s = blob_ref.trim();
    let hex = s.strip_prefix("sha256:").unwrap_or(s);
    if hex.len() != 64 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("invalid blob_ref: {blob_ref}"));
    }
    Ok(hex.to_ascii_lowercase())
}

fn get_trace_link(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, String> {
    let trace_id = arg_str(args, "trace_id").ok_or("trace_id is required")?;
    // Ensure trace exists
    let spans = ctx
        .state
        .db
        .list_spans_for_trace(trace_id)
        .map_err(|e| e.to_string())?;
    if spans.is_empty() {
        return Err(format!("trace not found: {trace_id}"));
    }
    let trace_start_ns = spans
        .iter()
        .map(|span| span.start_time_unix_nano)
        .min()
        .ok_or_else(|| format!("trace has no timestamp: {trace_id}"))?;
    let (since, until) = trace_link_window(trace_start_ns)?;
    ctx.state.emit_select_trace(trace_id, &since, &until);
    Ok(json!({
        "trace_id": trace_id,
        "uri": trace_deep_link(trace_id, &since, &until),
        "since": since,
        "until": until,
        "hint": "Open the uri (debrix://trace/…) to focus Debrix on this trace. If the app is already running, it was selected via MCP.",
        "mcp_url": ctx.state.snapshot().url,
        "selected_at_ns": now_ns(),
    }))
}

fn trace_deep_link(trace_id: &str, since: &str, until: &str) -> String {
    let encoded_since = since.replace(':', "%3A");
    let encoded_until = until.replace(':', "%3A");
    format!("debrix://trace/{trace_id}?since={encoded_since}&until={encoded_until}")
}

fn trace_link_window(trace_start_ns: i64) -> Result<(String, String), String> {
    const HALF_WINDOW_NS: i64 = 30 * 60 * 1_000_000_000;

    let format_ns = |value: i64| {
        let seconds = value.div_euclid(1_000_000_000);
        let nanos = value.rem_euclid(1_000_000_000) as u32;
        Utc.timestamp_opt(seconds, nanos)
            .single()
            .map(|timestamp| timestamp.to_rfc3339_opts(SecondsFormat::Millis, true))
            .ok_or_else(|| "trace timestamp is outside the supported range".to_string())
    };

    Ok((
        format_ns(trace_start_ns.saturating_sub(HALF_WINDOW_NS))?,
        format_ns(trace_start_ns.saturating_add(HALF_WINDOW_NS))?,
    ))
}

fn query(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, String> {
    let sql = arg_str(args, "sql").ok_or("sql is required")?;
    let (from_ns, to_ns) = resolve_time_window(
        arg_str(args, "start_timestamp"),
        arg_str(args, "end_timestamp"),
        MCP_DEFAULT_LOOKBACK_SECS,
    )?;
    let limit = arg_i64(args, "limit")
        .unwrap_or(MCP_QUERY_LIMIT)
        .clamp(1, MCP_QUERY_LIMIT);
    let rows = ctx
        .state
        .db
        .query_readonly_sql(sql, from_ns, to_ns, limit)
        .map_err(|e| e.to_string())?;
    let count = rows.len();
    Ok(json!({
        "rows": rows,
        "count": count,
        "limit": limit,
        "window": { "from_ns": from_ns, "to_ns": to_ns }
    }))
}

fn get_status(ctx: &ToolContext<'_>) -> Result<Value, String> {
    let status = services::status::snapshot(
        &ctx.state.db,
        &ctx.state.blobs,
        &ctx.state.data_dir,
        &ctx.state.health,
        &ctx.state.ports,
    )?;
    Ok(json!(status))
}

fn get_settings(ctx: &ToolContext<'_>) -> Result<Value, String> {
    let settings = services::settings::get(&ctx.state.data_dir);
    Ok(json!(AppSettingsPublic::from(&settings)))
}

fn mark_trace_failed(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, String> {
    let trace_id = arg_str(args, "trace_id").ok_or("trace_id is required")?;
    let failed = arg_bool(args, "failed").ok_or("failed is required")?;
    let updated = services::traces::set_manual_failed(&ctx.state.db, trace_id, failed)?;
    if !updated {
        return Err(format!("trace not found: {trace_id}"));
    }
    Ok(json!({ "trace_id": trace_id, "failed": failed, "updated": true }))
}

fn list_mocks(ctx: &ToolContext<'_>) -> Result<Value, String> {
    let result = services::mocks::list(&ctx.state.db, &ctx.state.data_dir)?;
    Ok(json!(result))
}

fn upsert_mock(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, String> {
    let input = parse_mock_upsert(args)?;
    let rule = services::mocks::upsert(&ctx.state.db, input)?;
    Ok(json!({ "rule": rule }))
}

fn set_mock_enabled(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, String> {
    let id = arg_str(args, "id").ok_or("id is required")?;
    let enabled = arg_bool(args, "enabled").ok_or("enabled is required")?;
    let updated = services::mocks::set_enabled(&ctx.state.db, id, enabled)?;
    if !updated {
        return Err(format!("mock not found: {id}"));
    }
    Ok(json!({ "id": id, "enabled": enabled, "updated": true }))
}

fn delete_mock(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, String> {
    let id = arg_str(args, "id").ok_or("id is required")?;
    let deleted = services::mocks::delete(&ctx.state.db, id)?;
    if !deleted {
        return Err(format!("mock not found: {id}"));
    }
    Ok(json!({ "id": id, "deleted": true }))
}

fn set_mocks_enabled(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, String> {
    let enabled = arg_bool(args, "enabled").ok_or("enabled is required")?;
    let settings = services::mocks::set_master_enabled(&ctx.state.data_dir, enabled)?;
    Ok(json!({
        "mocks_enabled": settings.mocks_enabled,
        "settings": AppSettingsPublic::from(&settings)
    }))
}

fn discover_tools(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, String> {
    let limit = arg_i64(args, "limit").unwrap_or(50).clamp(1, 200);
    let tools = services::mocks::discover(&ctx.state.db, limit)?;
    Ok(json!({ "tools": tools, "count": tools.len() }))
}

fn preview_replay(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, String> {
    let trace_id = arg_str(args, "trace_id").ok_or("trace_id is required")?;
    let mode = arg_str(args, "mode");
    let mode_norm = services::replay::normalize_mode(mode)?;
    let tape = services::replay::preview(
        &ctx.state.db,
        &ctx.state.blobs,
        &ctx.state.data_dir,
        trace_id,
        mode,
    )?;
    let count = tape.len();
    Ok(json!({
        "trace_id": trace_id,
        "mode": mode_norm,
        "tape": tape,
        "count": count
    }))
}

fn start_replay(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, String> {
    let trace_id = arg_str(args, "trace_id").ok_or("trace_id is required")?;
    let mode = arg_str(args, "mode");
    let pinned = args.get("pinned_llm_span_ids").and_then(|v| {
        v.as_array().map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect::<Vec<_>>()
        })
    });
    let session = services::replay::start(
        &ctx.state.db,
        &ctx.state.blobs,
        &ctx.state.data_dir,
        trace_id,
        mode,
        pinned,
    )?;
    Ok(json!({
        "session": session,
        "hint": "Re-run the instrumented agent locally. Matching tool calls replay recorded outputs. Use get_replay_status for the result trace."
    }))
}

fn cancel_replay(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, String> {
    let id = arg_str(args, "id");
    let session = services::replay::cancel_active_or_id(&ctx.state.db, id)?;
    Ok(json!({
        "cancelled": session.is_some(),
        "session": session
    }))
}

fn get_replay_status(ctx: &ToolContext<'_>) -> Result<Value, String> {
    let session = services::replay::status(&ctx.state.db)?;
    if let Some(active) = session
        .as_ref()
        .filter(|active| active.failure_id.is_some())
    {
        return Ok(json!({
            "session": active,
            "scope": "failure",
            "failure_id": active.failure_id,
            "hint": "This session belongs to a Failure. Use list_failure_reproductions or cancel_failure_reproduction with its Failure id."
        }));
    }
    Ok(json!({ "session": session, "scope": "standalone" }))
}

fn memory_summary(ctx: &ToolContext<'_>) -> Result<Value, String> {
    let summary = services::memory::summary(
        &ctx.state.db,
        &ctx.state.blobs,
        &ctx.state.data_dir,
        &ctx.state.health,
    )?;
    Ok(json!(summary))
}

fn parse_mock_upsert(args: &Value) -> Result<MockRuleUpsert, String> {
    let name = arg_str(args, "name").ok_or("name is required")?.to_string();
    let mode = arg_str(args, "mode").ok_or("mode is required")?.to_string();
    let kind = arg_str(args, "kind").unwrap_or("tool").to_string();
    let match_args_json = json_field_to_string(args, "match_args")
        .or_else(|| arg_str(args, "match_args_json").map(|s| s.to_string()));
    let result_json = json_field_to_string(args, "result")
        .or_else(|| arg_str(args, "result_json").map(|s| s.to_string()));
    Ok(MockRuleUpsert {
        id: arg_str(args, "id").map(|s| s.to_string()),
        kind,
        name,
        server: arg_str(args, "server").map(|s| s.to_string()),
        enabled: arg_bool(args, "enabled"),
        match_args_json,
        mode,
        delay_ms: arg_i64(args, "delay_ms"),
        result_json,
        error_kind: arg_str(args, "error_kind").map(|s| s.to_string()),
        error_message: arg_str(args, "error_message").map(|s| s.to_string()),
    })
}

fn json_field_to_string(args: &Value, key: &str) -> Option<String> {
    let v = args.get(key)?;
    if v.is_null() {
        return None;
    }
    if let Some(s) = v.as_str() {
        let t = s.trim();
        return if t.is_empty() {
            None
        } else {
            Some(t.to_string())
        };
    }
    Some(v.to_string())
}

#[cfg(test)]
mod tests {
    use super::{tool_defs, trace_deep_link, trace_link_window};

    #[test]
    fn tool_catalog_has_no_capture_policy_mutation() {
        let names = tool_defs()
            .into_iter()
            .filter_map(|tool| tool["name"].as_str().map(str::to_string))
            .collect::<Vec<_>>();

        assert!(!names.iter().any(|name| name == "set_capture_policy"));
        assert!(names.iter().any(|name| name == "list_failures"));
        assert!(names.iter().any(|name| name == "get_failure"));
        assert!(names.iter().any(|name| name == "get_failure_audit"));
        assert!(names
            .iter()
            .any(|name| name == "start_failure_reproduction"));
        assert!(names.iter().any(|name| name == "get_failure_verification"));
        assert!(names
            .iter()
            .any(|name| name == "start_failure_regression_rerun"));
        assert!(!names.iter().any(|name| name == "delete_failure"));
        assert!(!names.iter().any(|name| name == "delete_failure_artifact"));
    }

    #[test]
    fn trace_link_window_is_one_hour_centered_on_trace_start() {
        let (since, until) = trace_link_window(1_784_770_891_000_000_000).unwrap();

        assert_eq!(since, "2026-07-23T01:11:31.000Z");
        assert_eq!(until, "2026-07-23T02:11:31.000Z");
    }

    #[test]
    fn trace_deep_link_includes_the_time_window() {
        assert_eq!(
            trace_deep_link(
                "abc123",
                "2026-07-23T01:11:31.000Z",
                "2026-07-23T02:11:31.000Z",
            ),
            "debrix://trace/abc123?since=2026-07-23T01%3A11%3A31.000Z&until=2026-07-23T02%3A11%3A31.000Z",
        );
    }
}
