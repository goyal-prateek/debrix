from __future__ import annotations

import pytest
from fakes import FakeScenarioLLM

from debrix_real_demo.errors import ExpectedScenarioFailure
from debrix_real_demo.travel import (
    TravelResult,
    get_travel_advisory,
    resolve_country_code,
    run_travel,
    search_destinations,
)


def test_travel_tools_distinguish_country_names_from_iso_codes() -> None:
    assert resolve_country_code("France") == "FR"
    assert (
        search_destinations(
            query="France",
            country_code="",
            days=2,
            budget_eur=700,
        )
        == []
    )
    results = search_destinations(
        query="France",
        country_code="FR",
        days=2,
        budget_eur=700,
    )
    assert results[0]["destination_id"] == "paris-fr"
    assert get_travel_advisory("FR")["risk"] == "normal"


def test_travel_default_wiring_produces_the_intended_semantic_failure() -> None:
    llm = FakeScenarioLLM()

    with pytest.raises(ExpectedScenarioFailure, match="No eligible destination"):
        run_travel(
            "Plan a two-day city break in France under EUR 700.",
            llm,
        )

    assert llm.calls == [
        "extract_trip_requirements",
        "compose_itinerary",
    ]


def test_travel_corrected_wiring_returns_a_valid_itinerary() -> None:
    llm = FakeScenarioLLM()

    result = run_travel(
        "Plan a two-day city break in France under EUR 700.",
        llm,
        search_input_builder=lambda requirements, country_code: {
            "query": requirements["country"],
            "country_code": country_code,
            "days": requirements["days"],
            "budget_eur": requirements["budget_eur"],
        },
    )

    assert isinstance(result, TravelResult)
    assert result.destination_count == 2
    assert result.itinerary["destination_id"] == "paris-fr"
