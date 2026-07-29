"""Support resolution coordinator with a currency-unit formatting defect."""

from __future__ import annotations

import json
from collections.abc import Callable
from copy import deepcopy
from dataclasses import dataclass
from decimal import Decimal
from typing import Any

from debrix import trace_agent, trace_tool

from debrix_real_demo.errors import (
    ExpectedScenarioFailure,
    StructuredOutputError,
)
from debrix_real_demo.protocols import JsonLLM

AmountFormatter = Callable[[int, str], str]

_SUPPORT_TOOLS = [
    {
        "type": "function",
        "function": {
            "name": "get_recent_charges",
            "description": "Fetch captured charges for one booking.",
            "parameters": {
                "type": "object",
                "properties": {"booking_id": {"type": "string"}},
                "required": ["booking_id"],
                "additionalProperties": False,
            },
        },
    },
    {
        "type": "function",
        "function": {
            "name": "get_customer_profile",
            "description": "Fetch account context for one customer.",
            "parameters": {
                "type": "object",
                "properties": {"customer_id": {"type": "string"}},
                "required": ["customer_id"],
                "additionalProperties": False,
            },
        },
    },
    {
        "type": "function",
        "function": {
            "name": "get_refund_policy",
            "description": "Fetch the refund policy for a market and case category.",
            "parameters": {
                "type": "object",
                "properties": {
                    "market": {"type": "string"},
                    "category": {"type": "string"},
                },
                "required": ["market", "category"],
                "additionalProperties": False,
            },
        },
    },
]

_PROFILES = {
    "customer-77": {
        "customer_id": "customer-77",
        "tier": "standard",
        "market": "DE",
        "currency": "EUR",
    }
}
_CHARGES = {
    "B-1042": [
        {
            "charge_id": "ch-original",
            "booking_id": "B-1042",
            "customer_id": "customer-77",
            "amount_minor": 12999,
            "currency": "EUR",
            "captured_at": "2026-07-25T10:00:00Z",
        },
        {
            "charge_id": "ch-duplicate",
            "booking_id": "B-1042",
            "customer_id": "customer-77",
            "amount_minor": 12999,
            "currency": "EUR",
            "captured_at": "2026-07-25T10:00:04Z",
        },
    ]
}
_POLICY = {
    "policy_id": "duplicate-charge-eu-v3",
    "market": "DE",
    "category": "duplicate_charge",
    "max_auto_refund_major": "500.00",
    "resolution": "auto_refund",
}


@dataclass(frozen=True)
class SupportResult:
    resolution: str
    decision: dict[str, Any]


@trace_tool(name="get_customer_profile")
def get_customer_profile(customer_id: str) -> dict[str, Any]:
    return deepcopy(_PROFILES[customer_id])


@trace_tool(name="get_recent_charges")
def get_recent_charges(booking_id: str) -> list[dict[str, Any]]:
    return deepcopy(_CHARGES[booking_id])


@trace_tool(name="get_refund_policy")
def get_refund_policy(market: str, category: str) -> dict[str, Any]:
    if market == _POLICY["market"] and category == _POLICY["category"]:
        return deepcopy(_POLICY)
    return {
        "policy_id": "manual-review-default",
        "market": market,
        "category": category,
        "resolution": "manual_review",
    }


@trace_agent(name="account_context_subagent")
def account_context_subagent(customer_id: str, llm: JsonLLM) -> dict[str, Any]:
    profile, assessment = _run_support_tool_loop(
        agent_name="account_context",
        task=(
            "Find the account market and currency for customer "
            f"{customer_id}. Choose the most appropriate available tool."
        ),
        expected_tool="get_customer_profile",
        llm=llm,
        summary_fields={"finding", "market", "currency"},
    )
    if not isinstance(profile, dict):
        raise StructuredOutputError(
            "account_context_subagent expected one profile object."
        )
    return {"profile": profile, "assessment": assessment}


@trace_agent(name="billing_evidence_subagent")
def billing_evidence_subagent(
    booking_id: str,
    llm: JsonLLM,
) -> dict[str, Any]:
    charges, assessment = _run_support_tool_loop(
        agent_name="billing_evidence",
        task=(
            "Investigate whether booking "
            f"{booking_id} has duplicate captured charges. Choose the most "
            "appropriate available tool."
        ),
        expected_tool="get_recent_charges",
        llm=llm,
        summary_fields={"finding", "customer_id", "charge_count"},
    )
    if not isinstance(charges, list) or not all(
        isinstance(charge, dict) for charge in charges
    ):
        raise StructuredOutputError(
            "billing_evidence_subagent expected an array of charges."
        )
    return {"charges": charges, "assessment": assessment}


@trace_agent(name="policy_subagent")
def policy_subagent(market: str, category: str, llm: JsonLLM) -> dict[str, Any]:
    policy, assessment = _run_support_tool_loop(
        agent_name="policy",
        task=(
            f"Find the applicable {category} policy for market {market}. "
            "Choose the most appropriate available tool."
        ),
        expected_tool="get_refund_policy",
        llm=llm,
        summary_fields={
            "finding",
            "resolution",
            "max_auto_refund_major",
        },
    )
    if not isinstance(policy, dict):
        raise StructuredOutputError("policy_subagent expected one policy object.")
    return {"policy": policy, "assessment": assessment}


def format_charge_amount(amount_minor: int, currency: str) -> str:
    """Render the billing amount for the coordinator's evidence message."""

    amount = Decimal(amount_minor)
    return f"{currency} {amount:.2f}"


def run_support(
    query: str,
    llm: JsonLLM,
    *,
    amount_formatter: AmountFormatter = format_charge_amount,
) -> SupportResult:
    """Run the complete support-resolution coordinator."""

    with trace_agent(
        "support_resolution_coordinator", arguments={"query": query}
    ) as root_span:
        case = _classify_case(query, llm)
        billing_evidence = billing_evidence_subagent(case["booking_id"], llm)
        charges = billing_evidence["charges"]
        customer_id = charges[0]["customer_id"]
        account_evidence = account_context_subagent(customer_id, llm)
        profile = account_evidence["profile"]
        policy_evidence = policy_subagent(profile["market"], case["category"], llm)
        policy = policy_evidence["policy"]
        decision = _decide_resolution(
            query,
            case,
            profile,
            charges,
            policy,
            {
                "billing": billing_evidence["assessment"],
                "account": account_evidence["assessment"],
                "policy": policy_evidence["assessment"],
            },
            llm,
            amount_formatter,
        )
        resolution = str(decision["resolution"])
        root_span.set_attribute("demo.support.resolution", resolution)
        if resolution != "auto_refund":
            raise ExpectedScenarioFailure(
                "support",
                "The support agent selected manual_review instead of auto_refund.",
            )
        return SupportResult(resolution=resolution, decision=decision)


def _classify_case(query: str, llm: JsonLLM) -> dict[str, Any]:
    value = llm.complete_json(
        name="classify_support_case",
        messages=[
            {
                "role": "system",
                "content": (
                    "Classify the support request. Return JSON only with "
                    "booking_id and category. Use category duplicate_charge "
                    "only when the customer reports two captures."
                ),
            },
            {"role": "user", "content": query},
        ],
        required_fields={"booking_id", "category"},
    )
    if not all(isinstance(value[field], str) for field in ("booking_id", "category")):
        raise StructuredOutputError("booking_id and category must be strings.")
    return value


def _run_support_tool_loop(
    *,
    agent_name: str,
    task: str,
    expected_tool: str,
    llm: JsonLLM,
    summary_fields: set[str],
) -> tuple[Any, dict[str, Any]]:
    messages: list[dict[str, Any]] = [
        {
            "role": "system",
            "content": (
                "You are a bounded support subagent. Choose exactly one "
                "function tool from the supplied catalog. Do not answer from "
                "memory. After the tool result arrives, return JSON only."
            ),
        },
        {"role": "user", "content": task},
    ]
    tool_call = llm.complete_tool_call(
        name=f"{agent_name}_choose_tool",
        messages=messages,
        tools=_SUPPORT_TOOLS,
    )
    if tool_call.name != expected_tool:
        raise StructuredOutputError(
            f"{agent_name} selected {tool_call.name}, expected {expected_tool} "
            "for this bounded task."
        )
    tool_result = _execute_support_tool(tool_call.name, tool_call.arguments)
    summary = llm.complete_json(
        name=f"{agent_name}_interpret_result",
        messages=[
            *messages,
            tool_call.assistant_message(),
            {
                "role": "tool",
                "tool_call_id": tool_call.call_id,
                "name": tool_call.name,
                "content": json.dumps(
                    tool_result,
                    ensure_ascii=False,
                    separators=(",", ":"),
                ),
            },
            {
                "role": "system",
                "content": (
                    "Interpret only the returned tool evidence. Return JSON "
                    "with exactly the requested evidence summary fields: "
                    + ", ".join(sorted(summary_fields))
                    + "."
                ),
            },
        ],
        required_fields=summary_fields,
    )
    return tool_result, summary


def _execute_support_tool(name: str, arguments: dict[str, Any]) -> Any:
    if name == "get_recent_charges":
        return get_recent_charges(_required_tool_string(arguments, "booking_id"))
    if name == "get_customer_profile":
        return get_customer_profile(_required_tool_string(arguments, "customer_id"))
    if name == "get_refund_policy":
        return get_refund_policy(
            _required_tool_string(arguments, "market"),
            _required_tool_string(arguments, "category"),
        )
    raise StructuredOutputError(f"Unsupported support tool call: {name}")


def _required_tool_string(arguments: dict[str, Any], key: str) -> str:
    value = arguments.get(key)
    if not isinstance(value, str) or not value:
        raise StructuredOutputError(f"Tool argument {key} must be a non-empty string.")
    return value


def _decide_resolution(
    query: str,
    case: dict[str, Any],
    profile: dict[str, Any],
    charges: list[dict[str, Any]],
    policy: dict[str, Any],
    subagent_assessments: dict[str, Any],
    llm: JsonLLM,
    amount_formatter: AmountFormatter,
) -> dict[str, Any]:
    charge_lines = [
        (
            f"{charge['charge_id']}: "
            f"{amount_formatter(charge['amount_minor'], charge['currency'])}"
        )
        for charge in charges
    ]
    return llm.complete_json(
        name="decide_support_resolution",
        messages=[
            {
                "role": "system",
                "content": (
                    "Apply only the supplied policy and evidence. Return JSON "
                    "only with resolution and reason. Select auto_refund for "
                    "two matching duplicate charges only when each rendered "
                    "major-unit amount is at or below the policy maximum; "
                    "otherwise select manual_review."
                ),
            },
            {"role": "user", "content": query},
            {
                "role": "tool",
                "name": "case",
                "content": ("CASE_JSON=" + json.dumps(case, separators=(",", ":"))),
            },
            {
                "role": "tool",
                "name": "account_context_subagent",
                "content": (
                    "PROFILE_JSON=" + json.dumps(profile, separators=(",", ":"))
                ),
            },
            {
                "role": "tool",
                "name": "billing_evidence_subagent",
                "content": "CHARGES_TEXT=" + " | ".join(charge_lines),
            },
            {
                "role": "tool",
                "name": "policy_subagent",
                "content": ("POLICY_JSON=" + json.dumps(policy, separators=(",", ":"))),
            },
            {
                "role": "tool",
                "name": "subagent_assessments",
                "content": (
                    "ASSESSMENTS_JSON="
                    + json.dumps(
                        subagent_assessments,
                        ensure_ascii=False,
                        separators=(",", ":"),
                    )
                ),
            },
        ],
        required_fields={"resolution", "reason"},
    )
