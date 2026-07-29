"""Environment loading for the OpenRouter and MCP demo boundaries."""

from __future__ import annotations

import os
from collections.abc import Mapping
from dataclasses import dataclass, field
from os import PathLike

from dotenv import load_dotenv

from debrix_real_demo.errors import DemoConfigurationError

DEFAULT_OPENROUTER_BASE_URL = "https://openrouter.ai/api/v1"
DEFAULT_MCP_URL = "http://127.0.0.1:17419/mcp"


@dataclass(frozen=True)
class DemoSettings:
    """Validated settings with a secret-safe representation."""

    openrouter_api_key: str = field(repr=False)
    model: str
    openrouter_base_url: str = DEFAULT_OPENROUTER_BASE_URL
    mcp_url: str = DEFAULT_MCP_URL

    @classmethod
    def from_mapping(cls, values: Mapping[str, str]) -> DemoSettings:
        api_key = values.get("OPENROUTER_API_KEY", "").strip()
        if not api_key:
            raise DemoConfigurationError(
                "OPENROUTER_API_KEY is required. Add it to the ignored .env "
                "file or export it for this shell."
            )
        model = values.get("DEBRIX_DEMO_MODEL", "").strip()
        if not model:
            raise DemoConfigurationError(
                "DEBRIX_DEMO_MODEL is required so baseline and experiment "
                "runs use the same pinned OpenRouter model."
            )
        if model == "openrouter/free":
            raise DemoConfigurationError(
                "DEBRIX_DEMO_MODEL must name one concrete model; "
                "openrouter/free is a router and can select different models "
                "between baseline and experiment runs."
            )
        base_url = (
            values.get("OPENROUTER_BASE_URL", DEFAULT_OPENROUTER_BASE_URL)
            .strip()
            .rstrip("/")
        )
        mcp_url = values.get("DEBRIX_MCP_URL", DEFAULT_MCP_URL).strip()
        if not base_url.startswith(("http://", "https://")):
            raise DemoConfigurationError("OPENROUTER_BASE_URL must be an HTTP(S) URL.")
        if not mcp_url.startswith(("http://", "https://")):
            raise DemoConfigurationError("DEBRIX_MCP_URL must be an HTTP(S) URL.")
        return cls(
            openrouter_api_key=api_key,
            model=model,
            openrouter_base_url=base_url,
            mcp_url=mcp_url,
        )


def load_settings(
    dotenv_path: str | PathLike[str] | None = None,
) -> DemoSettings:
    """Load an optional local .env without replacing exported variables."""

    load_dotenv(dotenv_path=dotenv_path, override=False)
    return DemoSettings.from_mapping(os.environ)
