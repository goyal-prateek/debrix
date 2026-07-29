"""Travel planner with a realistic country-contract integration defect."""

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

Requirements = dict[str, Any]
SearchInputBuilder = Callable[[Requirements, str], dict[str, Any]]

_DESTINATIONS = [
    {
        "destination_id": "paris-fr",
        "city": "Paris",
        "country_code": "FR",
        "estimated_total_eur": 640,
        "tags": ["food", "museums"],
    },
    {
        "destination_id": "lyon-fr",
        "city": "Lyon",
        "country_code": "FR",
        "estimated_total_eur": 520,
        "tags": ["food", "history"],
    },
    {
        "destination_id": "nice-fr",
        "city": "Nice",
        "country_code": "FR",
        "estimated_total_eur": 780,
        "tags": ["coast", "food"],
    },
]


@dataclass(frozen=True)
class TravelResult:
    destination_count: int
    itinerary: dict[str, Any]
    advisory: dict[str, Any]


@trace_tool(name="resolve_country_code")
def resolve_country_code(country: str) -> str:
    """Resolve a display country name to the inventory's canonical code."""

    normalized = country.strip().casefold()
    aliases = {
        "france": "FR",
        "french republic": "FR",
        "fr": "FR",
    }
    return aliases.get(normalized, country.strip().upper())


@trace_tool(name="search_destinations")
def search_destinations(
    *,
    query: str,
    country_code: str,
    days: int,
    budget_eur: int,
) -> list[dict[str, Any]]:
    """Search deterministic inventory using its real API-shaped contract."""

    query_key = query.strip().casefold()
    code = country_code.strip().upper()
    rows = [
        row
        for row in _DESTINATIONS
        if row["estimated_total_eur"] <= budget_eur
        and days >= 1
        and (
            (code and row["country_code"] == code)
            or (not code and row["city"].casefold() == query_key)
        )
    ]
    return deepcopy(rows)


@trace_tool(name="get_travel_advisory")
def get_travel_advisory(country_code: str) -> dict[str, Any]:
    """Return a stable advisory record from a local service fixture."""

    if country_code != "FR":
        return {"country_code": country_code, "risk": "unknown"}
    return {
        "country_code": "FR",
        "risk": "normal",
        "summary": "Normal travel precautions apply.",
    }


def build_destination_search_input(
    requirements: Requirements, resolved_country_code: str
) -> dict[str, Any]:
    """Build the request used by the legacy destination search adapter."""

    _ = resolved_country_code
    return {
        "query": str(requirements["country"]),
        "country_code": "",
        "days": int(requirements["days"]),
        "budget_eur": int(requirements["budget_eur"]),
    }


def run_travel(
    query: str,
    llm: JsonLLM,
    *,
    search_input_builder: SearchInputBuilder = (build_destination_search_input),
) -> TravelResult:
    """Run the complete instrumented travel-planning scenario."""

    with trace_agent("travel_planner", arguments={"query": query}) as root_span:
        requirements = _extract_requirements(query, llm)
        country_code = resolve_country_code(requirements["country"])
        search_input = search_input_builder(requirements, country_code)
        destinations = search_destinations(**search_input)
        advisory = get_travel_advisory(country_code)
        root_span.set_attribute("demo.travel.destination_count", len(destinations))
        itinerary = _compose_itinerary(
            query,
            requirements,
            destinations,
            advisory,
            llm,
        )
        if not destinations:
            raise ExpectedScenarioFailure(
                "travel",
                "No eligible destination reached the itinerary step.",
            )
        eligible_ids = {destination["destination_id"] for destination in destinations}
        if itinerary.get("destination_id") not in eligible_ids:
            raise StructuredOutputError(
                "The itinerary did not select one of the live destination rows."
            )
        return TravelResult(
            destination_count=len(destinations),
            itinerary=itinerary,
            advisory=advisory,
        )


def _extract_requirements(query: str, llm: JsonLLM) -> Requirements:
    value = llm.complete_json(
        name="extract_trip_requirements",
        messages=[
            {
                "role": "system",
                "content": (
                    "Extract a travel request. Return JSON only with country "
                    "(display name), days (integer), budget_eur (integer), and "
                    "interests (string array). Do not invent a destination."
                ),
            },
            {"role": "user", "content": query},
        ],
        required_fields={"country", "days", "budget_eur", "interests"},
    )
    if not isinstance(value["country"], str):
        raise StructuredOutputError("country must be a string.")
    for field in ("days", "budget_eur"):
        if (
            not isinstance(value[field], int)
            or isinstance(value[field], bool)
            or value[field] <= 0
        ):
            raise StructuredOutputError(f"{field} must be a positive integer.")
    if not isinstance(value["interests"], list) or not all(
        isinstance(item, str) for item in value["interests"]
    ):
        raise StructuredOutputError("interests must be an array of strings.")
    return value


def _compose_itinerary(
    query: str,
    requirements: Requirements,
    destinations: list[dict[str, Any]],
    advisory: dict[str, Any],
    llm: JsonLLM,
) -> dict[str, Any]:
    return llm.complete_json(
        name="compose_itinerary",
        messages=[
            {
                "role": "system",
                "content": (
                    "Create a grounded itinerary using only CANDIDATES_JSON. "
                    "Return JSON only with destination_id, summary, and "
                    "estimated_total_eur. When there are no candidates, use "
                    "null destination_id and explain that no eligible row was "
                    "found."
                ),
            },
            {"role": "user", "content": query},
            {
                "role": "tool",
                "name": "requirements",
                "content": (
                    "REQUIREMENTS_JSON="
                    + json.dumps(requirements, separators=(",", ":"))
                ),
            },
            {
                "role": "tool",
                "name": "search_destinations",
                "content": (
                    "CANDIDATES_JSON=" + json.dumps(destinations, separators=(",", ":"))
                ),
            },
            {
                "role": "tool",
                "name": "get_travel_advisory",
                "content": (
                    "ADVISORY_JSON=" + json.dumps(advisory, separators=(",", ":"))
                ),
            },
        ],
        required_fields={
            "destination_id",
            "summary",
            "estimated_total_eur",
        },
    )
