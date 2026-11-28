# Contributing to Debrix

Read [SETUP.md](SETUP.md) to run the desktop. The Rust backend owns persistence, ingestion, and domain services; the React UI and local MCP server share those services.

For a bug report, include your macOS version, Debrix version, steps to reproduce, and a minimal sanitized example. Remove prompts, payloads, API keys, personal data, and local filesystem paths. Do not attach your Debrix database. Report security vulnerabilities privately as described in [SECURITY.md](SECURITY.md).

Before a pull request, run the frontend tests/build and Rust format, Clippy, and tests listed in SETUP.md. Add a regression test for behavior changes. Keep unrelated formatting and refactors separate. Describe the problem, resulting behavior, and validation in the PR.

Use your own provider credentials for optional examples. Keep environment files, signing keys, generated bundles, databases, and real trace captures out of commits. SDK API changes belong in the separate SDK repository; do not require a sibling checkout for normal app development.

Contributions are provided under the repository's MIT license.
