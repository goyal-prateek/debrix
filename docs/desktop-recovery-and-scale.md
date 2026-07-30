# Desktop recovery and supported scale

This contract applies to the `io.debrix.app` macOS desktop application.

## Startup durability

File-backed SQLite connections enable foreign keys, a five-second busy timeout,
WAL journaling, `synchronous=FULL`, and a 1,000-page automatic checkpoint.
Startup performs a bounded quick integrity check and a complete foreign-key
check before product services start.

Before a schema version advances, Debrix creates a verified snapshot with
SQLite's backup API. After every healthy startup it writes
`recovery/debrix-latest.db` through a temporary file, verifies that copy, and
atomically promotes it. The prior healthy generation is retained as
`debrix-latest.previous.db`.

Payload objects remain content-addressed. Every database-referenced payload is
decompressed and hashed before orphan cleanup is allowed. Settings, consent,
authentication state, and policy caches retain their existing atomic
temporary-write and rename behavior.

## Recovery-only startup

Debrix does not construct a new workspace when the authoritative database or a
referenced payload cannot be verified. It opens a recovery-only shell backed by
temporary runtime storage and disables:

- normal product navigation and Failure views;
- OTLP ingestion;
- the MCP server and all MCP mutation;
- authentication restore and remote Gate refresh.

The failed source is not merged, deleted, swept, or overwritten. The recovery
shell keeps bounded diagnostics, diagnostic export, data-folder reveal,
verified-backup restore, and restart actions available without backend access.

An explicit restore first validates the recovery snapshot, creates and verifies
a second restore candidate with SQLite's backup API, and moves the failed
database plus WAL/SHM sidecars into a timestamped quarantine. Only then is the
candidate atomically promoted. Normal product access remains disabled until the
application restarts.

Recovery metadata exposed to the webview contains only status, stable code,
safe guidance, backup age/size, and whether the source was preserved. It never
contains a local path, prompt, evidence body, payload, account identifier,
email, token, or artifact URL.

### Stable startup codes

| Code | Meaning | Safe next action |
| --- | --- | --- |
| `DATA_ROOT_UNAVAILABLE` | The permanent application-data directory could not be prepared. | Inspect diagnostics and directory access; retry launch. |
| `DATABASE_INTEGRITY_FAILED` | The SQLite database could not be opened or verified. | Restore the latest verified backup or contact support with the code. |
| `PAYLOAD_ROOT_UNAVAILABLE` | The payload-object directory could not be opened. | Check disk/directory access; retry launch. |
| `PAYLOAD_INDEX_UNAVAILABLE` | Database payload references could not be enumerated. | Keep the source untouched and retry or restore. |
| `PAYLOAD_OBJECT_UNAVAILABLE` | A referenced content-addressed object is missing or unreadable. | Restore a verified generation or recover the object before restart. |
| `PAYLOAD_HASH_MISMATCH` | A referenced object does not match its SHA-256 address. | Do not ingest or sweep; restore a verified generation. |
| `RECOVERY_BACKUP_FAILED` | Product data is healthy, but the rotating snapshot could not be refreshed. | Continue read/write work cautiously and retry after resolving storage access. |
| `RECOVERY_BACKUP_INVALID` | The selected snapshot failed integrity checks. | Preserve both generations and contact support. |
| `RECOVERY_SOURCE_QUARANTINE_FAILED` | The failed source could not be moved safely. | No restore was promoted; resolve disk access and retry. |
| `RECOVERY_RESTORE_PROMOTION_FAILED` | The verified restore candidate could not be promoted. | The failed source is rolled back when possible; inspect diagnostics and retry. |
| `RECOVERY_RESTART_REQUIRED` | A verified restore was promoted. | Restart Debrix before normal access. |

Lower-level recovery operations also use closed `RECOVERY_*` codes for
candidate creation, interrupted temporary files, backup initialization/copy,
and restore validation. User-facing diagnostics never include raw exception
text.

## Supported Gate scale

The Gate acceptance envelope is:

- 5,000 spans in one immutable evidence snapshot;
- 128 pinned, content-addressed payloads loaded only through bounded chunks;
- 100 Failure rows per inbox page.

The Waterfall renders at most a viewport-sized virtual window with 12 rows of
overscan once a trace exceeds 200 spans. Virtualization preserves canonical tree
order, selection, Arrow Up/Down and Home/End reachability, and `aria-posinset` /
`aria-setsize` semantics.

The deterministic Rust acceptance fixture measures ingest, immutable
promotion, 100-Failure creation, list pagination, Failure detail, audit
projection, payload chunk read, verified backup, restart, and post-restart
detail. It also asserts that ordered snapshot reads use
`idx_failure_evidence_spans_time`.

CI-safe upper bounds are intentionally generous:

| Operation | Budget |
| --- | ---: |
| 5,000-span ingest | 30 seconds |
| 5,000-span immutable promotion | 30 seconds |
| 100 Failure ingests and promotions | 45 seconds |
| Detail, audit, payload chunk, query-plan check, and verified backup | 20 seconds |
| Restart and immutable snapshot read | 20 seconds |

On the 2026-07-30 Apple Silicon development run, the observed debug-test times
were approximately 0.43 s, 0.67 s, 0.09 s, 0.59 s, and 0.57 s respectively.
Release-candidate evidence should record the exact machine and exact-commit
results instead of treating these local numbers as universal guarantees.

## Operator recovery rehearsal

1. Export sanitized recovery diagnostics and record only the stable code.
2. Confirm the UI says the failed source is preserved.
3. If a verified snapshot is available, choose **Restore verified backup**.
4. Do not move or delete the source, WAL, SHM, payload, or recovery files by
   hand.
5. After a successful restore, choose **Restart Debrix**.
6. Confirm startup is healthy, the expected Failure is present, and a fresh
   rotating snapshot is available.
7. If any step returns a closed recovery error, stop and escalate with that
   code; do not send database contents or local paths.
