//! Tool Mocker rule matching and `/mocks/resolve` response shaping.
//!
//! Matching is subset equality on optional `match_args` (see Product Roadmap Phase 3).

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::db::MockRule;

/// Request body for `POST /mocks/resolve`.
#[derive(Debug, Clone, Deserialize)]
pub struct ResolveRequest {
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub server: Option<String>,
    #[serde(default)]
    pub arguments: Option<Value>,
    /// Current OpenTelemetry trace ID. Failure-linked replay requires this
    /// deterministic signal; older SDKs may omit it for standalone replay.
    #[serde(default)]
    pub trace_id: Option<String>,
}

/// Response body for `POST /mocks/resolve`.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ResolveResponse {
    Passthrough,
    Mock {
        #[serde(skip_serializing_if = "Option::is_none")]
        rule_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        delay_ms: Option<i64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        result: Option<Value>,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<MockErrorBody>,
    },
    /// Deterministic Replay (Mode A): recorded tool/MCP output from a tape.
    Replay {
        #[serde(skip_serializing_if = "Option::is_none")]
        result: Option<Value>,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<MockErrorBody>,
    },
}

/// Build a resolve response from a recorded replay tape entry's output JSON.
pub fn replay_response_from_output(output_json: &str) -> ResolveResponse {
    let parsed: Value = serde_json::from_str(output_json).unwrap_or(Value::Null);
    if let Some(err) = replay_error_from_value(&parsed) {
        return ResolveResponse::Replay {
            result: None,
            error: Some(err),
        };
    }
    ResolveResponse::Replay {
        result: Some(parsed),
        error: None,
    }
}

/// Detect error-shaped replay outputs: `{"error": "...", "message": "..."}`.
fn replay_error_from_value(value: &Value) -> Option<MockErrorBody> {
    let obj = value.as_object()?;
    let err = obj.get("error")?;
    let kind = err.as_str()?;
    // Only treat as error envelope when `error` is a string kind (SDK MockToolError shape).
    if obj.len() > 3 {
        return None;
    }
    let message = obj
        .get("message")
        .and_then(|m| m.as_str())
        .map(|s| s.to_string());
    // Require either only `error` or `error`+`message` (+ optional extras we ignore if small).
    if !obj.contains_key("error") {
        return None;
    }
    if obj.keys().any(|k| k != "error" && k != "message") {
        return None;
    }
    Some(MockErrorBody {
        kind: kind.to_string(),
        message,
    })
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MockErrorBody {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Parse `match_args_json` into a map. Null / empty / `{}` → wildcard (None).
pub fn parse_match_args(raw: Option<&str>) -> Option<Map<String, Value>> {
    let s = raw?.trim();
    if s.is_empty() || s == "null" {
        return None;
    }
    let value: Value = serde_json::from_str(s).ok()?;
    match value {
        Value::Object(map) if !map.is_empty() => Some(map),
        _ => None,
    }
}

/// Subset equality: every key in `matcher` exists on `args` with equal JSON value.
pub fn subset_match(matcher: &Map<String, Value>, args: &Value) -> bool {
    let Value::Object(arg_map) = args else {
        return false;
    };
    matcher.iter().all(|(k, v)| arg_map.get(k) == Some(v))
}

/// Pick the winning enabled rule for a resolve request.
///
/// Order: most-specific subset match (key count, then newest `updated_at`),
/// else wildcard, else None.
pub fn select_rule<'a>(rules: &'a [MockRule], arguments: Option<&Value>) -> Option<&'a MockRule> {
    let args = arguments.unwrap_or(&Value::Null);

    let mut best_specific: Option<(&MockRule, usize)> = None;
    let mut wildcard: Option<&MockRule> = None;

    for rule in rules {
        if !rule.enabled {
            continue;
        }
        match parse_match_args(rule.match_args_json.as_deref()) {
            None => {
                // Prefer newest wildcard if several exist.
                match wildcard {
                    None => wildcard = Some(rule),
                    Some(prev) if rule.updated_at >= prev.updated_at => wildcard = Some(rule),
                    _ => {}
                }
            }
            Some(matcher) => {
                if !subset_match(&matcher, args) {
                    continue;
                }
                let specificity = matcher.len();
                match best_specific {
                    None => best_specific = Some((rule, specificity)),
                    Some((prev, prev_spec)) => {
                        let better = specificity > prev_spec
                            || (specificity == prev_spec && rule.updated_at >= prev.updated_at);
                        if better {
                            best_specific = Some((rule, specificity));
                        }
                    }
                }
            }
        }
    }

    best_specific.map(|(r, _)| r).or(wildcard)
}

/// Build the HTTP resolve response from a selected rule (or passthrough).
pub fn resolve_response(rule: Option<&MockRule>) -> ResolveResponse {
    let Some(rule) = rule else {
        return ResolveResponse::Passthrough;
    };

    let delay_ms = rule.delay_ms.filter(|&d| d > 0);

    let error = match rule.mode.as_str() {
        "error" | "timeout" => Some(MockErrorBody {
            kind: rule.error_kind.clone().unwrap_or_else(|| rule.mode.clone()),
            message: rule.error_message.clone().or_else(|| {
                if rule.mode == "timeout" {
                    Some("mocked tool timeout".into())
                } else {
                    Some("mocked tool error".into())
                }
            }),
        }),
        _ => None,
    };

    let result = if error.is_some() {
        None
    } else {
        rule.result_json
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok())
            .or({
                // Partial / fixed with empty body still mocks with null result.
                if matches!(rule.mode.as_str(), "fixed" | "delay" | "partial") {
                    Some(Value::Null)
                } else {
                    None
                }
            })
    };

    // Optional delay_ms applies before fixed/error/timeout/partial outcomes.
    ResolveResponse::Mock {
        rule_id: Some(rule.id.clone()),
        delay_ms,
        result,
        error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(id: &str, match_args: Option<&str>, updated_at: &str, enabled: bool) -> MockRule {
        MockRule {
            id: id.into(),
            kind: "tool".into(),
            name: "lookup".into(),
            server: None,
            enabled,
            match_args_json: match_args.map(|s| s.into()),
            mode: "fixed".into(),
            delay_ms: None,
            result_json: Some(r#""mocked""#.into()),
            error_kind: None,
            error_message: None,
            created_at: "2026-01-01T00:00:00".into(),
            updated_at: updated_at.into(),
        }
    }

    #[test]
    fn wildcard_when_no_specific() {
        let rules = vec![rule("w", None, "t1", true)];
        let args = serde_json::json!({"topic": "otlp"});
        let selected = select_rule(&rules, Some(&args)).unwrap();
        assert_eq!(selected.id, "w");
    }

    #[test]
    fn specific_beats_wildcard() {
        let rules = vec![
            rule("w", Some("{}"), "t2", true),
            rule("s", Some(r#"{"topic":"otlp"}"#), "t1", true),
        ];
        let args = serde_json::json!({"topic": "otlp"});
        assert_eq!(select_rule(&rules, Some(&args)).unwrap().id, "s");

        let other = serde_json::json!({"topic": "debrix"});
        assert_eq!(select_rule(&rules, Some(&other)).unwrap().id, "w");
    }

    #[test]
    fn more_keys_more_specific() {
        let rules = vec![
            rule("a", Some(r#"{"topic":"otlp"}"#), "t2", true),
            rule("b", Some(r#"{"topic":"otlp","extra":1}"#), "t1", true),
        ];
        let args = serde_json::json!({"topic": "otlp", "extra": 1});
        assert_eq!(select_rule(&rules, Some(&args)).unwrap().id, "b");
    }

    #[test]
    fn disabled_ignored() {
        let rules = vec![
            rule("s", Some(r#"{"topic":"otlp"}"#), "t2", false),
            rule("w", None, "t1", true),
        ];
        let args = serde_json::json!({"topic": "otlp"});
        assert_eq!(select_rule(&rules, Some(&args)).unwrap().id, "w");
    }

    #[test]
    fn no_match_passthrough() {
        let rules = vec![rule("s", Some(r#"{"topic":"otlp"}"#), "t1", true)];
        let args = serde_json::json!({"topic": "debrix"});
        assert!(select_rule(&rules, Some(&args)).is_none());
        assert_eq!(
            resolve_response(select_rule(&rules, Some(&args))),
            ResolveResponse::Passthrough
        );
    }

    #[test]
    fn subset_ignores_extra_call_args() {
        let matcher = parse_match_args(Some(r#"{"topic":"otlp"}"#)).unwrap();
        let args = serde_json::json!({"topic": "otlp", "verbose": true});
        assert!(subset_match(&matcher, &args));
    }

    #[test]
    fn timeout_response_has_error() {
        let mut r = rule("t", None, "t1", true);
        r.mode = "timeout".into();
        r.result_json = None;
        match resolve_response(Some(&r)) {
            ResolveResponse::Mock {
                error: Some(e),
                result: None,
                ..
            } => {
                assert_eq!(e.kind, "timeout");
            }
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn replay_response_fixed_result() {
        match replay_response_from_output(r#""recorded""#) {
            ResolveResponse::Replay {
                result: Some(Value::String(s)),
                error: None,
            } => assert_eq!(s, "recorded"),
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn replay_response_error_envelope() {
        match replay_response_from_output(r#"{"error":"timeout","message":"boom"}"#) {
            ResolveResponse::Replay {
                result: None,
                error: Some(e),
            } => {
                assert_eq!(e.kind, "timeout");
                assert_eq!(e.message.as_deref(), Some("boom"));
            }
            other => panic!("unexpected: {other:?}"),
        }
    }
}
