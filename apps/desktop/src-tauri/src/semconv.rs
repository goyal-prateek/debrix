//! Debrix semantic conventions — shared span-kind and attribute-key contract.
//!
//! This module mirrors `docs/Semantic_Model.md` and the Python
//! `debrix.semconv` module. Change the spec doc first, then keep all three in
//! lockstep. Constants only; ingest logic lands in a later phase.
//!
//! Constants are defined ahead of their consumers (Phase 0.3+ ingest), so
//! allow dead code until they are wired in.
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
    pub const TOOL_NAME: &str = "debrix.tool.name";
    pub const MCP_SERVER: &str = "debrix.mcp.server";
    pub const MCP_TOOL: &str = "debrix.mcp.tool";

    // Messages / response (opt-in payloads, JSON strings)
    pub const MESSAGES: &str = "debrix.messages";
    pub const RESPONSE: &str = "debrix.response";

    // Status / errors
    pub const ERROR_SUMMARY: &str = "debrix.error.summary";

    // Mock / replay / eval (reserved for later phases)
    pub const MOCKED: &str = "debrix.mocked";
    pub const REPLAY_INPUT: &str = "debrix.replay.input";
    pub const REPLAY_OUTPUT: &str = "debrix.replay.output";
    pub const REPLAY_SEQUENCE_INDEX: &str = "debrix.replay.sequence_index";
    pub const EVAL_SOURCE_TRACE_ID: &str = "debrix.eval.source_trace_id";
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
    fn span_kinds_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for kind in SPAN_KINDS {
            assert!(seen.insert(kind), "duplicate span kind: {kind}");
        }
        assert_eq!(seen.len(), 8);
    }

    #[test]
    fn span_kind_values_are_lowercase() {
        for kind in SPAN_KINDS {
            assert_eq!(kind, kind.to_lowercase());
        }
    }

    #[test]
    fn attribute_keys_use_debrix_prefix() {
        let keys = [
            attr::SPAN_KIND,
            attr::AGENT_NAME,
            attr::TOOL_NAME,
            attr::MCP_SERVER,
            attr::MCP_TOOL,
            attr::MESSAGES,
            attr::RESPONSE,
            attr::ERROR_SUMMARY,
            attr::MOCKED,
            attr::REPLAY_INPUT,
            attr::REPLAY_OUTPUT,
            attr::REPLAY_SEQUENCE_INDEX,
            attr::EVAL_SOURCE_TRACE_ID,
        ];
        for key in keys {
            assert!(key.starts_with("debrix."), "bad key: {key}");
        }
    }
}
