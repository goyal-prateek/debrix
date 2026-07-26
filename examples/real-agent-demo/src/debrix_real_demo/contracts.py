"""Machine-readable scenario, experiment, verification, and regression specs."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any, Literal

Resolution = Literal["recorded", "edited"]
OperationKind = Literal["llm", "tool"]
BoundaryKind = Literal["input", "result", "messages", "model_output"]


@dataclass(frozen=True)
class OutcomePredicate:
    attribute: str
    operator: Literal["eq", "gte"]
    expected: str | int | bool
    intended_behavior: str

    def mcp_definition(self) -> dict[str, Any]:
        return {
            "subject": "trace",
            "selector": {"attribute": self.attribute},
            "operator": self.operator,
            "expected": self.expected,
        }


@dataclass(frozen=True)
class BoundarySpec:
    operation_kind: OperationKind
    operation_name: str
    boundary_kind: BoundaryKind
    resolution: Resolution
    occurrence: int = 1
    agent_scope: str | None = None
    edit_strategy: str | None = None
    edit_value: Any = None


@dataclass(frozen=True)
class ExperimentSpec:
    key: str
    title: str
    hypothesis: str
    expected_effect: str
    bounded_finding: str
    boundaries: tuple[BoundarySpec, ...]


@dataclass(frozen=True)
class ActualChangeSpec:
    change_type: Literal["source", "prompt", "schema", "tool", "policy"]
    summary: str
    details: str
    reference: str


@dataclass(frozen=True)
class RegressionSpec:
    name: str
    instructions: str
    entrypoint_ref: str


@dataclass(frozen=True)
class ScenarioSpec:
    slug: str
    agent_name: str
    query: str
    expected_failure: str
    outcome: OutcomePredicate
    experiments: tuple[ExperimentSpec, ...]
    actual_change: ActualChangeSpec
    regression: RegressionSpec


PARIS_ROW = {
    "destination_id": "paris-fr",
    "city": "Paris",
    "country_code": "FR",
    "estimated_total_eur": 640,
}
INCIDENT_ERROR = {
    "event_id": "log-checkout-1042",
    "service": "checkout",
    "age_seconds": 720,
    "error_code": "TAX_RULE_TIMEOUT",
    "feature_flag": "checkout_tax_v2",
}
SUPPORT_RECORDED_PREFIX = (
    BoundarySpec(
        "llm",
        "classify_support_case",
        "model_output",
        "recorded",
        agent_scope="support_resolution_coordinator",
    ),
    BoundarySpec(
        "llm",
        "billing_evidence_choose_tool",
        "model_output",
        "recorded",
        agent_scope="billing_evidence_subagent",
    ),
    BoundarySpec(
        "tool",
        "get_recent_charges",
        "result",
        "recorded",
        agent_scope="billing_evidence_subagent",
    ),
    BoundarySpec(
        "llm",
        "billing_evidence_interpret_result",
        "model_output",
        "recorded",
        agent_scope="billing_evidence_subagent",
    ),
    BoundarySpec(
        "llm",
        "account_context_choose_tool",
        "model_output",
        "recorded",
        agent_scope="account_context_subagent",
    ),
    BoundarySpec(
        "tool",
        "get_customer_profile",
        "result",
        "recorded",
        agent_scope="account_context_subagent",
    ),
    BoundarySpec(
        "llm",
        "account_context_interpret_result",
        "model_output",
        "recorded",
        agent_scope="account_context_subagent",
    ),
    BoundarySpec(
        "llm",
        "policy_choose_tool",
        "model_output",
        "recorded",
        agent_scope="policy_subagent",
    ),
    BoundarySpec(
        "tool",
        "get_refund_policy",
        "result",
        "recorded",
        agent_scope="policy_subagent",
    ),
    BoundarySpec(
        "llm",
        "policy_interpret_result",
        "model_output",
        "recorded",
        agent_scope="policy_subagent",
    ),
)


SCENARIOS: dict[str, ScenarioSpec] = {
    "travel": ScenarioSpec(
        slug="travel",
        agent_name="travel_planner",
        query="Plan a two-day city break in France under EUR 700.",
        expected_failure="No eligible destination reached the itinerary step.",
        outcome=OutcomePredicate(
            attribute="demo.travel.destination_count",
            operator="gte",
            expected=1,
            intended_behavior=(
                "The live travel planner returns at least one eligible "
                "destination for the requested country and budget."
            ),
        ),
        experiments=(
            ExperimentSpec(
                key="valid_search_result",
                title="Supply one valid destination result",
                hypothesis=(
                    "The downstream itinerary path can succeed when destination "
                    "search returns an eligible row."
                ),
                expected_effect=(
                    "The live itinerary step selects Paris and the root outcome "
                    "records at least one destination."
                ),
                bounded_finding=(
                    "Downstream itinerary construction works with valid "
                    "destination data; this does not yet explain why live search "
                    "returned no rows."
                ),
                boundaries=(
                    BoundarySpec(
                        "llm",
                        "extract_trip_requirements",
                        "model_output",
                        "recorded",
                    ),
                    BoundarySpec(
                        "tool",
                        "resolve_country_code",
                        "result",
                        "recorded",
                    ),
                    BoundarySpec(
                        "tool",
                        "search_destinations",
                        "result",
                        "edited",
                        edit_strategy="replace_result_value",
                        edit_value=[PARIS_ROW],
                    ),
                ),
            ),
            ExperimentSpec(
                key="resolved_country_code",
                title="Use the resolved ISO country code",
                hypothesis=(
                    "Country resolution succeeds, but its FR value is dropped "
                    "before destination search."
                ),
                expected_effect=(
                    "A live search with country_code FR returns eligible "
                    "destinations without changing the recorded requirements."
                ),
                bounded_finding=(
                    "The live search works when its existing country_code field "
                    "receives FR, locating the fault boundary at request "
                    "construction."
                ),
                boundaries=(
                    BoundarySpec(
                        "llm",
                        "extract_trip_requirements",
                        "model_output",
                        "recorded",
                    ),
                    BoundarySpec(
                        "tool",
                        "resolve_country_code",
                        "result",
                        "recorded",
                    ),
                    BoundarySpec(
                        "tool",
                        "search_destinations",
                        "input",
                        "edited",
                        edit_strategy="set_path",
                        edit_value={
                            "path": ["country_code"],
                            "value": "FR",
                        },
                    ),
                ),
            ),
        ),
        actual_change=ActualChangeSpec(
            change_type="source",
            summary="Forward the resolved ISO code into destination search",
            details=(
                "Use the value returned by resolve_country_code as the "
                "country_code argument instead of leaving it blank."
            ),
            reference=("src/debrix_real_demo/travel.py:build_destination_search_input"),
        ),
        regression=RegressionSpec(
            name="travel_destination_not_empty",
            instructions=(
                "Run the instrumented travel scenario with the pinned "
                "OpenRouter model and no exploratory overrides."
            ),
            entrypoint_ref="uv run debrix-real-demo run travel",
        ),
    ),
    "incident": ScenarioSpec(
        slug="incident",
        agent_name="incident_triage_coordinator",
        query=(
            "Investigate elevated checkout failures from the last 30 minutes "
            "and recommend a bounded mitigation."
        ),
        expected_failure=("The incident report had no actionable telemetry evidence."),
        outcome=OutcomePredicate(
            attribute="demo.incident.actionable",
            operator="eq",
            expected=True,
            intended_behavior=(
                "The triage agent correlates recent checkout errors with a "
                "specific deployment or flag and proposes a bounded mitigation."
            ),
        ),
        experiments=(
            ExperimentSpec(
                key="recorded_error_evidence",
                title="Supply the missing checkout error evidence",
                hypothesis=(
                    "The downstream coordinator can form an actionable diagnosis "
                    "when telemetry contains the recent tax-rule timeout."
                ),
                expected_effect=(
                    "The live diagnosis correlates TAX_RULE_TIMEOUT with "
                    "checkout_tax_v2."
                ),
                bounded_finding=(
                    "The downstream diagnosis path works with relevant error "
                    "rows; this does not yet explain why the live query missed "
                    "them."
                ),
                boundaries=(
                    BoundarySpec(
                        "llm",
                        "plan_incident_investigation",
                        "model_output",
                        "recorded",
                    ),
                    BoundarySpec(
                        "tool",
                        "list_recent_deployments",
                        "result",
                        "recorded",
                    ),
                    BoundarySpec(
                        "tool",
                        "list_feature_flags",
                        "result",
                        "recorded",
                    ),
                    BoundarySpec(
                        "tool",
                        "query_error_logs",
                        "result",
                        "edited",
                        edit_strategy="replace_result_value",
                        edit_value=[INCIDENT_ERROR],
                    ),
                ),
            ),
            ExperimentSpec(
                key="correct_lookback_seconds",
                title="Use the full 30-minute telemetry window",
                hypothesis=(
                    "The planned lookback is measured in minutes but is sent to "
                    "the telemetry tool as seconds."
                ),
                expected_effect=(
                    "A live 1800-second query returns the existing checkout error "
                    "and makes the diagnosis actionable."
                ),
                bounded_finding=(
                    "The same live query returns actionable evidence at 1800 "
                    "seconds, locating a unit mismatch at the telemetry input."
                ),
                boundaries=(
                    BoundarySpec(
                        "llm",
                        "plan_incident_investigation",
                        "model_output",
                        "recorded",
                    ),
                    BoundarySpec(
                        "tool",
                        "list_recent_deployments",
                        "result",
                        "recorded",
                    ),
                    BoundarySpec(
                        "tool",
                        "list_feature_flags",
                        "result",
                        "recorded",
                    ),
                    BoundarySpec(
                        "tool",
                        "query_error_logs",
                        "input",
                        "edited",
                        edit_strategy="set_path",
                        edit_value={
                            "path": ["lookback_seconds"],
                            "value": 1800,
                        },
                    ),
                ),
            ),
        ),
        actual_change=ActualChangeSpec(
            change_type="source",
            summary="Convert investigation lookback minutes to seconds",
            details=(
                "Multiply the structured lookback_minutes value by 60 before "
                "calling the telemetry subagent."
            ),
            reference=("src/debrix_real_demo/incident.py:build_telemetry_query"),
        ),
        regression=RegressionSpec(
            name="checkout_incident_evidence_window",
            instructions=(
                "Run the instrumented incident scenario and require an "
                "actionable evidence-backed mitigation."
            ),
            entrypoint_ref="uv run debrix-real-demo run incident",
        ),
    ),
    "support": ScenarioSpec(
        slug="support",
        agent_name="support_resolution_coordinator",
        query=(
            "I was charged twice for booking B-1042. Please refund the "
            "duplicate charge."
        ),
        expected_failure=(
            "The support agent selected manual review instead of auto_refund."
        ),
        outcome=OutcomePredicate(
            attribute="demo.support.resolution",
            operator="eq",
            expected="auto_refund",
            intended_behavior=(
                "The support agent applies the duplicate-charge policy to the "
                "correct major-unit amount and selects auto_refund."
            ),
        ),
        experiments=(
            ExperimentSpec(
                key="accepted_resolution",
                title="Return the policy-eligible resolution",
                hypothesis=(
                    "The host path accepts an auto_refund decision when the "
                    "model output supplies it."
                ),
                expected_effect=(
                    "The recorded coordinator result becomes auto_refund without "
                    "calling the provider again."
                ),
                bounded_finding=(
                    "The host accepts auto_refund, but overriding the answer does "
                    "not explain why the live model chose manual review."
                ),
                boundaries=(
                    *SUPPORT_RECORDED_PREFIX,
                    BoundarySpec(
                        "llm",
                        "decide_support_resolution",
                        "model_output",
                        "edited",
                        agent_scope="support_resolution_coordinator",
                        edit_strategy="support_model_output",
                    ),
                ),
            ),
            ExperimentSpec(
                key="correct_currency_context",
                title="Present charge amounts in major currency units",
                hypothesis=(
                    "Raw billing evidence is correct, but the coordinator "
                    "renders minor units as whole euros in the model context."
                ),
                expected_effect=(
                    "With EUR 129.99 in the complete request messages, the live "
                    "model selects auto_refund under the recorded policy."
                ),
                bounded_finding=(
                    "Correcting only the amount text changes the live decision, "
                    "locating the fault boundary in evidence formatting."
                ),
                boundaries=(
                    *SUPPORT_RECORDED_PREFIX,
                    BoundarySpec(
                        "llm",
                        "decide_support_resolution",
                        "messages",
                        "edited",
                        agent_scope="support_resolution_coordinator",
                        edit_strategy="replace_text",
                        edit_value={
                            "old": "EUR 12999.00",
                            "new": "EUR 129.99",
                        },
                    ),
                ),
            ),
        ),
        actual_change=ActualChangeSpec(
            change_type="source",
            summary="Convert billing minor units before building LLM context",
            details=(
                "Divide amount_minor by 100 with Decimal arithmetic before "
                "rendering charge evidence for the coordinator model."
            ),
            reference=("src/debrix_real_demo/support.py:format_charge_amount"),
        ),
        regression=RegressionSpec(
            name="duplicate_charge_auto_refund",
            instructions=(
                "Run the instrumented support scenario and require the "
                "policy-eligible auto_refund resolution."
            ),
            entrypoint_ref="uv run debrix-real-demo run support",
        ),
    ),
}
