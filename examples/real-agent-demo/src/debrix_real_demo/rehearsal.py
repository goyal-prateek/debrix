"""Scripted Debrix investigation and no-override verification rehearsals."""

from __future__ import annotations

import asyncio
import copy
import json
import os
import sys
import time
from collections.abc import Sequence
from contextlib import suppress
from dataclasses import dataclass
from datetime import UTC, datetime
from typing import Any, Protocol

from debrix_real_demo.contracts import (
    BoundarySpec,
    ExperimentSpec,
    ScenarioSpec,
)
from debrix_real_demo.errors import RehearsalError
from debrix_real_demo.structured import parse_json_object

TERMINAL_EXPERIMENT_STATES = {
    "completed",
    "cancelled",
    "failed",
    "promoted",
    "discarded",
}


class McpTools(Protocol):
    async def call(self, name: str, arguments: dict[str, Any]) -> dict[str, Any]: ...


class DemoProcess(Protocol):
    async def wait(self) -> int: ...

    def terminate(self) -> None: ...

    def kill(self) -> None: ...


class ScenarioRunner(Protocol):
    async def start(
        self,
        scenario: str,
        extra_environment: dict[str, str] | None = None,
    ) -> DemoProcess: ...


class SubprocessScenarioRunner:
    """Run the project-owned agent command outside Debrix."""

    async def start(
        self,
        scenario: str,
        extra_environment: dict[str, str] | None = None,
    ) -> asyncio.subprocess.Process:
        environment = os.environ.copy()
        if extra_environment:
            environment.update(extra_environment)
        return await asyncio.create_subprocess_exec(
            sys.executable,
            "-m",
            "debrix_real_demo.cli",
            "run",
            scenario,
            env=environment,
        )


@dataclass(frozen=True)
class ExperimentRunResult:
    session_id: str
    branch_id: str
    finding_id: str


@dataclass(frozen=True)
class InvestigationSummary:
    failure_id: str
    branch_ids: tuple[str, ...]
    change_summary: str
    change_reference: str


@dataclass(frozen=True)
class VerificationSummary:
    failure_id: str
    attempt_id: str
    fixed_proof_id: str
    regression_id: str


def select_candidates(
    candidates: Sequence[dict[str, Any]],
    boundaries: Sequence[BoundarySpec],
) -> list[dict[str, Any]]:
    """Resolve stable semantic boundary specs to current opaque span IDs."""

    selected: list[dict[str, Any]] = []
    for boundary in boundaries:
        matches = [
            candidate
            for candidate in candidates
            if candidate.get("operation_kind") == boundary.operation_kind
            and candidate.get("operation_name") == boundary.operation_name
            and candidate.get("boundary_kind") == boundary.boundary_kind
            and (
                boundary.agent_scope is None
                or candidate.get("agent_scope") == boundary.agent_scope
            )
        ]
        index = boundary.occurrence - 1
        if index >= len(matches):
            raise RehearsalError(
                "Could not find captured boundary "
                f"{boundary.operation_kind}:{boundary.operation_name}:"
                f"{boundary.boundary_kind} occurrence "
                f"{boundary.occurrence}."
            )
        selected.append(matches[index])
    return selected


def apply_boundary_edit(
    current_value: Any,
    strategy: str | None,
    edit_value: Any,
) -> Any:
    """Apply one shape-preserving scenario edit to a complete value."""

    if strategy is None:
        raise RehearsalError("Edited boundary has no edit strategy.")
    edited = copy.deepcopy(current_value)
    if strategy == "replace_result_value":
        if not isinstance(edited, dict) or edited.get("kind") != "result":
            raise RehearsalError(
                "Expected a complete result envelope for result editing."
            )
        edited["value"] = copy.deepcopy(edit_value)
        return edited
    if strategy == "set_path":
        if not isinstance(edit_value, dict):
            raise RehearsalError("set_path requires an edit descriptor.")
        path = edit_value.get("path")
        if not isinstance(path, list) or not path:
            raise RehearsalError("set_path requires a non-empty path.")
        target = edited
        for part in path[:-1]:
            if not isinstance(target, dict) or part not in target:
                raise RehearsalError(f"Edit path does not exist at {part!r}.")
            target = target[part]
        if not isinstance(target, dict) or path[-1] not in target:
            raise RehearsalError(f"Edit path does not exist at {path[-1]!r}.")
        target[path[-1]] = copy.deepcopy(edit_value.get("value"))
        return edited
    if strategy == "support_model_output":
        if (
            not isinstance(edited, dict)
            or edited.get("kind") != "result"
            or not isinstance(edited.get("value"), dict)
            or not isinstance(edited["value"].get("content"), str)
        ):
            raise RehearsalError("Expected a complete model-output result envelope.")
        response = parse_json_object(edited["value"]["content"])
        response["resolution"] = "auto_refund"
        response["reason"] = (
            "The duplicate charge is within the recorded auto-refund policy."
        )
        edited["value"]["content"] = json.dumps(
            response, ensure_ascii=False, separators=(",", ":")
        )
        return edited
    if strategy == "replace_text":
        if not isinstance(edit_value, dict):
            raise RehearsalError("replace_text requires old and new strings.")
        old = edit_value.get("old")
        new = edit_value.get("new")
        if not isinstance(old, str) or not isinstance(new, str):
            raise RehearsalError("replace_text requires old and new strings.")
        edited, replacements = _replace_text(edited, old, new)
        if replacements == 0:
            raise RehearsalError(f"Recorded value did not contain {old!r}.")
        return edited
    raise RehearsalError(f"Unknown edit strategy: {strategy}")


async def run_experiment(
    mcp: McpTools,
    runner: ScenarioRunner,
    scenario: ScenarioSpec,
    failure_id: str,
    experiment: ExperimentSpec,
    *,
    poll_interval: float = 0.25,
    timeout_seconds: float = 180.0,
) -> ExperimentRunResult:
    """Create, run, resolve, promote, assess, and explain one experiment."""

    preview = await mcp.call("preview_branch_boundaries", {"failure_id": failure_id})
    candidates = preview.get("candidates")
    if not isinstance(candidates, list):
        raise RehearsalError("Boundary preview did not return a candidate list.")
    selected = select_candidates(candidates, experiment.boundaries)
    created = await _mutation(
        mcp,
        "create_experiment_session",
        {
            "failure_id": failure_id,
            "title": experiment.title,
            "expected_effect": experiment.expected_effect,
            "breakpoints": [
                {
                    "span_id": candidate["span_id"],
                    "boundary_kind": candidate["boundary_kind"],
                }
                for candidate in selected
            ],
            "constants": {
                "demo_scenario": scenario.slug,
                "experiment_key": experiment.key,
            },
        },
        failure_id,
    )
    session_id = _required_string(created, "id")
    await _mutation(
        mcp,
        "arm_experiment_session",
        {"session_id": session_id},
        failure_id,
    )
    process = await runner.start(scenario.slug)
    process_wait = asyncio.create_task(process.wait())
    resolved_occurrences: set[str] = set()
    boundary_index = 0
    deadline = time.monotonic() + timeout_seconds
    try:
        while True:
            if time.monotonic() >= deadline:
                raise RehearsalError(f"Experiment {session_id} did not finish in time.")
            control = await mcp.call(
                "get_experiment_control", {"session_id": session_id}
            )
            session = control.get("session")
            if not isinstance(session, dict):
                raise RehearsalError("Experiment control did not return session state.")
            status = session.get("status")
            occurrence = control.get("occurrence")
            if (
                isinstance(occurrence, dict)
                and occurrence.get("state") == "waiting"
                and isinstance(occurrence.get("id"), str)
                and occurrence["id"] not in resolved_occurrences
            ):
                if boundary_index >= len(experiment.boundaries):
                    raise RehearsalError(
                        "The runtime paused at an unexpected extra boundary."
                    )
                boundary = experiment.boundaries[boundary_index]
                resolution: dict[str, Any] = {
                    "occurrence_id": occurrence["id"],
                    "resolution": boundary.resolution,
                }
                if boundary.resolution == "edited":
                    resolution["value"] = apply_boundary_edit(
                        occurrence.get("current_value"),
                        boundary.edit_strategy,
                        boundary.edit_value,
                    )
                await _mutation(
                    mcp,
                    "resolve_experiment_breakpoint",
                    resolution,
                    failure_id,
                )
                resolved_occurrences.add(occurrence["id"])
                boundary_index += 1
                continue
            if status in TERMINAL_EXPERIMENT_STATES:
                if status != "completed":
                    raise RehearsalError(f"Experiment ended with status {status}.")
                break
            await asyncio.sleep(poll_interval)
    except Exception:
        with suppress(Exception):
            await mcp.call("cancel_experiment_session", {"session_id": session_id})
        await _stop_process(process, process_wait)
        raise
    exit_code = await process_wait
    if exit_code != 0:
        raise RehearsalError(
            f"Experiment process exited with code {exit_code}; "
            "the expected diagnostic effect was not observed."
        )
    if boundary_index != len(experiment.boundaries):
        raise RehearsalError(
            "Experiment completed before every selected breakpoint paused."
        )
    session = await mcp.call(
        "get_experiment_session",
        {"failure_id": failure_id, "session_id": session_id},
    )
    promoted = await _mutation(
        mcp,
        "promote_experiment_session",
        {
            "session_id": session_id,
            "expected_version": _required_int(session, "version"),
            "title": experiment.title,
        },
        failure_id,
    )
    branch = promoted.get("branch")
    if not isinstance(branch, dict):
        raise RehearsalError("Promotion did not return a branch.")
    branch_id = _required_string(branch, "id")
    comparison = await mcp.call(
        "get_branch_comparison",
        {
            "failure_id": failure_id,
            "branch_id": branch_id,
            "target": "original",
        },
    )
    latest_attempt = session.get("latest_attempt")
    if not isinstance(latest_attempt, dict):
        raise RehearsalError("Completed session did not return its latest attempt.")
    assessment = await _mutation(
        mcp,
        "record_branch_assessment",
        {
            "branch_id": branch_id,
            "value": "diagnostic_pass",
            "source": "human",
            "label": "Scripted demo observation",
            "attempt_id": _required_string(latest_attempt, "id"),
            "result_snapshot_id": _nested_required_string(comparison, "result", "id"),
            "comparison_digest": _required_string(comparison, "canonical_digest"),
        },
        failure_id,
    )
    finding = await _mutation(
        mcp,
        "create_branch_finding",
        {
            "branch_id": branch_id,
            "body": experiment.bounded_finding,
            "baseline_snapshot_id": _nested_required_string(
                comparison, "baseline", "id"
            ),
            "result_snapshot_id": _nested_required_string(comparison, "result", "id"),
            "comparison_digest": _required_string(comparison, "canonical_digest"),
            "assessment_id": _required_string(assessment, "id"),
        },
        failure_id,
    )
    return ExperimentRunResult(
        session_id=session_id,
        branch_id=branch_id,
        finding_id=_required_string(finding, "id"),
    )


async def investigate_scenario(
    mcp: McpTools,
    runner: ScenarioRunner,
    scenario: ScenarioSpec,
    *,
    poll_interval: float = 0.25,
) -> InvestigationSummary:
    """Capture the baseline Failure and run every diagnostic experiment."""

    started_at = datetime.now(UTC).isoformat()
    baseline = await runner.start(scenario.slug)
    exit_code = await baseline.wait()
    if exit_code == 0:
        raise RehearsalError(
            "The baseline passed. Restore the intentional scenario defect "
            "before running the investigate rehearsal."
        )
    if exit_code != 1:
        raise RehearsalError(f"Baseline exited with setup/provider code {exit_code}.")
    failed = await mcp.call(
        "get_latest_failed_trace",
        {
            "agent_name": scenario.agent_name,
            "start_timestamp": started_at,
        },
    )
    trace_id = _trace_id_from_latest_failed(failed)
    promoted = await mcp.call("promote_trace_to_failure", {"trace_id": trace_id})
    failure = promoted.get("failure")
    if not isinstance(failure, dict):
        raise RehearsalError("Failure promotion returned no Failure.")
    failure_id = _required_string(failure, "id")
    results: list[ExperimentRunResult] = []
    for experiment in scenario.experiments:
        await _mutation(
            mcp,
            "create_failure_artifact",
            {
                "failure_id": failure_id,
                "artifact_type": "hypothesis",
                "content": experiment.hypothesis,
            },
            failure_id,
        )
        await _mutation(
            mcp,
            "create_failure_artifact",
            {
                "failure_id": failure_id,
                "artifact_type": "experiment_plan",
                "content": (
                    f"{experiment.expected_effect}\n\n"
                    "Keep every earlier selected boundary recorded and apply "
                    "exactly one edited decision."
                ),
            },
            failure_id,
        )
        results.append(
            await run_experiment(
                mcp,
                runner,
                scenario,
                failure_id,
                experiment,
                poll_interval=poll_interval,
            )
        )
    return InvestigationSummary(
        failure_id=failure_id,
        branch_ids=tuple(result.branch_id for result in results),
        change_summary=scenario.actual_change.summary,
        change_reference=scenario.actual_change.reference,
    )


async def verify_scenario(
    mcp: McpTools,
    runner: ScenarioRunner,
    scenario: ScenarioSpec,
    failure_id: str,
    *,
    poll_interval: float = 0.25,
    timeout_seconds: float = 60.0,
) -> VerificationSummary:
    """Record the real change, run without overrides, and create regression."""

    verification = await mcp.call(
        "get_failure_verification", {"failure_id": failure_id}
    )
    setup = verification.get("setup")
    if not isinstance(setup, dict):
        raise RehearsalError("Verification setup is unavailable.")
    contract_args: dict[str, Any] = {
        "failure_id": failure_id,
        "intended_behavior": scenario.outcome.intended_behavior,
        "contract_type": "trace_predicate",
        "definition_version": 1,
        "definition": scenario.outcome.mcp_definition(),
        "provenance": {
            "source": "debrix-real-agent-demo",
            "scenario": scenario.slug,
        },
    }
    existing_contract = setup.get("outcome_contract")
    if isinstance(existing_contract, dict):
        contract_args["expected_version"] = _required_int(existing_contract, "version")
    await _mutation(
        mcp,
        "put_failure_outcome_contract",
        contract_args,
        failure_id,
    )
    change_args: dict[str, Any] = {
        "failure_id": failure_id,
        "change_type": scenario.actual_change.change_type,
        "summary": scenario.actual_change.summary,
        "details": scenario.actual_change.details,
        "reference": scenario.actual_change.reference,
        "provenance": {
            "source": "debrix-real-agent-demo",
            "scenario": scenario.slug,
        },
    }
    existing_change = setup.get("actual_change")
    if isinstance(existing_change, dict):
        change_args["expected_version"] = _required_int(existing_change, "version")
    await _mutation(
        mcp,
        "put_failure_actual_change",
        change_args,
        failure_id,
    )
    failure_detail = await mcp.call("get_failure", {"failure_id": failure_id})
    failure = failure_detail.get("failure")
    if not isinstance(failure, dict):
        raise RehearsalError("Failure read returned no aggregate.")
    launch = await _mutation(
        mcp,
        "arm_failure_verification",
        {
            "failure_id": failure_id,
            "expected_failure_version": _required_int(failure, "version"),
        },
        failure_id,
    )
    attempt = launch.get("attempt")
    environment = launch.get("environment")
    if not isinstance(attempt, dict) or not isinstance(environment, dict):
        raise RehearsalError(
            "Verification launch did not return attempt and environment."
        )
    attempt_id = _required_string(attempt, "id")
    launch_environment = _validated_launch_environment(environment)
    process = await runner.start(scenario.slug, launch_environment)
    exit_code = await process.wait()
    deadline = time.monotonic() + timeout_seconds
    attempt_detail: dict[str, Any] | None = None
    while time.monotonic() < deadline:
        await mcp.call("refresh_failure_verification_evidence", {})
        attempt_detail = await mcp.call(
            "get_failure_verification_attempt",
            {"attempt_id": attempt_id},
        )
        current_attempt = attempt_detail.get("attempt")
        if (
            isinstance(current_attempt, dict)
            and current_attempt.get("status") == "awaiting_result"
        ):
            break
        if isinstance(current_attempt, dict) and current_attempt.get("status") in {
            "cancelled",
            "control_failed",
        }:
            raise RehearsalError(
                "Verification ended before outcome evaluation: "
                f"{current_attempt.get('status')}."
            )
        await asyncio.sleep(poll_interval)
    else:
        raise RehearsalError("Verification evidence did not become ready in time.")
    assert attempt_detail is not None
    current_attempt = attempt_detail["attempt"]
    evaluated = await _mutation(
        mcp,
        "evaluate_failure_trace_predicate",
        {
            "attempt_id": attempt_id,
            "expected_attempt_version": _required_int(current_attempt, "version"),
        },
        failure_id,
    )
    fixed_proof_id = _fixed_proof_id(evaluated)
    if fixed_proof_id is None:
        raise RehearsalError(
            f"No Fixed proof was created (agent exit code {exit_code}). "
            "Confirm the real source patch is applied."
        )
    regression = await _mutation(
        mcp,
        "generate_failure_regression",
        {
            "source_attempt_id": attempt_id,
            "recipe": {
                "name": scenario.regression.name,
                "instructions": scenario.regression.instructions,
                "entrypoint_ref": scenario.regression.entrypoint_ref,
                "execution_owner": "coding_agent",
                "provenance": {
                    "source": "debrix-real-agent-demo",
                    "scenario": scenario.slug,
                },
            },
        },
        failure_id,
    )
    return VerificationSummary(
        failure_id=failure_id,
        attempt_id=attempt_id,
        fixed_proof_id=fixed_proof_id,
        regression_id=_regression_id(regression),
    )


async def _mutation(
    mcp: McpTools,
    name: str,
    arguments: dict[str, Any],
    failure_id: str,
) -> dict[str, Any]:
    """Abort safely after refreshing workflow state on an MCP conflict."""

    try:
        return await mcp.call(name, arguments)
    except RehearsalError as error:
        if "conflict" not in str(error).casefold():
            raise
        try:
            await mcp.call("get_failure_workflow", {"failure_id": failure_id})
        except RehearsalError as refresh_error:
            raise RehearsalError(
                f"{name} hit a conflict and the current workflow state "
                "could not be re-read. Stop and inspect it manually."
            ) from refresh_error
        raise RehearsalError(
            f"{name} hit a conflict. Current workflow state was re-read; "
            "the controller aborted without retrying the mutation."
        ) from error


async def _stop_process(
    process: DemoProcess,
    wait_task: asyncio.Task[int],
) -> None:
    """Reap an experiment child after controller cancellation or conflict."""

    if wait_task.done():
        with suppress(Exception):
            await wait_task
        return
    process.terminate()
    try:
        await asyncio.wait_for(asyncio.shield(wait_task), timeout=5.0)
    except TimeoutError:
        process.kill()
        with suppress(Exception):
            await wait_task


def _replace_text(value: Any, old: str, new: str) -> tuple[Any, int]:
    if isinstance(value, str):
        return value.replace(old, new), value.count(old)
    if isinstance(value, list):
        result = []
        total = 0
        for item in value:
            replaced, count = _replace_text(item, old, new)
            result.append(replaced)
            total += count
        return result, total
    if isinstance(value, dict):
        result = {}
        total = 0
        for key, item in value.items():
            replaced, count = _replace_text(item, old, new)
            result[key] = replaced
            total += count
        return result, total
    return value, 0


def _trace_id_from_latest_failed(value: dict[str, Any]) -> str:
    summary = value.get("summary")
    if isinstance(summary, dict) and isinstance(summary.get("trace_id"), str):
        return summary["trace_id"]
    trace = value.get("trace")
    if isinstance(trace, dict) and isinstance(trace.get("trace_id"), str):
        return trace["trace_id"]
    raise RehearsalError("No fresh failed trace was found for this scenario.")


def _validated_launch_environment(value: dict[str, Any]) -> dict[str, str]:
    expected = {
        "DEBRIX_VERIFICATION_ATTEMPT_ID",
        "DEBRIX_VERIFICATION_TOKEN",
    }
    if set(value) != expected or not all(
        isinstance(value[key], str) and value[key] for key in expected
    ):
        raise RehearsalError("Verification launch returned an invalid environment.")
    return {key: value[key] for key in expected}


def _fixed_proof_id(value: dict[str, Any]) -> str | None:
    proof = value.get("fixed_proof")
    if isinstance(proof, dict) and isinstance(proof.get("id"), str):
        return proof["id"]
    completion = value.get("completion")
    if isinstance(completion, dict) and isinstance(
        completion.get("fixed_proof_id"), str
    ):
        return completion["fixed_proof_id"]
    return None


def _regression_id(value: dict[str, Any]) -> str:
    regression = value.get("regression")
    if isinstance(regression, dict):
        return _required_string(regression, "id")
    return _required_string(value, "id")


def _required_string(value: dict[str, Any], key: str) -> str:
    result = value.get(key)
    if not isinstance(result, str) or not result:
        raise RehearsalError(f"Expected non-empty string field {key}.")
    return result


def _required_int(value: dict[str, Any], key: str) -> int:
    result = value.get(key)
    if not isinstance(result, int) or isinstance(result, bool):
        raise RehearsalError(f"Expected integer field {key}.")
    return result


def _nested_required_string(value: dict[str, Any], parent: str, key: str) -> str:
    nested = value.get(parent)
    if not isinstance(nested, dict):
        raise RehearsalError(f"Expected object field {parent}.")
    return _required_string(nested, key)
