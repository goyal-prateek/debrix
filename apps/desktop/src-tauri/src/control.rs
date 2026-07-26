//! Versioned wire contract for FW v2's SDK control channel.
//!
//! The durable claim and branch services arrive in FW2.2. This module owns the
//! transport contract early so an SDK can safely probe older/newer Desktop
//! builds without coupling controlled execution to the ordinary mock resolver.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

pub const CONTROL_PROTOCOL_VERSION: u8 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlOperation {
    pub kind: String,
    pub name: String,
    pub server: Option<String>,
    pub agent_scope: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlSdk {
    pub name: String,
    pub version: String,
    pub execution_model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlRequest {
    pub protocol_version: u8,
    pub request_id: String,
    pub attempt_id: Option<String>,
    pub trace_id: String,
    pub runtime_span_id: String,
    pub parent_runtime_span_id: Option<String>,
    pub sequence_index: u64,
    pub operation: ControlOperation,
    pub input: Value,
    #[serde(default)]
    pub input_descriptor: Option<Value>,
    pub capabilities: Vec<String>,
    pub sdk: ControlSdk,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ManagedControlRequest {
    #[serde(flatten)]
    pub request: ControlRequest,
    pub claim_id: String,
    pub claim_token: String,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ControlErrorDetail {
    pub code: String,
    pub message: String,
    pub retryable: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ControlResponse {
    Unmanaged {
        protocol_version: u8,
    },
    Claim {
        protocol_version: u8,
        claim_id: String,
        claim_token: String,
        attempt_id: String,
        expires_at: String,
    },
    Waiting {
        protocol_version: u8,
        attempt_id: String,
        branch_id: String,
        occurrence_id: String,
        retry_after_ms: u64,
    },
    Return {
        protocol_version: u8,
        attempt_id: String,
        branch_id: String,
        occurrence_id: String,
        decision_id: String,
        live_suffix: bool,
        output: Value,
    },
    Invoke {
        protocol_version: u8,
        attempt_id: String,
        branch_id: String,
        occurrence_id: String,
        decision_id: String,
        input: Value,
        capture_live_result: bool,
    },
    Cancel {
        protocol_version: u8,
        attempt_id: String,
        branch_id: String,
        occurrence_id: String,
        reason: String,
    },
    Abandoned {
        protocol_version: u8,
        attempt_id: String,
        reason: String,
    },
    Error {
        protocol_version: u8,
        error: ControlErrorDetail,
    },
}

impl ControlResponse {
    pub fn unmanaged() -> Self {
        Self::Unmanaged {
            protocol_version: CONTROL_PROTOCOL_VERSION,
        }
    }

    pub fn claim(
        claim_id: impl Into<String>,
        claim_token: impl Into<String>,
        attempt_id: impl Into<String>,
        expires_at: impl Into<String>,
    ) -> Self {
        Self::Claim {
            protocol_version: CONTROL_PROTOCOL_VERSION,
            claim_id: claim_id.into(),
            claim_token: claim_token.into(),
            attempt_id: attempt_id.into(),
            expires_at: expires_at.into(),
        }
    }

    pub fn waiting(
        attempt_id: impl Into<String>,
        branch_id: impl Into<String>,
        occurrence_id: impl Into<String>,
        retry_after_ms: u64,
    ) -> Self {
        Self::Waiting {
            protocol_version: CONTROL_PROTOCOL_VERSION,
            attempt_id: attempt_id.into(),
            branch_id: branch_id.into(),
            occurrence_id: occurrence_id.into(),
            retry_after_ms,
        }
    }

    pub fn returning(
        attempt_id: impl Into<String>,
        branch_id: impl Into<String>,
        occurrence_id: impl Into<String>,
        decision_id: impl Into<String>,
        live_suffix: bool,
        output: Value,
    ) -> Self {
        Self::Return {
            protocol_version: CONTROL_PROTOCOL_VERSION,
            attempt_id: attempt_id.into(),
            branch_id: branch_id.into(),
            occurrence_id: occurrence_id.into(),
            decision_id: decision_id.into(),
            live_suffix,
            output,
        }
    }

    pub fn invoking(
        attempt_id: impl Into<String>,
        branch_id: impl Into<String>,
        occurrence_id: impl Into<String>,
        decision_id: impl Into<String>,
        input: Value,
    ) -> Self {
        Self::Invoke {
            protocol_version: CONTROL_PROTOCOL_VERSION,
            attempt_id: attempt_id.into(),
            branch_id: branch_id.into(),
            occurrence_id: occurrence_id.into(),
            decision_id: decision_id.into(),
            input,
            capture_live_result: true,
        }
    }

    pub fn cancel(
        attempt_id: impl Into<String>,
        branch_id: impl Into<String>,
        occurrence_id: impl Into<String>,
        reason: impl Into<String>,
    ) -> Self {
        Self::Cancel {
            protocol_version: CONTROL_PROTOCOL_VERSION,
            attempt_id: attempt_id.into(),
            branch_id: branch_id.into(),
            occurrence_id: occurrence_id.into(),
            reason: reason.into(),
        }
    }

    pub fn abandoned(attempt_id: impl Into<String>, reason: impl Into<String>) -> Self {
        Self::Abandoned {
            protocol_version: CONTROL_PROTOCOL_VERSION,
            attempt_id: attempt_id.into(),
            reason: reason.into(),
        }
    }

    pub fn error(code: impl Into<String>, message: impl Into<String>, retryable: bool) -> Self {
        Self::Error {
            protocol_version: CONTROL_PROTOCOL_VERSION,
            error: ControlErrorDetail {
                code: code.into(),
                message: message.into(),
                retryable,
            },
        }
    }
}

fn non_empty(value: &str, path: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        Err(format!("{path} must be a non-empty string"))
    } else {
        Ok(())
    }
}

fn lowercase_hex(value: &str, length: usize, path: &str) -> Result<(), String> {
    if value.len() == length
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        Ok(())
    } else {
        Err(format!(
            "{path} must contain exactly {length} lowercase hex characters"
        ))
    }
}

impl ControlRequest {
    pub fn validate_probe(&self) -> Result<(), String> {
        self.validate_common()?;
        if self.attempt_id.is_some() {
            return Err("attempt_id must be null during probe".into());
        }
        Ok(())
    }

    fn validate_common(&self) -> Result<(), String> {
        if self.protocol_version != CONTROL_PROTOCOL_VERSION {
            return Err(format!(
                "protocol_version must be {CONTROL_PROTOCOL_VERSION}"
            ));
        }
        non_empty(&self.request_id, "request_id")?;
        lowercase_hex(&self.trace_id, 32, "trace_id")?;
        lowercase_hex(&self.runtime_span_id, 16, "runtime_span_id")?;
        if let Some(parent) = self.parent_runtime_span_id.as_deref() {
            lowercase_hex(parent, 16, "parent_runtime_span_id")?;
        }
        if !matches!(self.operation.kind.as_str(), "tool" | "mcp" | "llm") {
            return Err("operation.kind must be tool, mcp, or llm".into());
        }
        non_empty(&self.operation.name, "operation.name")?;
        if self
            .operation
            .server
            .as_deref()
            .is_some_and(|value| value.trim().is_empty())
        {
            return Err("operation.server must be null or non-empty".into());
        }
        if self
            .operation
            .agent_scope
            .as_deref()
            .is_some_and(|value| value.trim().is_empty())
        {
            return Err("operation.agent_scope must be null or non-empty".into());
        }
        if self.capabilities.is_empty() {
            return Err("capabilities must contain at least one value".into());
        }
        let mut seen = HashSet::new();
        for capability in &self.capabilities {
            if !matches!(
                capability.as_str(),
                "input" | "result" | "error" | "messages" | "model_output"
            ) {
                return Err(
                    "capabilities may contain only input, result, error, messages, or model_output"
                        .into(),
                );
            }
            if !seen.insert(capability.as_str()) {
                return Err("capabilities must not contain duplicates".into());
            }
        }
        let descriptor_capable = seen.contains("input") || seen.contains("messages");
        match (&self.input_descriptor, descriptor_capable) {
            (None, true) => {
                return Err(
                    "input_descriptor is required when input or messages capability is advertised"
                        .into(),
                )
            }
            (Some(_), false) => {
                return Err(
                    "input_descriptor must be omitted without input or messages capability".into(),
                )
            }
            (Some(Value::Object(descriptor)), true) => {
                if descriptor.keys().any(|key| {
                    !matches!(
                        key.as_str(),
                        "schemaVersion"
                            | "operationKind"
                            | "jsonKind"
                            | "parameters"
                            | "jsonSchema"
                    )
                }) {
                    return Err("input_descriptor contains unsupported fields".into());
                }
                if descriptor.get("schemaVersion").and_then(Value::as_u64) != Some(1) {
                    return Err("input_descriptor.schemaVersion must be 1".into());
                }
                if descriptor.get("operationKind").and_then(Value::as_str)
                    != Some(self.operation.kind.as_str())
                {
                    return Err("input_descriptor.operationKind must match operation.kind".into());
                }
                if descriptor.get("jsonKind").and_then(Value::as_str) != Some("object") {
                    return Err("input_descriptor.jsonKind must be object".into());
                }
                if !descriptor.get("parameters").is_some_and(Value::is_array) {
                    return Err("input_descriptor.parameters must be an array".into());
                }
                if descriptor
                    .get("jsonSchema")
                    .is_some_and(|value| !value.is_object())
                {
                    return Err("input_descriptor.jsonSchema must be an object".into());
                }
            }
            (Some(_), true) => return Err("input_descriptor must be an object".into()),
            (None, false) => {}
        }
        non_empty(&self.sdk.name, "sdk.name")?;
        non_empty(&self.sdk.version, "sdk.version")?;
        if !matches!(self.sdk.execution_model.as_str(), "sync" | "asyncio") {
            return Err("sdk.execution_model must be sync or asyncio".into());
        }
        Ok(())
    }
}

impl ManagedControlRequest {
    pub fn validate(&self) -> Result<(), String> {
        self.request.validate_common()?;
        non_empty(
            self.request.attempt_id.as_deref().unwrap_or_default(),
            "attempt_id",
        )?;
        non_empty(&self.claim_id, "claim_id")?;
        non_empty(&self.claim_token, "claim_token")?;
        if self
            .reason
            .as_deref()
            .is_some_and(|value| value.trim().is_empty())
        {
            return Err("reason must be null or non-empty".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> ControlRequest {
        serde_json::from_value(serde_json::json!({
            "protocol_version": 1,
            "request_id": "control_request_123",
            "attempt_id": null,
            "trace_id": "0123456789abcdef0123456789abcdef",
            "runtime_span_id": "0123456789abcdef",
            "parent_runtime_span_id": null,
            "sequence_index": 0,
            "operation": {
                "kind": "tool",
                "name": "lookup",
                "server": null,
                "agent_scope": "planner"
            },
            "input": {},
            "input_descriptor": {
                "schemaVersion": 1,
                "operationKind": "tool",
                "jsonKind": "object",
                "parameters": []
            },
            "capabilities": ["input", "result", "error"],
            "sdk": {
                "name": "debrix-python",
                "version": "0.1.0a4",
                "execution_model": "asyncio"
            }
        }))
        .unwrap()
    }

    #[test]
    fn probe_validation_is_strict_at_the_version_boundary() {
        assert_eq!(request().validate_probe(), Ok(()));

        let mut invalid = request();
        invalid.protocol_version = 2;
        assert_eq!(
            invalid.validate_probe().unwrap_err(),
            "protocol_version must be 1"
        );

        let mut missing_descriptor = request();
        missing_descriptor.input_descriptor = None;
        assert_eq!(
            missing_descriptor.validate_probe().unwrap_err(),
            "input_descriptor is required when input or messages capability is advertised"
        );

        let mut invalid_descriptor = request();
        invalid_descriptor.input_descriptor = Some(serde_json::json!({
            "schemaVersion": 2
        }));
        assert_eq!(
            invalid_descriptor.validate_probe().unwrap_err(),
            "input_descriptor.schemaVersion must be 1"
        );

        let mut llm = request();
        llm.operation.kind = "llm".into();
        llm.operation.name = "complete".into();
        llm.capabilities = vec!["messages".into(), "model_output".into()];
        llm.input = serde_json::json!({
            "messages": [{"role":"developer","content":"Use tools carefully."}]
        });
        llm.input_descriptor = Some(serde_json::json!({
            "schemaVersion": 1,
            "operationKind": "llm",
            "jsonKind": "object",
            "parameters": [{
                "name":"messages",
                "kind":"sequence",
                "required":true,
                "hasDefault":false,
                "editable":true,
                "jsonKind":"array",
                "pythonType":"builtins.list"
            }]
        }));
        assert_eq!(llm.validate_probe(), Ok(()));

        llm.capabilities.push("messages".into());
        assert_eq!(
            llm.validate_probe().unwrap_err(),
            "capabilities must not contain duplicates"
        );
        llm.capabilities = vec!["messages".into(), "unsupported".into()];
        assert_eq!(
            llm.validate_probe().unwrap_err(),
            "capabilities may contain only input, result, error, messages, or model_output"
        );
    }

    #[test]
    fn managed_validation_requires_claim_identity() {
        let managed = ManagedControlRequest {
            request: request(),
            claim_id: String::new(),
            claim_token: "token".into(),
            reason: None,
        };
        assert_eq!(
            managed.validate().unwrap_err(),
            "attempt_id must be a non-empty string"
        );
    }
}
