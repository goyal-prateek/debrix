"""Error taxonomy used by the demo CLI."""

from __future__ import annotations


class DemoError(Exception):
    """Base class for failures the CLI can present without a traceback."""


class DemoConfigurationError(DemoError):
    """The local demo environment is incomplete or unsafe."""


class ProviderError(DemoError):
    """OpenRouter failed before returning a usable model response."""


class StructuredOutputError(DemoError):
    """A model response violated the scenario's JSON contract."""


class ExpectedScenarioFailure(DemoError):
    """The intentionally broken agent violated its explicit outcome contract."""

    def __init__(self, scenario: str, message: str) -> None:
        self.scenario = scenario
        super().__init__(message)


class RehearsalError(DemoError):
    """The scripted MCP rehearsal could not safely continue."""
