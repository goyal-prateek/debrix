from __future__ import annotations

import httpx
import pytest

from debrix_real_demo.config import DemoSettings
from debrix_real_demo.errors import ProviderError
from debrix_real_demo.llm import OpenRouterProvider, StructuredLLM


def settings() -> DemoSettings:
    return DemoSettings.from_mapping(
        {
            "OPENROUTER_API_KEY": "sk-test-secret",
            "DEBRIX_DEMO_MODEL": "provider/pinned",
        }
    )


def test_openrouter_request_is_pinned_and_records_usage() -> None:
    def handler(request: httpx.Request) -> httpx.Response:
        assert request.headers["authorization"] == "Bearer sk-test-secret"
        payload = __import__("json").loads(request.content)
        assert payload["model"] == "provider/pinned"
        assert payload["temperature"] == 0
        assert payload["max_tokens"] == 2_048
        assert payload["messages"] == [{"role": "user", "content": "hello"}]
        return httpx.Response(
            200,
            json={
                "choices": [{"message": {"content": '{"answer":"ok"}'}}],
                "usage": {"prompt_tokens": 12, "completion_tokens": 4},
            },
        )

    provider = OpenRouterProvider(settings(), transport=httpx.MockTransport(handler))

    content, usage, model = provider.request([{"role": "user", "content": "hello"}])

    assert content == '{"answer":"ok"}'
    assert usage == {"input_tokens": 12, "output_tokens": 4}
    assert model == "provider/pinned"


def test_openrouter_errors_never_echo_the_api_key() -> None:
    def handler(_request: httpx.Request) -> httpx.Response:
        return httpx.Response(
            401,
            json={"error": {"message": "invalid sk-test-secret"}},
        )

    provider = OpenRouterProvider(settings(), transport=httpx.MockTransport(handler))

    with pytest.raises(ProviderError) as error:
        provider.request([{"role": "user", "content": "hello"}])

    assert "401" in str(error.value)
    assert "sk-test-secret" not in str(error.value)


def test_openrouter_rejects_a_non_string_response() -> None:
    provider = OpenRouterProvider(
        settings(),
        transport=httpx.MockTransport(
            lambda _request: httpx.Response(
                200,
                json={"choices": [{"message": {"content": None}}]},
            )
        ),
    )

    with pytest.raises(ProviderError, match="neither text content nor"):
        provider.request([{"role": "user", "content": "hello"}])


def test_native_tool_call_is_captured_and_validated() -> None:
    def handler(request: httpx.Request) -> httpx.Response:
        payload = __import__("json").loads(request.content)
        assert payload["tool_choice"] == "auto"
        assert payload["tools"][0]["function"]["name"] == "lookup_booking"
        assert "AVAILABLE_TOOLS_JSON=" in payload["messages"][0]["content"]
        return httpx.Response(
            200,
            json={
                "model": "provider/routed-model",
                "choices": [
                    {
                        "message": {
                            "content": None,
                            "tool_calls": [
                                {
                                    "id": "call-1",
                                    "type": "function",
                                    "function": {
                                        "name": "lookup_booking",
                                        "arguments": '{"booking_id":"B-1042"}',
                                    },
                                }
                            ],
                        }
                    }
                ],
                "usage": {"prompt_tokens": 20, "completion_tokens": 8},
            },
        )

    llm = StructuredLLM(
        OpenRouterProvider(
            settings(),
            transport=httpx.MockTransport(handler),
        )
    )
    tool = {
        "type": "function",
        "function": {
            "name": "lookup_booking",
            "description": "Lookup one booking",
            "parameters": {
                "type": "object",
                "properties": {"booking_id": {"type": "string"}},
                "required": ["booking_id"],
            },
        },
    }

    call = llm.complete_tool_call(
        name="choose_booking_tool",
        messages=[{"role": "user", "content": "Inspect B-1042"}],
        tools=[tool],
    )

    assert call.name == "lookup_booking"
    assert call.arguments == {"booking_id": "B-1042"}
    assert call.assistant_message()["tool_calls"] == [call.raw]
