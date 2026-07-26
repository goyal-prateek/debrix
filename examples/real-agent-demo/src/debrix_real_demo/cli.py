"""Command-line entrypoint for the three agent demos and MCP rehearsals."""

from __future__ import annotations

import argparse
import asyncio
import json
import sys
from collections.abc import Sequence
from dataclasses import asdict

from debrix import configure, force_flush

from debrix_real_demo.config import DemoSettings, load_settings
from debrix_real_demo.contracts import SCENARIOS
from debrix_real_demo.errors import (
    DemoError,
    ExpectedScenarioFailure,
)
from debrix_real_demo.incident import run_incident
from debrix_real_demo.llm import OpenRouterProvider, StructuredLLM
from debrix_real_demo.mcp_client import connect_mcp
from debrix_real_demo.protocols import JsonLLM
from debrix_real_demo.rehearsal import (
    SubprocessScenarioRunner,
    investigate_scenario,
    verify_scenario,
)
from debrix_real_demo.support import run_support
from debrix_real_demo.travel import run_travel


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="debrix-real-demo",
        description=("Run realistic broken agents or rehearse their Debrix workflow."),
    )
    commands = parser.add_subparsers(dest="command", required=True)
    run = commands.add_parser("run", help="Run one instrumented scenario")
    run.add_argument("scenario", choices=sorted(SCENARIOS))

    rehearse = commands.add_parser(
        "rehearse", help="Drive the Debrix workflow over MCP"
    )
    rehearse.add_argument("scenario", choices=sorted(SCENARIOS))
    phases = rehearse.add_subparsers(dest="phase", required=True)
    phases.add_parser(
        "investigate",
        help="Capture the Failure and run the diagnostic experiments",
    )
    verify = phases.add_parser(
        "verify",
        help="Verify an already-applied source patch with no overrides",
    )
    verify.add_argument("--failure-id", required=True)
    return parser


def execute_scenario(scenario: str, llm: JsonLLM) -> int:
    """Run one agent and convert its bounded result to a stable exit code."""

    spec = SCENARIOS[scenario]
    try:
        if scenario == "travel":
            result = run_travel(spec.query, llm)
        elif scenario == "incident":
            result = run_incident(spec.query, llm)
        else:
            result = run_support(spec.query, llm)
    except ExpectedScenarioFailure as error:
        print(f"expected failure [{error.scenario}]: {error}", flush=True)
        return 1
    except DemoError as error:
        print(f"demo error [{scenario}]: {error}", file=sys.stderr)
        return 2
    print(
        json.dumps(
            {"scenario": scenario, "result": asdict(result)},
            ensure_ascii=False,
            indent=2,
        ),
        flush=True,
    )
    return 0


def main(argv: Sequence[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    try:
        try:
            settings = load_settings()
        except DemoError as error:
            print(f"configuration error: {error}", file=sys.stderr)
            return 2
        if args.command == "run":
            configure(
                batch=False,
                service_name=f"debrix-real-demo-{args.scenario}",
            )
            llm = StructuredLLM(OpenRouterProvider(settings))
            return execute_scenario(args.scenario, llm)
        try:
            return asyncio.run(_run_rehearsal(args, settings))
        except DemoError as error:
            print(f"rehearsal error: {error}", file=sys.stderr)
            return 2
    finally:
        force_flush(timeout_millis=10_000)


async def _run_rehearsal(args: argparse.Namespace, settings: DemoSettings) -> int:
    scenario = SCENARIOS[args.scenario]
    runner = SubprocessScenarioRunner()
    async with connect_mcp(settings.mcp_url) as mcp:
        if args.phase == "investigate":
            summary = await investigate_scenario(mcp, runner, scenario)
            print(json.dumps(asdict(summary), indent=2, ensure_ascii=False))
            print(
                "\nApply the real source patch, then run:\n"
                f"  uv run debrix-real-demo rehearse {scenario.slug} "
                f"verify --failure-id {summary.failure_id}",
                flush=True,
            )
            return 0
        summary = await verify_scenario(
            mcp,
            runner,
            scenario,
            args.failure_id,
        )
        print(json.dumps(asdict(summary), indent=2, ensure_ascii=False))
        return 0


if __name__ == "__main__":
    raise SystemExit(main())
