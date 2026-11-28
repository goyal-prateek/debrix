# Debrix

A local-first debugger for AI agents. Capture a failing run, investigate its evidence, try controlled tool or model changes, and verify the real fix.

Debrix runs on your Mac. Traces and payloads stay in a local SQLite database and payload store. The desktop requires no account, invitation, hosted backend, or API key.

## What you can do

- Browse agent traces, spans, tool calls, and model responses.
- Preserve a failed run as an immutable Failure with notes and hypotheses.
- Mock tools and replay captured runs.
- Compare controlled experiments at agent boundaries.
- Record a success contract, verify an independently applied fix, and save regression recipes.
- Use the same investigation workflow from your IDE through the local MCP server.

Debrix returns launch bindings for experiments and verification; you or your coding agent run your project commands.

## Quick start

Supported development platform: macOS, with Apple Silicon as the CI target. Install Node.js 22.23.4+, pnpm 10.12.4, Rust stable, and Xcode Command Line Tools first.

```sh
git clone https://github.com/goyal-prateek/debrix.git
cd debrix
pnpm install --frozen-lockfile
pnpm dev:desktop
```

No `.env` is needed for the desktop. See [SETUP.md](SETUP.md) for prerequisites, builds, optional integrations, and troubleshooting.

Install the [Python SDK](https://github.com/goyal-prateek/debrix-sdk) in your agent project:

```sh
pip install debrix
```

```python
from debrix import configure, force_flush, trace_agent

configure(batch=False)

@trace_agent("example")
def run():
    return "Hello from Debrix"

run()
force_flush()
```

With Debrix running, open **Traces** to inspect the run. Promote a failed run to **Failures** to begin an investigation.

## Connect your IDE

Add this entry to your IDE's MCP configuration, or use **Connections → Add to Cursor** in Debrix:

```json
{
  "mcpServers": {
    "debrix": { "url": "http://127.0.0.1:17419/mcp" }
  }
}
```

The desktop listens on loopback only:

- OTLP/HTTP: `http://127.0.0.1:17418` (`POST /v1/traces`)
- MCP: `http://127.0.0.1:17419/mcp`

Change busy ports in **Connections**, then update your SDK/IDE configuration. The companion [IDE plugin](https://github.com/goyal-prateek/debrix-plugin) supplies debugging skills.

## Repository

```text
apps/desktop/             Tauri + Rust backend and React UI
apps/landing/             Optional marketing website (Astro + Vue)
packages/design-system/   Shared design tokens and UI styles
packages/ports.json       Default local listen ports
examples/real-agent-demo/ Agent examples and investigation walkthroughs
```

The Python SDK and IDE plugin are separate repositories. The desktop does not use the separate `python-engine` service, Supabase, MongoDB, or Logfire.

## Privacy

Agent traces can contain prompts, model responses, tool arguments, and secrets. Treat your local data and exports as sensitive. Local OTLP/MCP endpoints have no account authentication; connect trusted local clients and do not expose these ports to a network.

PostHog analytics and Sentry crash transports are optional build-time integrations. The committed environment templates leave both unset, so default community builds send neither. Independent switches are available in **Settings → Privacy**. Logfire is not a desktop dependency.

## Contribute

See [CONTRIBUTING.md](CONTRIBUTING.md) for checks and pull requests, [SECURITY.md](SECURITY.md) for private vulnerability reporting, and [SETUP.md](SETUP.md) for local development.

## License

[MIT](LICENSE). The SDK and IDE plugin are also MIT licensed.
