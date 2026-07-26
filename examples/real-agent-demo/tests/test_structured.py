from __future__ import annotations

import pytest

from debrix_real_demo.errors import StructuredOutputError
from debrix_real_demo.structured import parse_json_object, require_fields


def test_parse_json_object_accepts_plain_and_fenced_json() -> None:
    assert parse_json_object('{"country": "France"}') == {"country": "France"}
    assert parse_json_object('```json\n{"country": "France"}\n```') == {
        "country": "France"
    }


@pytest.mark.parametrize(
    "payload",
    [
        "",
        'Here is the answer: {"country":"France"}',
        "[]",
        "{not-json}",
        "```python\n{'country': 'France'}\n```",
    ],
)
def test_parse_json_object_rejects_non_contract_output(payload: str) -> None:
    with pytest.raises(StructuredOutputError):
        parse_json_object(payload)


def test_require_fields_reports_missing_contract_fields() -> None:
    with pytest.raises(StructuredOutputError, match="days"):
        require_fields({"country": "France"}, {"country", "days"})
