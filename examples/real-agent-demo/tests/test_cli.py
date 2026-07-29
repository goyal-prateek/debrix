from __future__ import annotations

from fakes import FakeScenarioLLM

from debrix_real_demo.cli import build_parser, execute_scenario


def test_cli_contract_matches_documented_commands() -> None:
    parser = build_parser()

    run = parser.parse_args(["run", "travel"])
    assert (run.command, run.scenario) == ("run", "travel")

    investigate = parser.parse_args(["rehearse", "incident", "investigate"])
    assert (
        investigate.command,
        investigate.scenario,
        investigate.phase,
    ) == ("rehearse", "incident", "investigate")

    verify = parser.parse_args(
        [
            "rehearse",
            "support",
            "verify",
            "--failure-id",
            "failure-test",
        ]
    )
    assert verify.failure_id == "failure-test"


def test_execute_scenario_returns_expected_failure_exit_code(capsys) -> None:
    exit_code = execute_scenario("travel", FakeScenarioLLM())

    captured = capsys.readouterr()
    assert exit_code == 1
    assert "expected failure" in captured.out.lower()
    assert "No eligible destination" in captured.out
