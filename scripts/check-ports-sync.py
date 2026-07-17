#!/usr/bin/env python3
"""Fail if listen-port defaults drift from packages/ports.json."""

from __future__ import annotations

import importlib.util
import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CANONICAL = ROOT / "packages" / "ports.json"
SDK_COPY = ROOT / "packages" / "sdk-python" / "src" / "debrix" / "ports.json"
MCP_JSON = ROOT / "apps" / "ide-plugin" / "mcp.json"
MCP_DOT = ROOT / "apps" / "ide-plugin" / ".mcp.json"

# Legacy OTel defaults — must not remain as Debrix listen ports.
FORBIDDEN = re.compile(r":431[89]\b|127\.0\.0\.1:431[89]")

# Surfaces that must not keep the old OTel-standard Debrix listen ports.
SCAN_GLOBS = [
    "packages/sdk-python/src/**/*.py",
    "packages/sdk-python/tests/**/*.py",
    "apps/ide-plugin/**/*.{json,md}",
    "apps/desktop/src/**/*.{ts,tsx}",
    "apps/desktop/README.md",
    "README.md",
    "docs/OTLP_Contract.md",
    "docs/IDE_MCP_Setup.md",
    "examples/**/*.{py,md}",
]


def main() -> int:
    errors: list[str] = []

    canonical = json.loads(CANONICAL.read_text(encoding="utf-8"))
    sdk_copy = json.loads(SDK_COPY.read_text(encoding="utf-8"))
    if canonical != sdk_copy:
        errors.append(f"SDK ports.json diverges from {CANONICAL.relative_to(ROOT)}")

    host = canonical["host"]
    otlp = int(canonical["otlpPort"])
    mcp = int(canonical["mcpPort"])
    expected_otlp = f"http://{host}:{otlp}"
    expected_mcp = f"http://{host}:{mcp}/mcp"

    # Load ports.py without importing the full debrix package (avoids OTel deps).
    ports_py = SDK_COPY.parent / "ports.py"
    spec = importlib.util.spec_from_file_location("debrix_ports_check", ports_py)
    if spec is None or spec.loader is None:
        errors.append(f"could not load {ports_py.relative_to(ROOT)}")
    else:
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        if mod.DEFAULT_OTLP_ENDPOINT != expected_otlp:
            errors.append(
                f"SDK DEFAULT_OTLP_ENDPOINT={mod.DEFAULT_OTLP_ENDPOINT!r} != {expected_otlp!r}"
            )
        if mod.DEFAULT_MCP_URL != expected_mcp:
            errors.append(
                f"SDK DEFAULT_MCP_URL={mod.DEFAULT_MCP_URL!r} != {expected_mcp!r}"
            )

    for path in (MCP_JSON, MCP_DOT):
        data = json.loads(path.read_text(encoding="utf-8"))
        url = data["mcpServers"]["debrix"].get("url")
        if url != expected_mcp:
            errors.append(f"{path.relative_to(ROOT)} url={url!r} != {expected_mcp!r}")

    for pattern in SCAN_GLOBS:
        for path in ROOT.glob(pattern):
            if not path.is_file():
                continue
            text = path.read_text(encoding="utf-8", errors="ignore")
            if FORBIDDEN.search(text):
                errors.append(f"legacy :4318/:4319 found in {path.relative_to(ROOT)}")

    if errors:
        print("check-ports-sync failed:")
        for e in errors:
            print(f"  - {e}")
        return 1

    print(
        f"OK — defaults {expected_otlp} / {expected_mcp} "
        f"(from {CANONICAL.relative_to(ROOT)})"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
