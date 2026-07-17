//! MCP tool definitions and handlers.

use serde_json::{json, Value};

use crate::db::{FindSpansFilter, TraceListFilter};
use crate::semconv;

use super::schema;
use super::time_util::{resolve_time_window, now_ns};
use super::{
    McpState, MCP_DEFAULT_LOOKBACK_SECS, MCP_FIND_SPANS_LIMIT, MCP_MAX_TRACES, MCP_QUERY_LIMIT,
};

pub struct ToolContext<'a> {
    pub state: &'a McpState,
}

pub fn tool_defs() -> Vec<Value> {
    vec![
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
    ]
}

fn tool(name: &str, description: &str, input_schema: Value) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": input_schema
    })
}

pub fn call_tool(ctx: &ToolContext<'_>, name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "list_traces" => list_traces(ctx, args),
        "get_trace" => get_trace(ctx, args),
        "get_latest_failed_trace" => get_latest_failed_trace(ctx, args),
        "find_spans" => find_spans(ctx, args),
        "get_span_messages" => get_span_messages(ctx, args),
        "get_trace_link" => get_trace_link(ctx, args),
        "query_schema" => Ok(json!({ "handbook": schema::handbook() })),
        "query" => query(ctx, args),
        other => Err(format!("unknown tool: {other}")),
    }
}

fn arg_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty())
}

fn arg_i64(args: &Value, key: &str) -> Option<i64> {
    args.get(key).and_then(|v| v.as_i64().or_else(|| v.as_u64().map(|u| u as i64)))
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
            d.attributes.retain(|a| {
                a.key != semconv::attr::MESSAGES && a.key != semconv::attr::RESPONSE
            });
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
    ctx.state.emit_select_trace(trace_id);
    Ok(json!({
        "trace_id": trace_id,
        "uri": format!("debrix://trace/{trace_id}"),
        "hint": "Open the uri (debrix://trace/…) to focus Debrix on this trace. If the app is already running, it was selected via MCP.",
        "mcp_url": ctx.state.snapshot().url,
        "selected_at_ns": now_ns(),
    }))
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
