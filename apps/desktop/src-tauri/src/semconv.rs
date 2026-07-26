//! Debrix semantic conventions — shared span-kind and attribute-key contract.
//!
//! This module mirrors Notion → Architecture → Semantic Model and the Python
//! `debrix.semconv` module. Change the spec doc first, then keep all three in
//! lockstep.
#![allow(dead_code)]

/// Allowed values for the `debrix.span.kind` attribute.
pub mod span_kind {
    pub const AGENT: &str = "agent";
    pub const LLM: &str = "llm";
    pub const TOOL: &str = "tool";
    pub const MCP: &str = "mcp";
    pub const MEMORY: &str = "memory";
    pub const EVALUATION: &str = "evaluation";
    pub const HUMAN: &str = "human";
    pub const CUSTOM: &str = "custom";
}

/// Debrix-owned attribute keys. All use the `debrix.` prefix.
pub mod attr {
    // Identity
    pub const SPAN_KIND: &str = "debrix.span.kind";
    pub const AGENT_NAME: &str = "debrix.agent.name";
    pub const AGENT_ARGUMENTS: &str = "debrix.agent.arguments";
    pub const TOOL_NAME: &str = "debrix.tool.name";
    pub const MCP_SERVER: &str = "debrix.mcp.server";
    pub const MCP_TOOL: &str = "debrix.mcp.tool";

    // Messages / response (legacy inline + blob model)
    pub const MESSAGES: &str = "debrix.messages";
    pub const MESSAGES_PREVIEW: &str = "debrix.messages.preview";
    pub const MESSAGES_BLOB_REF: &str = "debrix.messages.blob_ref";
    pub const MESSAGES_BYTES: &str = "debrix.messages.bytes";
    pub const MESSAGES_CHARS: &str = "debrix.messages.chars";
    pub const MESSAGES_COUNT: &str = "debrix.messages.count";
    pub const MESSAGES_TRUNCATED: &str = "debrix.messages.truncated";
    pub const MESSAGES_CAPTURE_ERROR: &str = "debrix.messages.capture_error";

    pub const RESPONSE: &str = "debrix.response";
    pub const RESPONSE_PREVIEW: &str = "debrix.response.preview";
    pub const RESPONSE_BLOB_REF: &str = "debrix.response.blob_ref";
    pub const RESPONSE_BYTES: &str = "debrix.response.bytes";
    pub const RESPONSE_CHARS: &str = "debrix.response.chars";
    pub const RESPONSE_TRUNCATED: &str = "debrix.response.truncated";
    pub const RESPONSE_CAPTURE_ERROR: &str = "debrix.response.capture_error";

    // Status / errors
    pub const ERROR_SUMMARY: &str = "debrix.error.summary";

    // Stub source / replay / eval
    /// Values: [`stub::MOCK`] | [`stub::REPLAY`] (omit when live).
    pub const STUB: &str = "debrix.stub";
    pub const REPLAY_INPUT: &str = "debrix.replay.input";
    pub const REPLAY_INPUT_DESCRIPTOR: &str = "debrix.replay.input_descriptor";
    pub const REPLAY_OUTPUT: &str = "debrix.replay.output";
    pub const REPLAY_SEQUENCE_INDEX: &str = "debrix.replay.sequence_index";
    pub const EVAL_SOURCE_TRACE_ID: &str = "debrix.eval.source_trace_id";

    // Controlled branch execution
    pub const CONTROL_BRANCH_ID: &str = "debrix.control.branch_id";
    pub const CONTROL_ATTEMPT_ID: &str = "debrix.control.attempt_id";
    pub const CONTROL_OCCURRENCE_ID: &str = "debrix.control.occurrence_id";
    /// Values: `recorded` | `edited` | `live`.
    pub const CONTROL_PROVENANCE: &str = "debrix.control.provenance";
    /// Values: `recorded` | `edited`.
    pub const CONTROL_INPUT_PROVENANCE: &str = "debrix.control.input_provenance";
    /// Value: `live` for a selected input boundary's executed result.
    pub const CONTROL_RESULT_PROVENANCE: &str = "debrix.control.result_provenance";

    // Managed no-override verification
    pub const VERIFICATION_ATTEMPT_ID: &str = "debrix.verification.attempt_id";
    pub const VERIFICATION_PURPOSE: &str = "debrix.verification.purpose";
    pub const VERIFICATION_PROTOCOL_VERSION: &str = "debrix.verification.protocol_version";
    pub const VERIFICATION_ROOT_SPAN_ID: &str = "debrix.verification.root_span_id";
    pub const VERIFICATION_NO_OVERRIDES: &str = "debrix.verification.no_overrides";

    // Payload ready event attrs
    pub const PAYLOAD_KIND: &str = "debrix.payload.kind";
    pub const PAYLOAD_BLOB_REF: &str = "debrix.payload.blob_ref";
}

/// Allowed values for `debrix.stub`.
pub mod stub {
    pub const MOCK: &str = "mock";
    pub const REPLAY: &str = "replay";
}

pub mod event {
    pub const PAYLOAD_READY: &str = "debrix.payload.ready";
}

/// All valid span-kind values, in the same order as the Python `SPAN_KINDS`.
pub const SPAN_KINDS: [&str; 8] = [
    span_kind::AGENT,
    span_kind::LLM,
    span_kind::TOOL,
    span_kind::MCP,
    span_kind::MEMORY,
    span_kind::EVALUATION,
    span_kind::HUMAN,
    span_kind::CUSTOM,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn span_kinds_match_expected_set() {
        let expected = [
            "agent",
            "llm",
            "tool",
            "mcp",
            "memory",
            "evaluation",
            "human",
            "custom",
        ];
        assert_eq!(SPAN_KINDS, expected);
    }

    #[test]
    fn attribute_keys_use_debrix_prefix() {
        let keys = [
            attr::SPAN_KIND,
            attr::AGENT_ARGUMENTS,
            attr::MESSAGES_PREVIEW,
            attr::MESSAGES_BLOB_REF,
            attr::RESPONSE_BLOB_REF,
            attr::ERROR_SUMMARY,
            attr::STUB,
            attr::REPLAY_INPUT,
            attr::REPLAY_INPUT_DESCRIPTOR,
            attr::CONTROL_BRANCH_ID,
            attr::CONTROL_ATTEMPT_ID,
            attr::CONTROL_OCCURRENCE_ID,
            attr::CONTROL_PROVENANCE,
            attr::CONTROL_INPUT_PROVENANCE,
            attr::CONTROL_RESULT_PROVENANCE,
            attr::VERIFICATION_ATTEMPT_ID,
            attr::VERIFICATION_PURPOSE,
            attr::VERIFICATION_PROTOCOL_VERSION,
            attr::VERIFICATION_ROOT_SPAN_ID,
            attr::VERIFICATION_NO_OVERRIDES,
        ];
        assert_eq!(stub::MOCK, "mock");
        assert_eq!(stub::REPLAY, "replay");
        for key in keys {
            assert!(key.starts_with("debrix."), "bad key: {key}");
        }
    }
}
