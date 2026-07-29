from __future__ import annotations

import asyncio
import copy
from typing import Any

import pytest

from debrix_real_demo.contracts import SCENARIOS
from debrix_real_demo.errors import RehearsalError
from debrix_real_demo.rehearsal import (
    apply_boundary_edit,
    run_experiment,
    select_candidates,
    verify_scenario,
)


def test_edit_strategies_preserve_complete_control_shapes() -> None:
    travel_result = {"kind": "result", "value": []}
    edited_result = apply_boundary_edit(
        travel_result,
        "replace_result_value",
        [{"destination_id": "paris-fr"}],
    )
    assert edited_result == {
        "kind": "result",
        "value": [{"destination_id": "paris-fr"}],
    }
    assert travel_result == {"kind": "result", "value": []}

    tool_input = {"query": "France", "country_code": ""}
    edited_input = apply_boundary_edit(
        tool_input,
        "set_path",
        {"path": ["country_code"], "value": "FR"},
    )
    assert edited_input == {"query": "France", "country_code": "FR"}

    model_output = {
        "kind": "result",
        "value": {
            "content": '{"resolution":"manual_review","reason":"amount"}',
            "model": "provider/model",
            "usage": {"input_tokens": 10, "output_tokens": 4},
        },
    }
    edited_output = apply_boundary_edit(model_output, "support_model_output", None)
    assert '"resolution":"auto_refund"' in edited_output["value"]["content"]
    assert edited_output["value"]["model"] == "provider/model"

    messages = {"messages": [{"role": "tool", "content": "charge: EUR 12999.00"}]}
    edited_messages = apply_boundary_edit(
        messages,
        "replace_text",
        {"old": "EUR 12999.00", "new": "EUR 129.99"},
    )
    assert edited_messages["messages"][0]["content"] == ("charge: EUR 129.99")


def test_candidate_matching_uses_semantics_and_occurrence_not_opaque_ids() -> None:
    spec = SCENARIOS["travel"].experiments[0]
    candidates = [
        {
            "span_id": "span-unrelated",
            "operation_kind": "tool",
            "operation_name": "other",
            "boundary_kind": "result",
            "agent_scope": "travel_planner",
        },
        {
            "span_id": "span-model",
            "operation_kind": "llm",
            "operation_name": "extract_trip_requirements",
            "boundary_kind": "model_output",
            "agent_scope": "travel_planner",
        },
        {
            "span_id": "span-country",
            "operation_kind": "tool",
            "operation_name": "resolve_country_code",
            "boundary_kind": "result",
            "agent_scope": "travel_planner",
        },
        {
            "span_id": "span-search",
            "operation_kind": "tool",
            "operation_name": "search_destinations",
            "boundary_kind": "result",
            "agent_scope": "travel_planner",
        },
    ]

    selected = select_candidates(candidates, spec.boundaries)

    assert [candidate["span_id"] for candidate in selected] == [
        "span-model",
        "span-country",
        "span-search",
    ]


class FakeProcess:
    def __init__(self, exit_code: int = 0) -> None:
        self.exit_code = exit_code
        self.wait_count = 0
        self.terminated = False
        self.killed = False

    async def wait(self) -> int:
        self.wait_count += 1
        return self.exit_code

    def terminate(self) -> None:
        self.terminated = True

    def kill(self) -> None:
        self.killed = True


class RecordingRunner:
    def __init__(self, exit_code: int = 0) -> None:
        self.exit_code = exit_code
        self.environments: list[dict[str, str] | None] = []
        self.processes: list[FakeProcess] = []

    async def start(
        self, scenario: str, extra_environment: dict[str, str] | None = None
    ) -> FakeProcess:
        assert scenario in SCENARIOS
        self.environments.append(copy.deepcopy(extra_environment))
        process = FakeProcess(self.exit_code)
        self.processes.append(process)
        return process


class ExperimentMcp:
    def __init__(self) -> None:
        self.calls: list[tuple[str, dict[str, Any]]] = []
        self.resolutions: list[dict[str, Any]] = []
        self._pause_index = 0
        self._boundaries = SCENARIOS["travel"].experiments[0].boundaries

    async def call(self, name: str, arguments: dict[str, Any]) -> dict[str, Any]:
        self.calls.append((name, copy.deepcopy(arguments)))
        if name == "preview_branch_boundaries":
            return {
                "candidates": [
                    {
                        "span_id": f"span-{index}",
                        "operation_kind": boundary.operation_kind,
                        "operation_name": boundary.operation_name,
                        "boundary_kind": boundary.boundary_kind,
                        "agent_scope": boundary.agent_scope or "travel_planner",
                    }
                    for index, boundary in enumerate(self._boundaries)
                ]
            }
        if name == "create_experiment_session":
            return {"id": "experiment-test", "version": 1}
        if name == "arm_experiment_session":
            return {"id": "experiment-test", "status": "armed"}
        if name == "get_experiment_control":
            if self._pause_index < len(self._boundaries):
                boundary = self._boundaries[self._pause_index]
                current = (
                    {"kind": "result", "value": []}
                    if boundary.resolution == "edited"
                    else {"kind": "result", "value": {"ok": True}}
                )
                return {
                    "session": {"status": "paused"},
                    "occurrence": {
                        "id": f"occurrence-{self._pause_index}",
                        "state": "waiting",
                        "current_value": current,
                    },
                }
            return {"session": {"status": "completed"}, "occurrence": None}
        if name == "resolve_experiment_breakpoint":
            self.resolutions.append(copy.deepcopy(arguments))
            self._pause_index += 1
            return {"decision": {"id": f"decision-{self._pause_index}"}}
        if name == "get_experiment_session":
            return {
                "id": "experiment-test",
                "status": "completed",
                "version": 4,
                "latest_attempt": {
                    "id": "attempt-test",
                    "result_snapshot_id": "snapshot-result",
                },
            }
        if name == "promote_experiment_session":
            return {
                "session": {"id": "experiment-test", "status": "promoted"},
                "branch": {"id": "branch-test"},
            }
        if name == "get_branch_comparison":
            return {
                "baseline": {"id": "snapshot-baseline"},
                "result": {"id": "snapshot-result"},
                "canonical_digest": "a" * 64,
            }
        if name == "record_branch_assessment":
            return {"id": "assessment-test"}
        if name == "create_branch_finding":
            return {"id": "finding-test"}
        raise AssertionError(f"unexpected tool call: {name}")


@pytest.mark.asyncio
async def test_experiment_controller_resolves_one_edit_and_records_finding() -> None:
    mcp = ExperimentMcp()
    runner = RecordingRunner()

    result = await run_experiment(
        mcp,
        runner,
        SCENARIOS["travel"],
        "failure-test",
        SCENARIOS["travel"].experiments[0],
        poll_interval=0,
    )

    assert result.branch_id == "branch-test"
    assert [item["resolution"] for item in mcp.resolutions] == [
        "recorded",
        "recorded",
        "edited",
    ]
    assert sum(item["resolution"] == "edited" for item in mcp.resolutions) == 1
    assert runner.processes[0].wait_count == 1
    assert any(name == "create_branch_finding" for name, _ in mcp.calls)
    comparison_calls = [
        args for name, args in mcp.calls if name == "get_branch_comparison"
    ]
    assert comparison_calls == [
        {
            "failure_id": "failure-test",
            "branch_id": "branch-test",
            "target": "parent",
        }
    ]


class HangingProcess(FakeProcess):
    def __init__(self) -> None:
        super().__init__()
        self._stopped = asyncio.Event()

    async def wait(self) -> int:
        self.wait_count += 1
        await self._stopped.wait()
        return -15

    def terminate(self) -> None:
        super().terminate()
        self._stopped.set()

    def kill(self) -> None:
        super().kill()
        self._stopped.set()


class HangingRunner(RecordingRunner):
    async def start(
        self, scenario: str, extra_environment: dict[str, str] | None = None
    ) -> HangingProcess:
        assert scenario in SCENARIOS
        self.environments.append(copy.deepcopy(extra_environment))
        process = HangingProcess()
        self.processes.append(process)
        return process


class ConflictingExperimentMcp(ExperimentMcp):
    async def call(self, name: str, arguments: dict[str, Any]) -> dict[str, Any]:
        if name == "resolve_experiment_breakpoint":
            self.calls.append((name, copy.deepcopy(arguments)))
            raise RehearsalError("version conflict")
        if name == "get_failure_workflow":
            self.calls.append((name, copy.deepcopy(arguments)))
            return {"failure": {"id": arguments["failure_id"]}}
        if name == "cancel_experiment_session":
            self.calls.append((name, copy.deepcopy(arguments)))
            return {"status": "cancelled"}
        return await super().call(name, arguments)


@pytest.mark.asyncio
async def test_experiment_conflict_rereads_state_and_stops_child() -> None:
    mcp = ConflictingExperimentMcp()
    runner = HangingRunner()

    with pytest.raises(RehearsalError, match="state was re-read"):
        await run_experiment(
            mcp,
            runner,
            SCENARIOS["travel"],
            "failure-test",
            SCENARIOS["travel"].experiments[0],
            poll_interval=0,
        )

    assert [name for name, _ in mcp.calls].count("get_failure_workflow") == 1
    assert runner.processes[0].terminated is True
    assert runner.processes[0].wait_count == 1


class VerificationMcp:
    def __init__(self) -> None:
        self.calls: list[tuple[str, dict[str, Any]]] = []
        self.failure_reads = 0

    async def call(self, name: str, arguments: dict[str, Any]) -> dict[str, Any]:
        self.calls.append((name, copy.deepcopy(arguments)))
        if name == "get_failure_verification":
            return {
                "setup": {
                    "outcome_contract": None,
                    "actual_change": None,
                }
            }
        if name == "get_failure":
            self.failure_reads += 1
            return {"failure": {"id": "failure-test", "version": 4}}
        if name in {
            "put_failure_outcome_contract",
            "put_failure_actual_change",
            "refresh_failure_verification_evidence",
        }:
            return {"ok": True}
        if name == "arm_failure_verification":
            return {
                "attempt": {"id": "verification-test", "version": 1},
                "run_token": "must-never-be-printed",
                "environment": {
                    "DEBRIX_VERIFICATION_ATTEMPT_ID": "verification-test",
                    "DEBRIX_VERIFICATION_TOKEN": "must-never-be-printed",
                },
            }
        if name == "get_failure_verification_attempt":
            return {
                "attempt": {
                    "id": "verification-test",
                    "status": "awaiting_result",
                    "version": 3,
                }
            }
        if name == "evaluate_failure_trace_predicate":
            return {
                "completion": {
                    "fixed_proof_id": "proof-test",
                    "status": "fixed",
                }
            }
        if name == "generate_failure_regression":
            return {"id": "regression-test"}
        raise AssertionError(f"unexpected tool call: {name}")


@pytest.mark.asyncio
async def test_verify_passes_secret_environment_without_returning_it() -> None:
    mcp = VerificationMcp()
    runner = RecordingRunner()

    summary = await verify_scenario(
        mcp,
        runner,
        SCENARIOS["travel"],
        "failure-test",
        poll_interval=0,
    )

    assert runner.environments == [
        {
            "DEBRIX_VERIFICATION_ATTEMPT_ID": "verification-test",
            "DEBRIX_VERIFICATION_TOKEN": "must-never-be-printed",
        }
    ]
    assert summary.fixed_proof_id == "proof-test"
    assert summary.regression_id == "regression-test"
    assert "must-never-be-printed" not in repr(summary)
    assert any(name == "evaluate_failure_trace_predicate" for name, _ in mcp.calls)
