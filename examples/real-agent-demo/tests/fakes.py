from __future__ import annotations

import json
from typing import Any

from debrix_real_demo.protocols import ToolCall


class FakeScenarioLLM:
    """Deterministic JSON model used only by offline tests."""

    def __init__(self) -> None:
        self.calls: list[str] = []

    def complete_json(
        self,
        *,
        name: str,
        messages: list[dict[str, Any]],
        required_fields: set[str],
    ) -> dict[str, Any]:
        self.calls.append(name)
        body = "\n".join(str(message.get("content", "")) for message in messages)
        if name == "extract_trip_requirements":
            value = {
                "country": "France",
                "days": 2,
                "budget_eur": 700,
                "interests": ["food", "museums"],
            }
        elif name == "compose_itinerary":
            candidates = _json_after(body, "CANDIDATES_JSON=")
            value = {
                "destination_id": (
                    candidates[0]["destination_id"] if candidates else None
                ),
                "summary": (
                    "Two days in Paris."
                    if candidates
                    else "No eligible destination found."
                ),
                "estimated_total_eur": (
                    candidates[0]["estimated_total_eur"] if candidates else 0
                ),
            }
        elif name == "plan_incident_investigation":
            value = {"service": "checkout", "lookback_minutes": 30}
        elif name == "synthesize_incident_diagnosis":
            actionable = "TAX_RULE_TIMEOUT" in body
            value = {
                "actionable": actionable,
                "suspected_change": ("deploy-checkout-tax-v2" if actionable else None),
                "mitigation": (
                    "disable checkout_tax_v2"
                    if actionable
                    else "collect more telemetry"
                ),
                "evidence_ids": (["log-checkout-1042"] if actionable else []),
            }
        elif name == "classify_support_case":
            value = {
                "booking_id": "B-1042",
                "category": "duplicate_charge",
            }
        elif name == "billing_evidence_interpret_result":
            value = {
                "finding": "Two matching captured charges were found.",
                "customer_id": "customer-77",
                "charge_count": 2,
            }
        elif name == "account_context_interpret_result":
            value = {
                "finding": "Customer is in the German EUR market.",
                "market": "DE",
                "currency": "EUR",
            }
        elif name == "policy_interpret_result":
            value = {
                "finding": "Duplicate charges are eligible through EUR 500.",
                "resolution": "auto_refund",
                "max_auto_refund_major": "500.00",
            }
        elif name == "decide_support_resolution":
            value = {
                "resolution": (
                    "auto_refund" if "EUR 129.99" in body else "manual_review"
                ),
                "reason": "Applied the recorded duplicate-charge policy.",
            }
        else:
            raise AssertionError(f"unexpected fake LLM call: {name}")
        assert required_fields <= value.keys()
        return value

    def complete_tool_call(
        self,
        *,
        name: str,
        messages: list[dict[str, Any]],
        tools: list[dict[str, Any]],
    ) -> ToolCall:
        self.calls.append(name)
        tool_names = {
            tool["function"]["name"]
            for tool in tools
            if isinstance(tool.get("function"), dict)
        }
        assert tool_names == {
            "get_recent_charges",
            "get_customer_profile",
            "get_refund_policy",
        }
        if name == "billing_evidence_choose_tool":
            tool_name = "get_recent_charges"
            arguments = {"booking_id": "B-1042"}
        elif name == "account_context_choose_tool":
            tool_name = "get_customer_profile"
            arguments = {"customer_id": "customer-77"}
        elif name == "policy_choose_tool":
            tool_name = "get_refund_policy"
            arguments = {
                "market": "DE",
                "category": "duplicate_charge",
            }
        else:
            raise AssertionError(f"unexpected fake tool-call LLM: {name}")
        call_id = f"call-{name}"
        raw = {
            "id": call_id,
            "type": "function",
            "function": {
                "name": tool_name,
                "arguments": json.dumps(arguments, separators=(",", ":")),
            },
        }
        return ToolCall(
            call_id=call_id,
            name=tool_name,
            arguments=arguments,
            raw=raw,
        )


def _json_after(body: str, marker: str) -> Any:
    for line in body.splitlines():
        if line.startswith(marker):
            return json.loads(line.removeprefix(marker))
    raise AssertionError(f"missing JSON marker {marker!r}")
