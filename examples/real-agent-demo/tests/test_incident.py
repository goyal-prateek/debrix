from __future__ import annotations

import pytest
from fakes import FakeScenarioLLM

from debrix_real_demo.errors import ExpectedScenarioFailure
from debrix_real_demo.incident import (
    IncidentResult,
    query_error_logs,
    run_incident,
)


def test_log_fixture_requires_a_large_enough_seconds_window() -> None:
    assert query_error_logs("checkout", 30) == []
    rows = query_error_logs("checkout", 1800)
    assert rows[0]["error_code"] == "TAX_RULE_TIMEOUT"


def test_incident_default_wiring_produces_the_intended_semantic_failure() -> None:
    llm = FakeScenarioLLM()

    with pytest.raises(ExpectedScenarioFailure, match="no actionable telemetry"):
        run_incident(
            "Investigate checkout failures from the last 30 minutes.",
            llm,
        )

    assert llm.calls == [
        "plan_incident_investigation",
        "synthesize_incident_diagnosis",
    ]


def test_incident_corrected_wiring_returns_an_actionable_diagnosis() -> None:
    result = run_incident(
        "Investigate checkout failures from the last 30 minutes.",
        FakeScenarioLLM(),
        telemetry_query_builder=lambda plan: {
            "service": plan["service"],
            "lookback_seconds": plan["lookback_minutes"] * 60,
        },
    )

    assert isinstance(result, IncidentResult)
    assert result.actionable is True
    assert result.diagnosis["suspected_change"] == "deploy-checkout-tax-v2"
