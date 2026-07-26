from __future__ import annotations

from debrix_real_demo.contracts import SCENARIOS


def test_registry_contains_three_complete_scenario_contracts() -> None:
    assert set(SCENARIOS) == {"travel", "incident", "support"}

    for slug, scenario in SCENARIOS.items():
        assert scenario.slug == slug
        assert scenario.agent_name
        assert scenario.query
        assert scenario.experiments
        assert scenario.actual_change.summary
        assert scenario.actual_change.reference
        assert scenario.regression.name
        assert scenario.outcome.attribute.startswith(f"demo.{slug}.")


def test_every_experiment_has_exactly_one_edited_boundary() -> None:
    for scenario in SCENARIOS.values():
        for experiment in scenario.experiments:
            edited = [
                boundary
                for boundary in experiment.boundaries
                if boundary.resolution == "edited"
            ]
            assert len(edited) == 1


def test_all_breakpoint_matchers_use_stable_semantic_fields() -> None:
    for scenario in SCENARIOS.values():
        for experiment in scenario.experiments:
            for boundary in experiment.boundaries:
                assert boundary.operation_name
                assert boundary.operation_kind in {"llm", "tool"}
                assert boundary.boundary_kind in {
                    "input",
                    "result",
                    "messages",
                    "model_output",
                }
                assert boundary.occurrence >= 1
