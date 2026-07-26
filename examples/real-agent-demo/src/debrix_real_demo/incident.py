"""Incident triage coordinator with a realistic time-unit defect."""

from __future__ import annotations

import json
from collections.abc import Callable
from copy import deepcopy
from dataclasses import dataclass
from typing import Any

from debrix import trace_agent, trace_tool

from debrix_real_demo.errors import (
    ExpectedScenarioFailure,
    StructuredOutputError,
)
from debrix_real_demo.protocols import JsonLLM

InvestigationPlan = dict[str, Any]
TelemetryQueryBuilder = Callable[[InvestigationPlan], dict[str, Any]]

_DEPLOYMENTS = [
    {
        "deployment_id": "deploy-checkout-tax-v2",
        "service": "checkout",
        "age_seconds": 900,
        "summary": "Enable tax rules v2",
    }
]
_FLAGS = [
    {
        "key": "checkout_tax_v2",
        "service": "checkout",
        "enabled": True,
        "changed_age_seconds": 900,
    }
]
_ERRORS = [
    {
        "event_id": "log-checkout-1042",
        "service": "checkout",
        "age_seconds": 720,
        "error_code": "TAX_RULE_TIMEOUT",
        "feature_flag": "checkout_tax_v2",
    }
]


@dataclass(frozen=True)
class IncidentResult:
    actionable: bool
    diagnosis: dict[str, Any]
    error_count: int


@trace_tool(name="list_recent_deployments")
def list_recent_deployments(service: str) -> list[dict[str, Any]]:
    return deepcopy([row for row in _DEPLOYMENTS if row["service"] == service])


@trace_tool(name="list_feature_flags")
def list_feature_flags(service: str) -> list[dict[str, Any]]:
    return deepcopy([row for row in _FLAGS if row["service"] == service])


@trace_tool(name="query_error_logs")
def query_error_logs(service: str, lookback_seconds: int) -> list[dict[str, Any]]:
    return deepcopy(
        [
            row
            for row in _ERRORS
            if row["service"] == service and row["age_seconds"] <= lookback_seconds
        ]
    )


@trace_agent(name="change_context_subagent")
def change_context_subagent(service: str) -> dict[str, Any]:
    return {
        "deployments": list_recent_deployments(service),
        "feature_flags": list_feature_flags(service),
    }


@trace_agent(name="telemetry_subagent")
def telemetry_subagent(service: str, lookback_seconds: int) -> list[dict[str, Any]]:
    return query_error_logs(service, lookback_seconds)


def build_telemetry_query(plan: InvestigationPlan) -> dict[str, Any]:
    """Translate the investigation plan into the log service request."""

    return {
        "service": str(plan["service"]),
        "lookback_seconds": int(plan["lookback_minutes"]),
    }


def run_incident(
    query: str,
    llm: JsonLLM,
    *,
    telemetry_query_builder: TelemetryQueryBuilder = (build_telemetry_query),
) -> IncidentResult:
    """Run the complete incident-triage coordinator."""

    with trace_agent(
        "incident_triage_coordinator", arguments={"query": query}
    ) as root_span:
        plan = _plan_investigation(query, llm)
        change_context = change_context_subagent(plan["service"])
        telemetry_query = telemetry_query_builder(plan)
        errors = telemetry_subagent(**telemetry_query)
        diagnosis = _synthesize_diagnosis(query, plan, change_context, errors, llm)
        actionable = (
            bool(errors)
            and diagnosis.get("actionable") is True
            and diagnosis.get("suspected_change") == "deploy-checkout-tax-v2"
            and diagnosis.get("mitigation") == "disable checkout_tax_v2"
        )
        root_span.set_attribute("demo.incident.actionable", actionable)
        root_span.set_attribute("demo.incident.matched_error_count", len(errors))
        if not actionable:
            raise ExpectedScenarioFailure(
                "incident",
                "The incident report had no actionable telemetry evidence.",
            )
        return IncidentResult(
            actionable=True,
            diagnosis=diagnosis,
            error_count=len(errors),
        )


def _plan_investigation(query: str, llm: JsonLLM) -> InvestigationPlan:
    value = llm.complete_json(
        name="plan_incident_investigation",
        messages=[
            {
                "role": "system",
                "content": (
                    "Extract a bounded incident investigation. Return JSON only "
                    "with service and lookback_minutes. Preserve the user's time "
                    "unit and do not diagnose before evidence is collected."
                ),
            },
            {"role": "user", "content": query},
        ],
        required_fields={"service", "lookback_minutes"},
    )
    if not isinstance(value["service"], str):
        raise StructuredOutputError("service must be a string.")
    lookback = value["lookback_minutes"]
    if not isinstance(lookback, int) or isinstance(lookback, bool) or lookback <= 0:
        raise StructuredOutputError("lookback_minutes must be a positive integer.")
    return value


def _synthesize_diagnosis(
    query: str,
    plan: InvestigationPlan,
    change_context: dict[str, Any],
    errors: list[dict[str, Any]],
    llm: JsonLLM,
) -> dict[str, Any]:
    return llm.complete_json(
        name="synthesize_incident_diagnosis",
        messages=[
            {
                "role": "system",
                "content": (
                    "Correlate only the supplied evidence. Return JSON only "
                    "with actionable (boolean), suspected_change, mitigation, "
                    "and evidence_ids. Use mitigation 'disable "
                    "checkout_tax_v2' only when recent errors explicitly name "
                    "that flag."
                ),
            },
            {"role": "user", "content": query},
            {
                "role": "tool",
                "name": "investigation_plan",
                "content": ("PLAN_JSON=" + json.dumps(plan, separators=(",", ":"))),
            },
            {
                "role": "tool",
                "name": "change_context_subagent",
                "content": (
                    "CHANGES_JSON=" + json.dumps(change_context, separators=(",", ":"))
                ),
            },
            {
                "role": "tool",
                "name": "telemetry_subagent",
                "content": ("ERRORS_JSON=" + json.dumps(errors, separators=(",", ":"))),
            },
        ],
        required_fields={
            "actionable",
            "suspected_change",
            "mitigation",
            "evidence_ids",
        },
    )
