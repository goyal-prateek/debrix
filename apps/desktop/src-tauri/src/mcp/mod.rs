//! Local Streamable HTTP MCP server (Phase 2).
//!
//! Listens on localhost (default from `packages/ports.json`) and exposes Debrix
//! trace tools to Cursor / Claude / Codex.
//! Transport: JSON-RPC over HTTP POST `/mcp` (Streamable HTTP subset, localhost-only).

mod branch_tools;
mod failure_tools;
mod protocol;
mod schema;
mod time_util;
mod tools;
mod verification_tools;

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tokio::net::TcpListener;

use std::path::PathBuf;

use crate::db::Db;
use crate::health::Health;
use crate::payloads::BlobStore;
use crate::ports::{
    default_mcp_port, is_addr_in_use, mcp_addr, mcp_url, socket_addr, PortsState, ServerHandles,
};

use protocol::{JsonRpcError, JsonRpcRequest, JsonRpcResponse};
use tools::ToolContext;

/// Free-tier caps (constants — no billing yet).
pub const MCP_MAX_TRACES: i64 = 50;
pub const MCP_DEFAULT_LOOKBACK_SECS: i64 = 60 * 60;
pub const MCP_QUERY_LIMIT: i64 = 100;
pub const MCP_FIND_SPANS_LIMIT: i64 = 100;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpStatus {
    pub listening: bool,
    pub url: String,
    pub addr: String,
    pub last_error: Option<String>,
    pub busy: bool,
    pub port: u16,
}

impl Default for McpStatus {
    fn default() -> Self {
        let port = default_mcp_port();
        Self {
            listening: false,
            url: mcp_url(port),
            addr: mcp_addr(port),
            last_error: None,
            busy: false,
            port,
        }
    }
}

impl McpStatus {
    pub fn from_ports(ports: &PortsState) -> Self {
        let snap = ports.snapshot();
        Self {
            listening: snap.mcp.listening,
            url: snap.mcp.url,
            addr: snap.mcp.addr,
            last_error: snap.mcp.last_error,
            busy: snap.mcp.busy,
            port: snap.mcp.port,
        }
    }
}

#[derive(Clone)]
pub struct McpState {
    pub db: Db,
    pub blobs: BlobStore,
    pub health: Health,
    pub data_dir: PathBuf,
    pub app: Option<AppHandle>,
    pub ports: PortsState,
}

impl McpState {
    pub fn snapshot(&self) -> McpStatus {
        McpStatus::from_ports(&self.ports)
    }

    pub fn emit_select_trace(&self, trace_id: &str, since: &str, until: &str) {
        if let Some(app) = &self.app {
            let _ = app.emit(
                "select-trace",
                serde_json::json!({
                    "traceId": trace_id,
                    "since": since,
                    "until": until,
                }),
            );
        }
    }

    pub fn emit_select_failure(
        &self,
        failure_id: &str,
        view: &str,
        branch_id: Option<&str>,
        occurrence_id: Option<&str>,
    ) {
        if let Some(app) = &self.app {
            let _ = app.emit(
                "select-failure",
                serde_json::json!({
                    "failureId": failure_id,
                    "view": view,
                    "branchId": branch_id,
                    "occurrenceId": occurrence_id,
                }),
            );
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }
    }
}

/// Spawn (or re-spawn) the MCP server on the given port.
pub fn spawn_server(state: McpState, ports: PortsState, handles: Arc<ServerHandles>, port: u16) {
    let addr = socket_addr(port);
    let gen = ports.begin_mcp();
    ports.set_mcp(gen, port, false, false, None);

    let join = tauri::async_runtime::spawn(async move {
        // Let a superseded listener finish closing before rebinding.
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
        if gen != ports.mcp_gen() {
            return;
        }

        let app = Router::new()
            .route("/mcp", post(mcp_post).get(mcp_get))
            .route("/health", get(health))
            .with_state(state);

        match TcpListener::bind(addr).await {
            Ok(listener) => {
                ports.set_mcp(gen, port, true, false, None);
                println!("[debrix/mcp] listening on http://{addr}/mcp");
                if let Err(err) = axum::serve(listener, app).await {
                    if gen == ports.mcp_gen() {
                        eprintln!("[debrix/mcp] server error: {err}");
                        ports.set_mcp(gen, port, false, false, Some(err.to_string()));
                    }
                }
            }
            Err(err) => {
                let busy = is_addr_in_use(&err);
                let msg = if busy {
                    format!("Port {port} is already in use")
                } else {
                    format!("Failed to bind MCP on {addr}: {err}")
                };
                eprintln!("[debrix/mcp] {msg}");
                ports.set_mcp(gen, port, false, busy, Some(msg));
            }
        }
    });
    handles.replace_mcp(join);
}

async fn health(State(state): State<McpState>) -> Json<McpStatus> {
    Json(state.snapshot())
}

async fn mcp_get() -> impl IntoResponse {
    (
        StatusCode::METHOD_NOT_ALLOWED,
        [(header::ALLOW, "POST")],
        "Debrix MCP expects POST JSON-RPC to /mcp",
    )
}

async fn mcp_post(State(state): State<McpState>, headers: HeaderMap, body: Bytes) -> Response {
    // Localhost-only soft check via Host / forwarded headers is imperfect behind
    // proxies; the bind address is 127.0.0.1 so remote clients cannot connect.
    let _ = headers;

    let req: JsonRpcRequest = match serde_json::from_slice(&body) {
        Ok(r) => r,
        Err(e) => {
            return Json(JsonRpcResponse::error(
                None,
                JsonRpcError::parse_error(e.to_string()),
            ))
            .into_response();
        }
    };

    // Notifications have no response body (202).
    if req.id.is_none() {
        if let Err(e) = handle_notification(&req) {
            eprintln!("[debrix/mcp] notification error: {e}");
        }
        return StatusCode::ACCEPTED.into_response();
    }

    let id = req.id.clone();
    match handle_request(&state, &req).await {
        Ok(result) => Json(JsonRpcResponse::result(id, result)).into_response(),
        Err(err) => Json(JsonRpcResponse::error(id, err)).into_response(),
    }
}

fn handle_notification(req: &JsonRpcRequest) -> Result<(), String> {
    match req.method.as_str() {
        "notifications/initialized" | "initialized" => Ok(()),
        "notifications/cancelled" => Ok(()),
        other => {
            eprintln!("[debrix/mcp] ignoring notification {other}");
            Ok(())
        }
    }
}

fn negotiate_protocol_version(params: Option<&serde_json::Value>) -> &'static str {
    // Echo a version Cursor/clients commonly send; fall back to our baseline.
    match params
        .and_then(|p| p.get("protocolVersion"))
        .and_then(|v| v.as_str())
    {
        Some("2025-06-18") | Some("2025-03-26") => "2025-03-26",
        Some("2024-11-05") | None => "2024-11-05",
        // Unknown → stay on the widely supported baseline.
        Some(_) => "2024-11-05",
    }
}

async fn handle_request(
    state: &McpState,
    req: &JsonRpcRequest,
) -> Result<serde_json::Value, JsonRpcError> {
    match req.method.as_str() {
        "initialize" => Ok(serde_json::json!({
            "protocolVersion": negotiate_protocol_version(req.params.as_ref()),
            "capabilities": {
                // Advertise empty resources/prompts so clients finish discovery
                // without -32601 retries (Cursor always listOfferings these).
                "tools": {},
                "resources": {},
                "prompts": {}
            },
            "serverInfo": {
                "name": "debrix",
                "version": env!("CARGO_PKG_VERSION")
            },
            "instructions": "Debrix local AI agent debugger. Start with list_failures → get_failure_workflow → get_failure. Use get_failure_audit for a privacy-safe, read-only chronology of stable workflow facts; it never returns evidence or payload bodies. For a guided experiment: preview_branch_boundaries → create_experiment_session with one or more captured breakpoints → arm_experiment_session, run the existing instrumented agent normally, poll get_experiment_control, and resolve each paused breakpoint or cancel the session. Promote a completed edited session to an immutable Controlled or Compound branch; discard an unpromoted session explicitly. Existing single-boundary branch tools remain compatible. For a verified fix: get_failure_verification → put_failure_outcome_contract + put_failure_actual_change → arm_failure_verification exactly once, compose the returned one-time environment with the engineer's existing command, refresh and inspect evidence, then submit the matching result or evaluate the closed trace predicate. Generate and rerun regressions through the same no-override path. Observe standalone traces with get_latest_failed_trace or list_traces → get_trace → get_span_messages; query_schema before query. Debrix does not launch the user's agent, project command, regression recipe, or external validator and never returns verification secrets from get_failure_workflow."
        })),
        "ping" => Ok(serde_json::json!({})),
        "tools/list" => Ok(serde_json::json!({
            "tools": tools::cached_tool_defs()
        })),
        // Cursor calls these during listOfferings even when empty.
        "resources/list" => Ok(serde_json::json!({ "resources": [] })),
        "resources/templates/list" => Ok(serde_json::json!({ "resourceTemplates": [] })),
        "prompts/list" => Ok(serde_json::json!({ "prompts": [] })),
        "tools/call" => {
            let name = req
                .params
                .as_ref()
                .and_then(|p| p.get("name"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| JsonRpcError::invalid_params("missing tool name"))?;
            let args = req
                .params
                .as_ref()
                .and_then(|p| p.get("arguments"))
                .cloned()
                .unwrap_or_else(|| serde_json::json!({}));
            let ctx = ToolContext { state };
            match tools::call_tool(&ctx, name, &args) {
                Ok(value) => Ok(serde_json::json!({
                    "content": [{
                        "type": "text",
                        "text": serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string())
                    }],
                    "structuredContent": value,
                    "isError": false
                })),
                Err(error) => {
                    let mut result = serde_json::json!({
                        "content": [{
                            "type": "text",
                            "text": error.text()
                        }],
                        "isError": true
                    });
                    if let Some(structured) = error.structured_content() {
                        result["structuredContent"] = structured;
                    }
                    Ok(result)
                }
            }
        }
        other => Err(JsonRpcError::method_not_found(other)),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn test_state() -> (McpState, PathBuf) {
        let root = std::env::temp_dir().join(format!(
            "debrix-mcp-protocol-{}-{}",
            std::process::id(),
            ulid::Ulid::new().to_string().to_ascii_lowercase()
        ));
        let state = McpState {
            db: Db::open_in_memory().unwrap(),
            blobs: BlobStore::open(root.join("blobs"), 1024 * 1024).unwrap(),
            health: Health::new(),
            data_dir: root.clone(),
            app: None,
            ports: PortsState::new(17_418, 17_419),
        };
        (state, root)
    }

    #[tokio::test]
    async fn failure_tool_errors_include_sanitized_structured_content() {
        let (state, root) = test_state();
        let request = JsonRpcRequest {
            jsonrpc: Some("2.0".into()),
            method: "tools/call".into(),
            params: Some(serde_json::json!({
                "name": "get_failure",
                "arguments": { "failure_id": "not-a-failure" }
            })),
            id: Some(serde_json::json!(1)),
        };

        let result = handle_request(&state, &request).await.unwrap();
        assert_eq!(result["isError"], true);
        assert_eq!(result["structuredContent"]["code"], "VALIDATION_ERROR");
        assert_eq!(
            result["structuredContent"]["message"],
            "The Failure request is invalid."
        );
        assert_eq!(
            result["content"][0]["text"],
            "The Failure request is invalid."
        );
        assert!(!result.to_string().contains(root.to_string_lossy().as_ref()));
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn verification_tools_return_snake_case_json_rpc_structured_content() {
        let (state, root) = test_state();
        let failure_id = state.db.seed_branch_failure_for_control_test();
        let request = JsonRpcRequest {
            jsonrpc: Some("2.0".into()),
            method: "tools/call".into(),
            params: Some(serde_json::json!({
                "name": "put_failure_outcome_contract",
                "arguments": {
                    "failure_id": failure_id,
                    "intended_behavior": "The real path succeeds.",
                    "contract_type": "human_verdict",
                    "definition": {
                        "instructions": "Confirm the no-override result."
                    },
                    "provenance": {
                        "CallerKey": "preserved"
                    }
                }
            })),
            id: Some(serde_json::json!(1)),
        };

        let result = handle_request(&state, &request).await.unwrap();
        assert_eq!(result["isError"], false);
        assert_eq!(result["structuredContent"]["value"]["current_revision"], 1);
        assert_eq!(
            result["structuredContent"]["value"]["revisions"][0]["author"]["kind"],
            "ide_agent"
        );
        assert_eq!(
            result["structuredContent"]["value"]["revisions"][0]["provenance"]["CallerKey"],
            "preserved"
        );
        assert!(result["structuredContent"]["value"]
            .get("currentRevision")
            .is_none());
        assert!(!result.to_string().contains("DEBRIX_VERIFICATION_TOKEN"));
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn initialization_and_catalog_advertise_failure_branch_and_verification_workflows() {
        let (state, root) = test_state();
        let initialize = JsonRpcRequest {
            jsonrpc: Some("2.0".into()),
            method: "initialize".into(),
            params: None,
            id: Some(serde_json::json!(1)),
        };
        let initialized = handle_request(&state, &initialize).await.unwrap();
        assert!(initialized["instructions"]
            .as_str()
            .unwrap()
            .contains("list_failures"));
        assert!(initialized["instructions"]
            .as_str()
            .unwrap()
            .contains("preview_branch_boundaries"));
        assert!(initialized["instructions"]
            .as_str()
            .unwrap()
            .contains("arm_failure_verification"));
        assert!(initialized["instructions"]
            .as_str()
            .unwrap()
            .contains("does not launch"));

        let list = JsonRpcRequest {
            jsonrpc: Some("2.0".into()),
            method: "tools/list".into(),
            params: None,
            id: Some(serde_json::json!(2)),
        };
        let catalog = handle_request(&state, &list).await.unwrap();
        let names = catalog["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|tool| tool["name"].as_str())
            .collect::<Vec<_>>();
        assert!(names.contains(&"get_failure"));
        assert!(names.contains(&"get_failure_audit"));
        assert!(names.contains(&"start_failure_reproduction"));
        assert!(names.contains(&"create_controlled_branch"));
        assert!(names.contains(&"get_failure_workflow"));
        assert!(names.contains(&"create_experiment_session"));
        assert!(names.contains(&"get_experiment_control"));
        assert!(names.contains(&"promote_experiment_session"));
        assert!(names.contains(&"get_branch_control"));
        assert!(names.contains(&"get_branch_comparison"));
        assert!(names.contains(&"get_branch_link"));
        assert!(names.contains(&"get_failure_verification"));
        assert!(names.contains(&"start_failure_regression_rerun"));
        assert!(!names.contains(&"delete_failure"));
        let _ = fs::remove_dir_all(root);
    }
}
