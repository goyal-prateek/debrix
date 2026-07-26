from __future__ import annotations

import pytest

from debrix_real_demo.config import DemoSettings, load_settings
from debrix_real_demo.errors import DemoConfigurationError


def test_settings_require_an_openrouter_key_and_pinned_model() -> None:
    with pytest.raises(DemoConfigurationError, match="OPENROUTER_API_KEY"):
        DemoSettings.from_mapping({})

    with pytest.raises(DemoConfigurationError, match="DEBRIX_DEMO_MODEL"):
        DemoSettings.from_mapping({"OPENROUTER_API_KEY": "secret"})


def test_settings_reject_the_unpinned_free_router() -> None:
    with pytest.raises(DemoConfigurationError, match="one concrete model"):
        DemoSettings.from_mapping(
            {
                "OPENROUTER_API_KEY": "secret",
                "DEBRIX_DEMO_MODEL": "openrouter/free",
            }
        )


def test_settings_use_supported_defaults_without_exposing_the_key() -> None:
    settings = DemoSettings.from_mapping(
        {
            "OPENROUTER_API_KEY": "sk-sensitive",
            "DEBRIX_DEMO_MODEL": "provider/model",
        }
    )

    assert settings.model == "provider/model"
    assert settings.openrouter_base_url == "https://openrouter.ai/api/v1"
    assert settings.mcp_url == "http://127.0.0.1:17419/mcp"
    assert "sk-sensitive" not in repr(settings)


def test_settings_preserve_exported_environment_precedence() -> None:
    settings = DemoSettings.from_mapping(
        {
            "OPENROUTER_API_KEY": "exported",
            "DEBRIX_DEMO_MODEL": "provider/pinned",
            "OPENROUTER_BASE_URL": "https://router.example/v1/",
            "DEBRIX_MCP_URL": "http://127.0.0.1:29999/mcp",
        }
    )

    assert settings.openrouter_base_url == "https://router.example/v1"
    assert settings.mcp_url == "http://127.0.0.1:29999/mcp"


def test_dotenv_never_overrides_exported_values(tmp_path, monkeypatch) -> None:
    dotenv = tmp_path / ".env"
    dotenv.write_text(
        "OPENROUTER_API_KEY=file-secret\nDEBRIX_DEMO_MODEL=file/model\n",
        encoding="utf-8",
    )
    monkeypatch.setenv("OPENROUTER_API_KEY", "exported-secret")
    monkeypatch.setenv("DEBRIX_DEMO_MODEL", "exported/model")

    settings = load_settings(dotenv)

    assert settings.openrouter_api_key == "exported-secret"
    assert settings.model == "exported/model"
