from __future__ import annotations

from decimal import Decimal

import pytest
from fakes import FakeScenarioLLM

from debrix_real_demo.errors import ExpectedScenarioFailure
from debrix_real_demo.support import (
    SupportResult,
    format_charge_amount,
    get_recent_charges,
    run_support,
)


def test_billing_fixture_uses_minor_currency_units() -> None:
    charges = get_recent_charges("B-1042")
    assert [charge["amount_minor"] for charge in charges] == [12999, 12999]
    assert format_charge_amount(12999, "EUR") == "EUR 12999.00"


def test_support_default_wiring_produces_the_intended_semantic_failure() -> None:
    with pytest.raises(
        ExpectedScenarioFailure, match="manual_review instead of auto_refund"
    ):
        run_support(
            "I was charged twice for booking B-1042.",
            FakeScenarioLLM(),
        )


def test_support_corrected_wiring_returns_auto_refund() -> None:
    def corrected_formatter(amount_minor: int, currency: str) -> str:
        amount = Decimal(amount_minor) / Decimal("100")
        return f"{currency} {amount:.2f}"

    llm = FakeScenarioLLM()
    result = run_support(
        "I was charged twice for booking B-1042.",
        llm,
        amount_formatter=corrected_formatter,
    )

    assert isinstance(result, SupportResult)
    assert result.resolution == "auto_refund"
    assert llm.calls == [
        "classify_support_case",
        "billing_evidence_choose_tool",
        "billing_evidence_interpret_result",
        "account_context_choose_tool",
        "account_context_interpret_result",
        "policy_choose_tool",
        "policy_interpret_result",
        "decide_support_resolution",
    ]
