#!/usr/bin/env python3
"""Fail if listen-port defaults drift from packages/ports.json.

Desktop (`packages/ports.json`) is the source of truth for listen ports.
When this repo sits in the multi-root workspace next to `debrix-sdk` and
`debrix-plugin`, those siblings are checked too.
"""

from __future__ import annotations

import importlib.util
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
WORKSPACE = ROOT.parent
CANONICAL = ROOT / "packages" / "ports.json"

SDK_ROOT = WORKSPACE / "debrix-sdk"
PLUGIN_ROOT = WORKSPACE / "debrix-plugin"
SDK_COPY = SDK_ROOT / "src" / "debrix" / "ports.json"
SDK_PORTS_PY = SDK_ROOT / "src" / "debrix" / "ports.py"
MCP_JSON = PLUGIN_ROOT / "mcp.json"
MCP_DOT = PLUGIN_ROOT / ".mcp.json"

# Legacy OTel defaults — must not remain as Debrix listen ports.
FORBIDDEN = re.compile(r":431[89]\b|127\.0\.0\.1:431[89]")

SCAN_GLOBS = [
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
    host = canonical["host"]
    otlp = int(canonical["otlpPort"])
    mcp = int(canonical["mcpPort"])
    expected_otlp = f"http://{host}:{otlp}"
    expected_mcp = f"http://{host}:{mcp}/mcp"

    if SDK_COPY.is_file():
        sdk_copy = json.loads(SDK_COPY.read_text(encoding="utf-8"))
        if canonical != sdk_copy:
            errors.append("debrix-sdk ports.json diverges from packages/ports.json")

        if SDK_PORTS_PY.is_file():
            spec = importlib.util.spec_from_file_location("debrix_ports_check", SDK_PORTS_PY)
            if spec is None or spec.loader is None:
                errors.append("could not load debrix-sdk ports.py")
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
    else:
        print("note: debrix-sdk not found beside this repo — skipping SDK port checks", file=sys.stderr)

    if PLUGIN_ROOT.is_dir():
        for path in (MCP_JSON, MCP_DOT):
            if not path.is_file():
                errors.append(f"missing {path}")
                continue
            data = json.loads(path.read_text(encoding="utf-8"))
            url = data["mcpServers"]["debrix"].get("url")
            if url != expected_mcp:
                errors.append(f"{path} url={url!r} != {expected_mcp!r}")
    else:
        print("note: debrix-plugin not found beside this repo — skipping plugin port checks", file=sys.stderr)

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
