//! SQLite storage for ingested OTLP traces.
//!
//! Schema: `traces`, `spans`, `attributes`, `events`. Migrations run on open.

use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::RwLock;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use opentelemetry_proto::tonic::collector::trace::v1::ExportTraceServiceRequest;
use opentelemetry_proto::tonic::common::v1::any_value::Value as AnyValueKind;
use opentelemetry_proto::tonic::common::v1::{AnyValue, KeyValue};
use rusqlite::backup::Backup;
use rusqlite::functions::FunctionFlags;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::semconv;

pub(crate) mod analytics;
pub(crate) mod audit;
pub(crate) mod branches;
mod failures;
pub(crate) mod reproductions;
pub(crate) mod verification;

/// OTel StatusCode::Error (proto enum value).
const STATUS_ERROR: i32 = 2;
const LATEST_SCHEMA_VERSION: i64 = 18;

#[derive(Debug, Clone, Copy)]
pub struct PayloadUpsert<'a> {
    pub sha256: &'a str,
    pub path: &'a str,
    pub bytes: i64,
    pub kind: Option<&'a str>,
    pub service_name: Option<&'a str>,
    pub agent_name: Option<&'a str>,
    pub trace_id: Option<&'a str>,
}

pub type ReplayBlobReader<'a> = dyn Fn(&str) -> Option<String> + 'a;

const MIGRATION_V1: &str = r#"
CREATE TABLE IF NOT EXISTS schema_migrations (
  version INTEGER PRIMARY KEY,
  applied_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS traces (
  trace_id TEXT PRIMARY KEY,
  service_name TEXT,
  started_at_ns INTEGER,
  ended_at_ns INTEGER,
  span_count INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS spans (
  span_id TEXT PRIMARY KEY,
  trace_id TEXT NOT NULL REFERENCES traces(trace_id),
  parent_span_id TEXT,
  name TEXT NOT NULL,
  kind INTEGER NOT NULL DEFAULT 0,
  debrix_kind TEXT,
  status_code INTEGER NOT NULL DEFAULT 0,
  status_message TEXT,
  start_time_unix_nano INTEGER NOT NULL DEFAULT 0,
  end_time_unix_nano INTEGER NOT NULL DEFAULT 0,
  service_name TEXT
);

CREATE INDEX IF NOT EXISTS idx_spans_trace_id ON spans(trace_id);
CREATE INDEX IF NOT EXISTS idx_spans_start ON spans(start_time_unix_nano DESC);

CREATE TABLE IF NOT EXISTS attributes (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  span_id TEXT NOT NULL REFERENCES spans(span_id) ON DELETE CASCADE,
  key TEXT NOT NULL,
  value TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_attributes_span_id ON attributes(span_id);

CREATE TABLE IF NOT EXISTS events (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  span_id TEXT NOT NULL REFERENCES spans(span_id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  time_unix_nano INTEGER NOT NULL DEFAULT 0,
  attributes_json TEXT
);

CREATE INDEX IF NOT EXISTS idx_events_span_id ON events(span_id);
"#;

const MIGRATION_V2: &str = r#"
CREATE TABLE IF NOT EXISTS payloads (
  sha256 TEXT PRIMARY KEY,
  path TEXT NOT NULL,
  bytes INTEGER NOT NULL,
  original_bytes INTEGER,
  kind TEXT,
  service_name TEXT,
  trace_id TEXT,
  truncated INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX IF NOT EXISTS idx_payloads_trace_id ON payloads(trace_id);
CREATE INDEX IF NOT EXISTS idx_payloads_service_name ON payloads(service_name);
"#;

const MIGRATION_V3: &str = r#"
ALTER TABLE payloads ADD COLUMN agent_name TEXT;
CREATE INDEX IF NOT EXISTS idx_payloads_agent_name ON payloads(agent_name);
"#;

const MIGRATION_V5: &str = r#"
ALTER TABLE traces ADD COLUMN manual_failed INTEGER NOT NULL DEFAULT 0;
"#;

const MIGRATION_V6: &str = r#"
CREATE TABLE IF NOT EXISTS mock_rules (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL,
  name TEXT NOT NULL,
  server TEXT,
  enabled INTEGER NOT NULL DEFAULT 1,
  match_args_json TEXT,
  mode TEXT NOT NULL,
  delay_ms INTEGER,
  result_json TEXT,
  error_kind TEXT,
  error_message TEXT,
  created_at TEXT NOT NULL DEFAULT (datetime('now')),
  updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX IF NOT EXISTS idx_mock_rules_lookup
  ON mock_rules(kind, name, enabled);
"#;

const MIGRATION_V7: &str = r#"
CREATE TABLE IF NOT EXISTS replay_sessions (
  id TEXT PRIMARY KEY,
  source_trace_id TEXT NOT NULL,
  mode TEXT NOT NULL,
  status TEXT NOT NULL,
  result_trace_id TEXT,
  agent_name TEXT,
  tape_json TEXT NOT NULL,
  cursor_json TEXT,
  diff_json TEXT,
  created_at TEXT NOT NULL DEFAULT (datetime('now')),
  updated_at TEXT NOT NULL DEFAULT (datetime('now')),
  completed_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_replay_sessions_status
  ON replay_sessions(status);
CREATE INDEX IF NOT EXISTS idx_replay_sessions_created
  ON replay_sessions(created_at DESC);
"#;

/// Per-trace links to content-addressed blobs so identical payloads across runs
/// still appear as separate Memory conversations.
const MIGRATION_V4: &str = r#"
CREATE TABLE IF NOT EXISTS payload_refs (
  sha256 TEXT NOT NULL,
  trace_id TEXT NOT NULL,
  kind TEXT,
  service_name TEXT,
  agent_name TEXT,
  bytes INTEGER NOT NULL,
  created_at TEXT NOT NULL DEFAULT (datetime('now')),
  PRIMARY KEY (sha256, trace_id)
);

CREATE INDEX IF NOT EXISTS idx_payload_refs_trace_id ON payload_refs(trace_id);
CREATE INDEX IF NOT EXISTS idx_payload_refs_agent_name ON payload_refs(agent_name);

INSERT OR IGNORE INTO payload_refs (sha256, trace_id, kind, service_name, agent_name, bytes)
SELECT sha256, trace_id, kind, service_name, agent_name, bytes
FROM payloads
WHERE trace_id IS NOT NULL AND trace_id != '';
"#;

/// Denormalized span rows for SQL WHERE filtering (Logfire-style `records`).
const RECORDS_VIEW: &str = r#"
CREATE VIEW IF NOT EXISTS records AS
SELECT
  s.span_id AS span_id,
  s.trace_id AS trace_id,
  s.name AS name,
  s.debrix_kind AS debrix_kind,
  s.status_code AS status_code,
  s.service_name AS service_name,
  (
    SELECT a.value
    FROM attributes a
    WHERE a.span_id = s.span_id AND a.key = 'debrix.agent.name'
    LIMIT 1
  ) AS agent_name,
  s.start_time_unix_nano AS start_time_unix_nano,
  CASE
    WHEN s.end_time_unix_nano >= s.start_time_unix_nano
    THEN s.end_time_unix_nano - s.start_time_unix_nano
    ELSE 0
  END AS duration_ns,
  CASE WHEN s.status_code = 2 THEN 1 ELSE 0 END AS has_error
FROM spans s;
"#;

const MIGRATION_V13_BRANCH_ATTEMPT_PREFIX_CURSOR: &str = r#"
ALTER TABLE branch_attempts
  ADD COLUMN prefix_cursor INTEGER NOT NULL DEFAULT 0
  CHECK (prefix_cursor >= 0);
"#;

const MIGRATION_V14_BRANCH_CLAIM_CONSUMED_STATUS: &str = r#"
ALTER TABLE branch_control_claims RENAME TO branch_control_claims_v13;

CREATE TABLE branch_control_claims (
  id TEXT PRIMARY KEY,
  attempt_id TEXT NOT NULL REFERENCES branch_attempts(id) ON DELETE CASCADE,
  request_id TEXT NOT NULL,
  request_hash TEXT NOT NULL
    CHECK (length(request_hash) = 64
      AND request_hash NOT GLOB '*[^0123456789abcdef]*'),
  token_digest TEXT NOT NULL
    CHECK (length(token_digest) = 64
      AND token_digest NOT GLOB '*[^0123456789abcdef]*'),
  status TEXT NOT NULL CHECK (
    status IN ('reserved', 'acknowledged', 'consumed', 'expired')
  ),
  expires_at TEXT NOT NULL,
  acknowledged_at TEXT,
  created_at TEXT NOT NULL,
  CHECK (
    (status = 'reserved' AND acknowledged_at IS NULL)
    OR (status = 'acknowledged' AND acknowledged_at IS NOT NULL)
    OR status IN ('consumed', 'expired')
  ),
  UNIQUE (attempt_id, request_id)
);

INSERT INTO branch_control_claims (
  id, attempt_id, request_id, request_hash, token_digest, status,
  expires_at, acknowledged_at, created_at
)
SELECT
  id, attempt_id, request_id, request_hash, token_digest, status,
  expires_at, acknowledged_at, created_at
FROM branch_control_claims_v13;

DROP TABLE branch_control_claims_v13;

CREATE INDEX idx_branch_control_claim_expiry
  ON branch_control_claims(status, expires_at);
CREATE UNIQUE INDEX uq_branch_one_live_claim
  ON branch_control_claims(attempt_id)
  WHERE status IN ('reserved', 'acknowledged');
"#;

#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
    aggregate_delete_authorized: Arc<AtomicBool>,
    telemetry_identity: Arc<RwLock<Option<crate::telemetry_identity::TelemetryIdentityState>>>,
}

pub(super) struct AggregateDeleteAuthorization<'a> {
    flag: &'a AtomicBool,
}

impl Drop for AggregateDeleteAuthorization<'_> {
    fn drop(&mut self) {
        self.flag.store(false, Ordering::SeqCst);
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpanRow {
    pub span_id: String,
    pub trace_id: String,
    pub parent_span_id: Option<String>,
    pub name: String,
    pub debrix_kind: Option<String>,
    pub status_code: i32,
    pub status_message: Option<String>,
    pub start_time_unix_nano: i64,
    pub end_time_unix_nano: i64,
    pub service_name: Option<String>,
    /// ``mock`` | ``replay`` when ``debrix.stub`` is set; otherwise omitted/null.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stub: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceRow {
    pub trace_id: String,
    pub service_name: Option<String>,
    pub agent_name: Option<String>,
    pub started_at_ns: Option<i64>,
    pub ended_at_ns: Option<i64>,
    pub duration_ns: Option<i64>,
    pub span_count: i64,
    pub has_error: bool,
    #[serde(default)]
    pub manual_failed: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FindSpansFilter {
    pub span_name: Option<String>,
    pub agent_name: Option<String>,
    pub trace_id: Option<String>,
    pub debrix_kind: Option<String>,
    pub has_error: Option<bool>,
    pub from_ns: Option<i64>,
    pub to_ns: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundSpanRow {
    pub span_id: String,
    pub trace_id: String,
    pub parent_span_id: Option<String>,
    pub name: String,
    pub debrix_kind: Option<String>,
    pub agent_name: Option<String>,
    pub status_code: i32,
    pub status_message: Option<String>,
    pub start_time_unix_nano: i64,
    pub duration_ns: i64,
    pub has_error: bool,
    pub service_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttributeRow {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpanEventRow {
    pub name: String,
    pub time_unix_nano: i64,
    pub attributes_json: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpanDetail {
    pub span: SpanRow,
    pub attributes: Vec<AttributeRow>,
    pub events: Vec<SpanEventRow>,
}

#[derive(Debug, Clone, Default)]
pub struct TraceListFilter {
    pub failed_only: bool,
    pub agent_name: Option<String>,
    pub from_ns: Option<i64>,
    pub to_ns: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineBucket {
    pub start_ns: i64,
    pub end_ns: i64,
    pub count: i64,
    pub error_count: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PayloadMeta {
    pub sha256: String,
    pub path: String,
    pub bytes: i64,
    pub original_bytes: Option<i64>,
    pub kind: Option<String>,
    pub service_name: Option<String>,
    pub agent_name: Option<String>,
    pub trace_id: Option<String>,
    pub truncated: bool,
}

type PayloadOwnership = (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);
type PayloadTraceRef = (String, Option<String>, Option<String>, Option<String>);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryConversation {
    pub trace_id: String,
    pub agent_name: Option<String>,
    pub service_name: Option<String>,
    pub title: Option<String>,
    pub started_at_ns: Option<i64>,
    pub has_error: bool,
    pub payload_bytes: i64,
    pub payload_count: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryAgent {
    pub agent_name: String,
    pub payload_bytes: i64,
    pub payload_count: i64,
    pub conversation_count: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemorySummary {
    /// Sum of uncompressed payload sizes from the SQLite index.
    pub total_payload_bytes: i64,
    pub total_payload_count: i64,
    /// Gzipped blob files on disk (matches header badge).
    pub payloads_disk_bytes: i64,
    pub db_bytes: i64,
    pub agents: Vec<MemoryAgent>,
}

/// Tool Mocker rule stored in SQLite.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MockRule {
    pub id: String,
    /// `"tool"` (local) or `"mcp"`.
    pub kind: String,
    pub name: String,
    pub server: Option<String>,
    pub enabled: bool,
    /// JSON object for subset match; null/empty/`{}` = wildcard.
    pub match_args_json: Option<String>,
    /// `fixed` | `error` | `timeout` | `partial` (`delay` migrated to `fixed`)
    pub mode: String,
    pub delay_ms: Option<i64>,
    pub result_json: Option<String>,
    pub error_kind: Option<String>,
    pub error_message: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// Upsert payload from the UI (id optional → generate).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MockRuleUpsert {
    pub id: Option<String>,
    pub kind: String,
    pub name: String,
    pub server: Option<String>,
    pub enabled: Option<bool>,
    pub match_args_json: Option<String>,
    pub mode: String,
    pub delay_ms: Option<i64>,
    pub result_json: Option<String>,
    pub error_kind: Option<String>,
    pub error_message: Option<String>,
}

/// Tool discovered from recent spans for the Tool Mocks picker.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredTool {
    pub kind: String,
    pub name: String,
    pub server: Option<String>,
    pub last_input_json: Option<String>,
    pub last_output_json: Option<String>,
    pub last_seen_ns: i64,
}

fn default_true() -> bool {
    true
}

/// One recorded tool/MCP/LLM I/O entry on a replay tape.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayTapeEntry {
    pub kind: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    pub sequence_index: i64,
    pub output_json: String,
    /// When false (LLM selective stub), resolve advances cursor but returns passthrough.
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
}

/// Result of trying to consume a replay tape entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplayConsume {
    /// No active session, or no matching tape entry for this call.
    Miss,
    /// Return recorded output to the SDK.
    Replay(String),
    /// Cursor advanced (e.g. disabled LLM slot); do not apply mock rules.
    Passthrough,
}

/// Deterministic Replay session (Mode A tools_only / Mode B with_llm).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplaySession {
    pub id: String,
    pub source_trace_id: String,
    pub failure_id: Option<String>,
    pub source_snapshot_id: Option<String>,
    pub source_evidence_digest: Option<String>,
    pub mode: String,
    pub status: String,
    pub result_trace_id: Option<String>,
    pub result_seen_at: Option<String>,
    pub agent_name: Option<String>,
    pub tape: Vec<ReplayTapeEntry>,
    /// Per-tool consumed counts keyed by `kind|name|server`.
    pub cursor: std::collections::HashMap<String, usize>,
    pub consumed: usize,
    pub tape_len: usize,
    /// Count of LLM tape entries with `enabled=true`.
    pub llm_pinned: usize,
    /// Total LLM tape entries.
    pub llm_total: usize,
    pub diff_json: Option<String>,
    pub created_at: String,
    pub started_at: Option<String>,
    pub updated_at: String,
    pub completed_at: Option<String>,
    pub failure_code: Option<String>,
    pub failure_message: Option<String>,
}

fn rusqlite_value_to_json(
    row: &rusqlite::Row<'_>,
    idx: usize,
) -> Result<serde_json::Value, String> {
    use rusqlite::types::ValueRef;
    match row.get_ref(idx).map_err(|e| e.to_string())? {
        ValueRef::Null => Ok(serde_json::Value::Null),
        ValueRef::Integer(i) => Ok(serde_json::json!(i)),
        ValueRef::Real(f) => Ok(serde_json::json!(f)),
        ValueRef::Text(t) => {
            let s = std::str::from_utf8(t).map_err(|e| e.to_string())?;
            Ok(serde_json::Value::String(s.to_string()))
        }
        ValueRef::Blob(b) => Ok(serde_json::Value::String(hex::encode(b))),
    }
}

/// Validate a read-only SELECT for the MCP `query` tool.
pub fn validate_readonly_select(sql: &str) -> Result<(), String> {
    let trimmed = sql.trim().trim_end_matches(';').trim();
    if trimmed.is_empty() {
        return Err("query must not be empty".into());
    }
    if trimmed.len() > 8_000 {
        return Err("query is too long".into());
    }
    if trimmed.contains(';') {
        return Err("query must be a single SELECT (no ';')".into());
    }
    if trimmed.contains("--") || trimmed.contains("/*") || trimmed.contains("*/") {
        return Err("query must not contain SQL comments".into());
    }
    let upper = trimmed.to_uppercase();
    if !upper.starts_with("SELECT") {
        return Err("query must start with SELECT".into());
    }
    const FORBIDDEN: &[&str] = &[
        "DROP ",
        "DELETE ",
        "INSERT ",
        "UPDATE ",
        "ALTER ",
        "ATTACH ",
        "DETACH ",
        "PRAGMA ",
        "CREATE ",
        "REPLACE ",
        "EXEC ",
        "EXECUTE ",
        "VACUUM",
        "REINDEX",
        " INTO ",
        "SQLITE_MASTER",
        "SQLITE_SCHEMA",
    ];
    for token in FORBIDDEN {
        if upper.contains(token) {
            return Err(format!("query must not contain '{token}'"));
        }
    }
    // Must reference at least one allowlisted relation.
    const ALLOWED: &[&str] = &[
        "RECORDS",
        "SPANS",
        "TRACES",
        "ATTRIBUTES",
        "EVENTS",
        "PAYLOADS",
        "PAYLOAD_REFS",
    ];
    let has_allowed = ALLOWED.iter().any(|t| upper.contains(t));
    if !has_allowed {
        return Err(
            "query must reference an allowlisted relation (records, spans, traces, attributes, events, payloads, payload_refs)"
                .into(),
        );
    }
    Ok(())
}

/// Validate a user-supplied SQL WHERE fragment (never a full statement).
pub fn validate_where_clause(clause: &str) -> Result<(), String> {
    let trimmed = clause.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    if trimmed.len() > 4_000 {
        return Err("WHERE clause is too long".into());
    }
    if trimmed.contains(';') {
        return Err("WHERE clause must not contain ';'".into());
    }
    if trimmed.contains("--") || trimmed.contains("/*") || trimmed.contains("*/") {
        return Err("WHERE clause must not contain SQL comments".into());
    }
    let upper = trimmed.to_uppercase();
    const FORBIDDEN: &[&str] = &[
        "DROP ",
        "DELETE ",
        "INSERT ",
        "UPDATE ",
        "ALTER ",
        "ATTACH ",
        "DETACH ",
        "PRAGMA ",
        "CREATE ",
        "REPLACE ",
        "EXEC ",
        "EXECUTE ",
        "VACUUM",
        "REINDEX",
        "INTO ",
        "UNION ",
        "INTERSECT ",
        "EXCEPT ",
    ];
    for token in FORBIDDEN {
        if upper.contains(token) {
            return Err(format!("WHERE clause must not contain '{token}'"));
        }
    }
    Ok(())
}

impl Db {
    pub fn open(path: &Path) -> Result<Self, rusqlite::Error> {
        let metadata = std::fs::metadata(path).ok();
        let existing_database = metadata.as_ref().is_some_and(std::fs::Metadata::is_file);
        if metadata
            .as_ref()
            .is_some_and(|metadata| metadata.is_file() && metadata.len() == 0)
        {
            return Err(rusqlite::Error::InvalidQuery);
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|_| rusqlite::Error::InvalidPath(parent.to_path_buf()))?;
        }
        if existing_database {
            // Validate through a read-only handle before any connection pragma
            // can change the authoritative source file or its sidecars.
            verify_database_file(path)?;
        }
        let conn = Connection::open(path)?;
        configure_file_connection(&conn)?;
        if existing_database {
            let version = current_schema_version(&conn)?;
            if version == 0 || version > LATEST_SCHEMA_VERSION {
                return Err(rusqlite::Error::InvalidQuery);
            }
            if version < LATEST_SCHEMA_VERSION {
                let backup = path
                    .parent()
                    .ok_or_else(|| rusqlite::Error::InvalidPath(path.to_path_buf()))?
                    .join("recovery")
                    .join(format!("debrix-pre-migration-v{version}.db"));
                backup_connection_to_file(&conn, &backup)?;
            }
        }
        let db = Self::from_connection(conn)?;
        db.migrate()?;
        db.verify_integrity()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self, rusqlite::Error> {
        let conn = Connection::open_in_memory()?;
        configure_common_connection(&conn)?;
        let db = Self::from_connection(conn)?;
        db.migrate()?;
        db.verify_integrity()?;
        Ok(db)
    }

    fn from_connection(conn: Connection) -> Result<Self, rusqlite::Error> {
        let aggregate_delete_authorized = Arc::new(AtomicBool::new(false));
        let function_flag = aggregate_delete_authorized.clone();
        conn.create_scalar_function(
            "debrix_failure_aggregate_delete_authorized",
            0,
            FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_INNOCUOUS,
            move |_| {
                Ok(if function_flag.load(Ordering::SeqCst) {
                    1i64
                } else {
                    0i64
                })
            },
        )?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            aggregate_delete_authorized,
            telemetry_identity: Arc::new(RwLock::new(None)),
        })
    }

    pub fn configure_telemetry_identity(
        &self,
        identity: crate::telemetry_identity::TelemetryIdentityState,
    ) {
        *self
            .telemetry_identity
            .write()
            .expect("telemetry identity lock poisoned") = Some(identity);
    }

    pub(crate) fn telemetry_identity(&self) -> crate::telemetry_identity::TelemetryIdentity {
        self.telemetry_identity
            .read()
            .expect("telemetry identity lock poisoned")
            .as_ref()
            .map(crate::telemetry_identity::TelemetryIdentityState::snapshot)
            .unwrap_or(crate::telemetry_identity::TelemetryIdentity {
                account_id: None,
                installation_id: None,
                email: None,
            })
    }

    pub(super) fn authorize_aggregate_delete(&self) -> AggregateDeleteAuthorization<'_> {
        self.aggregate_delete_authorized
            .store(true, Ordering::SeqCst);
        AggregateDeleteAuthorization {
            flag: &self.aggregate_delete_authorized,
        }
    }

    pub fn verify_integrity(&self) -> Result<(), rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        verify_connection(&conn)
    }

    pub fn create_verified_backup(&self, destination: &Path) -> Result<(), String> {
        let parent = destination
            .parent()
            .ok_or_else(|| "Recovery backup destination has no parent.".to_string())?;
        std::fs::create_dir_all(parent)
            .map_err(|_| "Recovery backup directory could not be created.".to_string())?;
        let temporary = destination.with_extension("db.tmp");
        if temporary.exists() {
            std::fs::remove_file(&temporary)
                .map_err(|_| "An interrupted recovery backup could not be cleared.".to_string())?;
        }

        {
            let source = self.conn.lock().expect("db lock");
            let mut target = Connection::open(&temporary)
                .map_err(|_| "Recovery backup could not be created.".to_string())?;
            let backup = Backup::new(&source, &mut target)
                .map_err(|_| "Recovery backup could not be initialized.".to_string())?;
            backup
                .run_to_completion(128, Duration::from_millis(5), None)
                .map_err(|_| "Recovery backup could not be completed.".to_string())?;
        }
        verify_database_file(&temporary)
            .map_err(|_| "Recovery backup did not pass integrity checks.".to_string())?;

        let previous = destination.with_extension("previous.db");
        if previous.exists() {
            std::fs::remove_file(&previous).map_err(|_| {
                "The previous recovery generation could not be rotated.".to_string()
            })?;
        }
        if destination.exists() {
            std::fs::rename(destination, &previous)
                .map_err(|_| "The current recovery generation could not be rotated.".to_string())?;
        }
        if let Err(error) = std::fs::rename(&temporary, destination) {
            if previous.exists() && !destination.exists() {
                let _ = std::fs::rename(&previous, destination);
            }
            return Err(format!(
                "The verified recovery generation could not be promoted: {error}"
            ));
        }
        Ok(())
    }

    fn migrate(&self) -> Result<(), rusqlite::Error> {
        let mut conn = self.conn.lock().expect("db lock");
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        conn.execute_batch(MIGRATION_V1)?;
        let applied_v1: Option<i64> = conn
            .query_row(
                "SELECT version FROM schema_migrations WHERE version = 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if applied_v1.is_none() {
            conn.execute("INSERT INTO schema_migrations (version) VALUES (1)", [])?;
        }
        conn.execute_batch(MIGRATION_V2)?;
        let applied_v2: Option<i64> = conn
            .query_row(
                "SELECT version FROM schema_migrations WHERE version = 2",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if applied_v2.is_none() {
            conn.execute("INSERT INTO schema_migrations (version) VALUES (2)", [])?;
        }
        let applied_v3: Option<i64> = conn
            .query_row(
                "SELECT version FROM schema_migrations WHERE version = 3",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if applied_v3.is_none() {
            conn.execute_batch(MIGRATION_V3)?;
            conn.execute("INSERT INTO schema_migrations (version) VALUES (3)", [])?;
        }
        let applied_v4: Option<i64> = conn
            .query_row(
                "SELECT version FROM schema_migrations WHERE version = 4",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if applied_v4.is_none() {
            conn.execute_batch(MIGRATION_V4)?;
            conn.execute("INSERT INTO schema_migrations (version) VALUES (4)", [])?;
        }
        let applied_v5: Option<i64> = conn
            .query_row(
                "SELECT version FROM schema_migrations WHERE version = 5",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if applied_v5.is_none() {
            conn.execute_batch(MIGRATION_V5)?;
            conn.execute("INSERT INTO schema_migrations (version) VALUES (5)", [])?;
        }
        let applied_v6: Option<i64> = conn
            .query_row(
                "SELECT version FROM schema_migrations WHERE version = 6",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if applied_v6.is_none() {
            conn.execute_batch(MIGRATION_V6)?;
            conn.execute("INSERT INTO schema_migrations (version) VALUES (6)", [])?;
        }
        let applied_v7: Option<i64> = conn
            .query_row(
                "SELECT version FROM schema_migrations WHERE version = 7",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if applied_v7.is_none() {
            conn.execute_batch(MIGRATION_V7)?;
            conn.execute("INSERT INTO schema_migrations (version) VALUES (7)", [])?;
        }
        let applied_v8: Option<i64> = conn
            .query_row(
                "SELECT version FROM schema_migrations WHERE version = 8",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if applied_v8.is_none() {
            let tx = conn.transaction()?;
            tx.execute_batch(failures::MIGRATION_V8)?;
            tx.execute("INSERT INTO schema_migrations (version) VALUES (8)", [])?;
            tx.commit()?;
        }
        let applied_v9: Option<i64> = conn
            .query_row(
                "SELECT version FROM schema_migrations WHERE version = 9",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if applied_v9.is_none() {
            let tx = conn.transaction()?;
            tx.execute_batch(reproductions::MIGRATION_V9)?;
            tx.execute("INSERT INTO schema_migrations (version) VALUES (9)", [])?;
            tx.commit()?;
        }
        let applied_v10: Option<i64> = conn
            .query_row(
                "SELECT version FROM schema_migrations WHERE version = 10",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if applied_v10.is_none() {
            let tx = conn.transaction()?;
            tx.execute_batch(branches::MIGRATION_V10)?;
            tx.execute("INSERT INTO schema_migrations (version) VALUES (10)", [])?;
            tx.commit()?;
        }
        let applied_v11: Option<i64> = conn
            .query_row(
                "SELECT version FROM schema_migrations WHERE version = 11",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if applied_v11.is_none() {
            conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
            let migration = (|| -> Result<(), rusqlite::Error> {
                let tx = conn.transaction()?;
                tx.execute_batch(verification::MIGRATION_V11)?;
                tx.execute("INSERT INTO schema_migrations (version) VALUES (11)", [])?;
                let violation: Option<(String, i64, String)> = tx
                    .query_row(
                        "SELECT \"table\", rowid, parent FROM pragma_foreign_key_check LIMIT 1",
                        [],
                        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                    )
                    .optional()?;
                if let Some((table, rowid, parent)) = violation {
                    return Err(rusqlite::Error::InvalidParameterName(format!(
                        "v11 foreign key violation in {table} row {rowid} -> {parent}"
                    )));
                }
                tx.commit()
            })();
            let restore_foreign_keys = conn.execute_batch("PRAGMA foreign_keys = ON;");
            migration?;
            restore_foreign_keys?;
        }
        let applied_v12: Option<i64> = conn
            .query_row(
                "SELECT version FROM schema_migrations WHERE version = 12",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if applied_v12.is_none() {
            let tx = conn.transaction()?;
            tx.execute_batch(verification::MIGRATION_V12)?;
            tx.execute("INSERT INTO schema_migrations (version) VALUES (12)", [])?;
            tx.commit()?;
        }
        let applied_v13: Option<i64> = conn
            .query_row(
                "SELECT version FROM schema_migrations WHERE version = 13",
                [],
                |row| row.get(0),
            )
            .optional()?;
        let has_branch_prefix_cursor: bool = conn.query_row(
            r#"
            SELECT EXISTS(
              SELECT 1
              FROM pragma_table_info('branch_attempts')
              WHERE name = 'prefix_cursor'
            )
            "#,
            [],
            |row| row.get(0),
        )?;
        if applied_v13.is_none() || !has_branch_prefix_cursor {
            let tx = conn.transaction()?;
            if !has_branch_prefix_cursor {
                tx.execute_batch(MIGRATION_V13_BRANCH_ATTEMPT_PREFIX_CURSOR)?;
            }
            tx.execute(
                "INSERT OR IGNORE INTO schema_migrations (version) VALUES (13)",
                [],
            )?;
            tx.commit()?;
        }
        let applied_v14: Option<i64> = conn
            .query_row(
                "SELECT version FROM schema_migrations WHERE version = 14",
                [],
                |row| row.get(0),
            )
            .optional()?;
        let branch_claims_support_consumed: bool = conn.query_row(
            r#"
            SELECT COALESCE(
              (
                SELECT instr(sql, '''consumed''') > 0
                FROM sqlite_master
                WHERE type = 'table' AND name = 'branch_control_claims'
              ),
              0
            )
            "#,
            [],
            |row| row.get(0),
        )?;
        if applied_v14.is_none() || !branch_claims_support_consumed {
            let tx = conn.transaction()?;
            if !branch_claims_support_consumed {
                tx.execute_batch(MIGRATION_V14_BRANCH_CLAIM_CONSUMED_STATUS)?;
            }
            tx.execute(
                "INSERT OR IGNORE INTO schema_migrations (version) VALUES (14)",
                [],
            )?;
            tx.commit()?;
        }
        let applied_v15: Option<i64> = conn
            .query_row(
                "SELECT version FROM schema_migrations WHERE version = 15",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if applied_v15.is_none() {
            let tx = conn.transaction()?;
            tx.execute_batch(branches::MIGRATION_V15)?;
            tx.execute("INSERT INTO schema_migrations (version) VALUES (15)", [])?;
            tx.commit()?;
        }
        let applied_v16: Option<i64> = conn
            .query_row(
                "SELECT version FROM schema_migrations WHERE version = 16",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if applied_v16.is_none() {
            let tx = conn.transaction()?;
            tx.execute_batch(branches::MIGRATION_V16)?;
            tx.execute("INSERT INTO schema_migrations (version) VALUES (16)", [])?;
            tx.commit()?;
        }
        let applied_v17: Option<i64> = conn
            .query_row(
                "SELECT version FROM schema_migrations WHERE version = 17",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if applied_v17.is_none() {
            let tx = conn.transaction()?;
            tx.execute_batch(audit::MIGRATION_V17)?;
            tx.execute("INSERT INTO schema_migrations (version) VALUES (17)", [])?;
            tx.commit()?;
        }
        let applied_v18: Option<i64> = conn
            .query_row(
                "SELECT version FROM schema_migrations WHERE version = 18",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if applied_v18.is_none() {
            let tx = conn.transaction()?;
            tx.execute_batch(analytics::MIGRATION_V18)?;
            tx.execute("INSERT INTO schema_migrations (version) VALUES (18)", [])?;
            tx.commit()?;
        }
        conn.execute_batch(RECORDS_VIEW)?;
        println!("[debrix/db] migrations ok (v1–v18 + records view)");
        Ok(())
    }

    /// Insert all spans from an OTLP export request. Returns number of spans written.
    pub fn ingest_export(
        &self,
        request: &ExportTraceServiceRequest,
    ) -> Result<u64, rusqlite::Error> {
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn.transaction()?;
        let mut written = 0u64;
        let mut new_trace_ids = HashSet::new();
        let mut new_span_ids = Vec::new();

        for resource_spans in &request.resource_spans {
            let service_name = resource_attr_string(&resource_spans.resource, "service.name");

            for scope_spans in &resource_spans.scope_spans {
                for span in &scope_spans.spans {
                    let trace_id = bytes_to_hex(&span.trace_id);
                    let span_id = bytes_to_hex(&span.span_id);
                    if trace_id.is_empty() || span_id.is_empty() {
                        continue;
                    }
                    let trace_exists: bool = tx.query_row(
                        "SELECT EXISTS(SELECT 1 FROM traces WHERE trace_id = ?1)",
                        params![trace_id],
                        |row| row.get(0),
                    )?;
                    if !trace_exists {
                        new_trace_ids.insert(trace_id.clone());
                    }
                    let span_exists: bool = tx.query_row(
                        "SELECT EXISTS(SELECT 1 FROM spans WHERE span_id = ?1)",
                        params![span_id],
                        |row| row.get(0),
                    )?;
                    if !span_exists {
                        new_span_ids.push(span_id.clone());
                    }

                    let parent_span_id = if span.parent_span_id.is_empty() {
                        None
                    } else {
                        Some(bytes_to_hex(&span.parent_span_id))
                    };

                    let debrix_kind = kv_string(&span.attributes, semconv::attr::SPAN_KIND);
                    let (status_code, status_message) = match &span.status {
                        Some(status) => (status.code, Some(status.message.clone())),
                        None => (0, None),
                    };

                    // Upsert trace row
                    tx.execute(
                        r#"
                        INSERT INTO traces (trace_id, service_name, started_at_ns, ended_at_ns, span_count)
                        VALUES (?1, ?2, ?3, ?4, ?5)
                        ON CONFLICT(trace_id) DO UPDATE SET
                          service_name = COALESCE(excluded.service_name, traces.service_name),
                          started_at_ns = CASE
                            WHEN traces.started_at_ns IS NULL OR excluded.started_at_ns < traces.started_at_ns
                            THEN excluded.started_at_ns ELSE traces.started_at_ns END,
                          ended_at_ns = CASE
                            WHEN traces.ended_at_ns IS NULL OR excluded.ended_at_ns > traces.ended_at_ns
                            THEN excluded.ended_at_ns ELSE traces.ended_at_ns END,
                          span_count = traces.span_count + excluded.span_count
                        "#,
                        params![
                            trace_id,
                            service_name,
                            span.start_time_unix_nano as i64,
                            span.end_time_unix_nano as i64,
                            if span_exists { 0 } else { 1 },
                        ],
                    )?;

                    tx.execute(
                        r#"
                        INSERT INTO spans (
                          span_id, trace_id, parent_span_id, name, kind, debrix_kind,
                          status_code, status_message, start_time_unix_nano, end_time_unix_nano,
                          service_name
                        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                        ON CONFLICT(span_id) DO UPDATE SET
                          name = excluded.name,
                          debrix_kind = excluded.debrix_kind,
                          status_code = excluded.status_code,
                          status_message = excluded.status_message,
                          end_time_unix_nano = excluded.end_time_unix_nano
                        "#,
                        params![
                            span_id,
                            trace_id,
                            parent_span_id,
                            span.name,
                            span.kind,
                            debrix_kind,
                            status_code,
                            status_message,
                            span.start_time_unix_nano as i64,
                            span.end_time_unix_nano as i64,
                            service_name,
                        ],
                    )?;

                    tx.execute(
                        r#"
                        UPDATE replay_sessions
                        SET result_seen_at = COALESCE(
                          result_seen_at,
                          strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
                        )
                        WHERE result_trace_id = ?1
                        "#,
                        params![trace_id],
                    )?;

                    // Replace attributes / events for this span (idempotent re-export)
                    tx.execute(
                        "DELETE FROM attributes WHERE span_id = ?1",
                        params![span_id],
                    )?;
                    tx.execute("DELETE FROM events WHERE span_id = ?1", params![span_id])?;

                    for attr in &span.attributes {
                        tx.execute(
                            "INSERT INTO attributes (span_id, key, value) VALUES (?1, ?2, ?3)",
                            params![span_id, attr.key, any_value_to_string(&attr.value)],
                        )?;
                    }

                    for event in &span.events {
                        let attrs_json = serde_json::to_string(
                            &event
                                .attributes
                                .iter()
                                .map(|kv| {
                                    serde_json::json!({
                                        "key": kv.key,
                                        "value": any_value_to_string(&kv.value),
                                    })
                                })
                                .collect::<Vec<_>>(),
                        )
                        .unwrap_or_else(|_| "[]".into());
                        tx.execute(
                            r#"
                            INSERT INTO events (span_id, name, time_unix_nano, attributes_json)
                            VALUES (?1, ?2, ?3, ?4)
                            "#,
                            params![span_id, event.name, event.time_unix_nano as i64, attrs_json,],
                        )?;
                    }

                    written += 1;
                }
            }
        }

        if !new_trace_ids.is_empty() || !new_span_ids.is_empty() {
            new_span_ids.sort();
            let mut digest = Sha256::new();
            digest.update(b"otlp-ingest-v1\0");
            for span_id in &new_span_ids {
                digest.update(span_id.as_bytes());
                digest.update(b"\0");
            }
            let mut event = analytics::AnalyticsEvent::new(
                analytics::AnalyticsEventName::TracesRecorded,
                hex::encode(digest.finalize()),
            );
            event.trace_count = Some(new_trace_ids.len() as u64);
            event.span_count = Some(new_span_ids.len() as u64);
            event.actor_channel = Some("system");
            let _ = self.enqueue_analytics_tx(&tx, &event)?;
        }
        tx.commit()?;
        Ok(written)
    }

    pub fn list_recent_spans(&self, limit: i64) -> Result<Vec<SpanRow>, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare(
            r#"
            SELECT s.span_id, s.trace_id, s.parent_span_id, s.name, s.debrix_kind, s.status_code,
                   s.status_message, s.start_time_unix_nano, s.end_time_unix_nano, s.service_name,
                   (
                     SELECT lower(a.value) FROM attributes a
                     WHERE a.span_id = s.span_id
                       AND a.key = 'debrix.stub'
                       AND lower(a.value) IN ('mock', 'replay')
                     LIMIT 1
                   ) AS stub
            FROM spans s
            ORDER BY s.start_time_unix_nano DESC
            LIMIT ?1
            "#,
        )?;
        let rows = stmt.query_map(params![limit], map_span_row)?;
        rows.collect()
    }

    /// Recent traces with optional filters (failed-only, agent name, time range).
    pub fn list_traces(
        &self,
        limit: i64,
        filter: TraceListFilter,
    ) -> Result<Vec<TraceRow>, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");

        let agent_pattern = filter
            .agent_name
            .as_ref()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(|s| format!("%{s}%"));
        let failed_flag: i64 = if filter.failed_only { 1 } else { 0 };

        let mut stmt = conn.prepare(
            r#"
            SELECT
              t.trace_id,
              t.service_name,
              (
                SELECT a.value
                FROM spans s
                JOIN attributes a ON a.span_id = s.span_id
                WHERE s.trace_id = t.trace_id AND a.key = ?1
                LIMIT 1
              ) AS agent_name,
              t.started_at_ns,
              t.ended_at_ns,
              CASE
                WHEN t.started_at_ns IS NOT NULL AND t.ended_at_ns IS NOT NULL
                THEN t.ended_at_ns - t.started_at_ns
                ELSE NULL
              END AS duration_ns,
              t.span_count,
              (
                t.manual_failed = 1 OR EXISTS (
                  SELECT 1 FROM spans s
                  WHERE s.trace_id = t.trace_id AND s.status_code = ?2
                )
              ) AS has_error,
              t.manual_failed
            FROM traces t
            WHERE
              (?3 = 0 OR t.manual_failed = 1 OR EXISTS (
                SELECT 1 FROM spans s
                WHERE s.trace_id = t.trace_id AND s.status_code = ?2
              ))
              AND (?4 IS NULL OR EXISTS (
                SELECT 1 FROM spans s
                JOIN attributes a ON a.span_id = s.span_id
                WHERE s.trace_id = t.trace_id
                  AND a.key = ?1
                  AND a.value LIKE ?4
              ))
              AND (?5 IS NULL OR t.started_at_ns >= ?5)
              AND (?6 IS NULL OR t.started_at_ns <= ?6)
            ORDER BY t.started_at_ns DESC
            LIMIT ?7
            "#,
        )?;

        let rows = stmt.query_map(
            params![
                semconv::attr::AGENT_NAME,
                STATUS_ERROR,
                failed_flag,
                agent_pattern,
                filter.from_ns,
                filter.to_ns,
                limit,
            ],
            |row| {
                Ok(TraceRow {
                    trace_id: row.get(0)?,
                    service_name: row.get(1)?,
                    agent_name: row.get(2)?,
                    started_at_ns: row.get(3)?,
                    ended_at_ns: row.get(4)?,
                    duration_ns: row.get(5)?,
                    span_count: row.get(6)?,
                    has_error: row.get::<_, i64>(7)? != 0,
                    manual_failed: row.get::<_, i64>(8)? != 0,
                })
            },
        )?;
        rows.collect()
    }

    pub fn set_manual_failed(&self, trace_id: &str, failed: bool) -> Result<bool, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        let n = conn.execute(
            "UPDATE traces SET manual_failed = ?1 WHERE trace_id = ?2",
            params![if failed { 1i64 } else { 0i64 }, trace_id],
        )?;
        Ok(n > 0)
    }

    pub fn find_spans(
        &self,
        limit: i64,
        filter: FindSpansFilter,
    ) -> Result<Vec<FoundSpanRow>, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        let name_pat = filter
            .span_name
            .as_ref()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(|s| format!("%{s}%"));
        let agent_pat = filter
            .agent_name
            .as_ref()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(|s| format!("%{s}%"));
        let kind = filter
            .debrix_kind
            .as_ref()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());
        let tid = filter
            .trace_id
            .as_ref()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());
        let err_flag: Option<i64> = filter.has_error.map(|b| if b { 1 } else { 0 });

        let mut stmt = conn.prepare(
            r#"
            SELECT
              r.span_id,
              r.trace_id,
              s.parent_span_id,
              r.name,
              r.debrix_kind,
              r.agent_name,
              r.status_code,
              s.status_message,
              r.start_time_unix_nano,
              r.duration_ns,
              r.has_error,
              r.service_name
            FROM records r
            JOIN spans s ON s.span_id = r.span_id
            WHERE
              (?1 IS NULL OR r.name LIKE ?1)
              AND (?2 IS NULL OR r.agent_name LIKE ?2)
              AND (?3 IS NULL OR r.debrix_kind = ?3)
              AND (?4 IS NULL OR r.trace_id = ?4)
              AND (?5 IS NULL OR r.has_error = ?5)
              AND (?6 IS NULL OR r.start_time_unix_nano >= ?6)
              AND (?7 IS NULL OR r.start_time_unix_nano <= ?7)
            ORDER BY r.start_time_unix_nano DESC
            LIMIT ?8
            "#,
        )?;
        let rows = stmt.query_map(
            params![
                name_pat,
                agent_pat,
                kind,
                tid,
                err_flag,
                filter.from_ns,
                filter.to_ns,
                limit,
            ],
            |row| {
                Ok(FoundSpanRow {
                    span_id: row.get(0)?,
                    trace_id: row.get(1)?,
                    parent_span_id: row.get(2)?,
                    name: row.get(3)?,
                    debrix_kind: row.get(4)?,
                    agent_name: row.get(5)?,
                    status_code: row.get(6)?,
                    status_message: row.get(7)?,
                    start_time_unix_nano: row.get(8)?,
                    duration_ns: row.get(9)?,
                    has_error: row.get::<_, i64>(10)? != 0,
                    service_name: row.get(11)?,
                })
            },
        )?;
        rows.collect()
    }

    pub fn list_spans_for_trace(&self, trace_id: &str) -> Result<Vec<SpanRow>, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare(
            r#"
            SELECT s.span_id, s.trace_id, s.parent_span_id, s.name, s.debrix_kind, s.status_code,
                   s.status_message, s.start_time_unix_nano, s.end_time_unix_nano, s.service_name,
                   (
                     SELECT lower(a.value) FROM attributes a
                     WHERE a.span_id = s.span_id
                       AND a.key = 'debrix.stub'
                       AND lower(a.value) IN ('mock', 'replay')
                     LIMIT 1
                   ) AS stub
            FROM spans s
            WHERE s.trace_id = ?1
            ORDER BY s.start_time_unix_nano ASC
            "#,
        )?;
        let rows = stmt.query_map(params![trace_id], map_span_row)?;
        rows.collect()
    }

    pub fn get_span_detail(&self, span_id: &str) -> Result<Option<SpanDetail>, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        let span = conn
            .query_row(
                r#"
                SELECT s.span_id, s.trace_id, s.parent_span_id, s.name, s.debrix_kind, s.status_code,
                       s.status_message, s.start_time_unix_nano, s.end_time_unix_nano, s.service_name,
                       (
                         SELECT lower(a.value) FROM attributes a
                         WHERE a.span_id = s.span_id
                           AND a.key = 'debrix.stub'
                           AND lower(a.value) IN ('mock', 'replay')
                         LIMIT 1
                       ) AS stub
                FROM spans s
                WHERE s.span_id = ?1
                "#,
                params![span_id],
                map_span_row,
            )
            .optional()?;

        let Some(span) = span else {
            return Ok(None);
        };

        let mut attr_stmt =
            conn.prepare("SELECT key, value FROM attributes WHERE span_id = ?1 ORDER BY id ASC")?;
        let attributes = attr_stmt
            .query_map(params![span_id], |row| {
                Ok(AttributeRow {
                    key: row.get(0)?,
                    value: row.get(1)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let mut event_stmt = conn.prepare(
            r#"
            SELECT name, time_unix_nano, attributes_json
            FROM events
            WHERE span_id = ?1
            ORDER BY time_unix_nano ASC, id ASC
            "#,
        )?;
        let events = event_stmt
            .query_map(params![span_id], |row| {
                Ok(SpanEventRow {
                    name: row.get(0)?,
                    time_unix_nano: row.get(1)?,
                    attributes_json: row.get(2)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(Some(SpanDetail {
            span,
            attributes,
            events,
        }))
    }

    pub fn span_count(&self) -> Result<i64, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        conn.query_row("SELECT COUNT(*) FROM spans", [], |row| row.get(0))
    }

    /// Distinct traces whose spans match a user WHERE clause on `records`.
    pub fn query_records_where(
        &self,
        where_clause: &str,
        limit: i64,
        from_ns: Option<i64>,
        to_ns: Option<i64>,
    ) -> Result<Vec<TraceRow>, String> {
        validate_where_clause(where_clause)?;
        let trimmed = where_clause.trim();
        let user_pred = if trimmed.is_empty() {
            "1=1".to_string()
        } else {
            format!("({trimmed})")
        };

        // Time bounds are i64 literals from our UI — safe to inline.
        let mut time_parts: Vec<String> = Vec::new();
        if let Some(from) = from_ns {
            time_parts.push(format!("r.start_time_unix_nano >= {from}"));
        }
        if let Some(to) = to_ns {
            time_parts.push(format!("r.start_time_unix_nano <= {to}"));
        }
        let time_pred = if time_parts.is_empty() {
            "1=1".to_string()
        } else {
            time_parts.join(" AND ")
        };

        // Agent attribute key is a trusted constant — inline so LIMIT is the only bind.
        let agent_key = semconv::attr::AGENT_NAME.replace('\'', "''");
        let sql = format!(
            r#"
            SELECT
              t.trace_id,
              t.service_name,
              (
                SELECT a.value
                FROM spans s
                JOIN attributes a ON a.span_id = s.span_id
                WHERE s.trace_id = t.trace_id AND a.key = '{agent_key}'
                LIMIT 1
              ) AS agent_name,
              t.started_at_ns,
              t.ended_at_ns,
              CASE
                WHEN t.started_at_ns IS NOT NULL AND t.ended_at_ns IS NOT NULL
                THEN t.ended_at_ns - t.started_at_ns
                ELSE NULL
              END AS duration_ns,
              t.span_count,
              (
                t.manual_failed = 1 OR EXISTS (
                  SELECT 1 FROM spans s
                  WHERE s.trace_id = t.trace_id AND s.status_code = {status_error}
                )
              ) AS has_error,
              t.manual_failed
            FROM traces t
            WHERE t.trace_id IN (
              SELECT DISTINCT r.trace_id
              FROM records r
              WHERE {user_pred}
                AND ({time_pred})
            )
            ORDER BY t.started_at_ns DESC
            LIMIT ?1
            "#,
            agent_key = agent_key,
            status_error = STATUS_ERROR,
            user_pred = user_pred,
            time_pred = time_pred,
        );

        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![limit], |row| {
                Ok(TraceRow {
                    trace_id: row.get(0)?,
                    service_name: row.get(1)?,
                    agent_name: row.get(2)?,
                    started_at_ns: row.get(3)?,
                    ended_at_ns: row.get(4)?,
                    duration_ns: row.get(5)?,
                    span_count: row.get(6)?,
                    has_error: row.get::<_, i64>(7)? != 0,
                    manual_failed: row.get::<_, i64>(8)? != 0,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    /// Read-only SQL SELECT against allowlisted relations. Returns JSON row objects.
    pub fn query_readonly_sql(
        &self,
        sql: &str,
        from_ns: Option<i64>,
        to_ns: Option<i64>,
        limit: i64,
    ) -> Result<Vec<serde_json::Value>, String> {
        validate_readonly_select(sql)?;
        let trimmed = sql.trim().trim_end_matches(';').trim();
        let limit = limit.clamp(1, 500);
        let upper = trimmed.to_uppercase();
        let uses_records = upper.contains(" RECORDS") || upper.contains("RECORDS ");

        let mut effective = trimmed.to_string();
        if uses_records && (from_ns.is_some() || to_ns.is_some()) {
            let mut parts = Vec::new();
            if let Some(from) = from_ns {
                parts.push(format!("start_time_unix_nano >= {from}"));
            }
            if let Some(to) = to_ns {
                parts.push(format!("start_time_unix_nano <= {to}"));
            }
            let time_pred = parts.join(" AND ");
            // Insert before ORDER BY / LIMIT / GROUP BY / HAVING when present.
            let cut = [
                " ORDER BY ",
                " GROUP BY ",
                " HAVING ",
                " LIMIT ",
                " OFFSET ",
            ]
            .iter()
            .filter_map(|kw| upper.find(kw).map(|i| (i, *kw)))
            .min_by_key(|(i, _)| *i);
            let (head, tail) = if let Some((idx, _)) = cut {
                (&trimmed[..idx], &trimmed[idx..])
            } else {
                (trimmed, "")
            };
            let head_upper = head.to_uppercase();
            effective = if head_upper.contains(" WHERE ") {
                format!("{head} AND ({time_pred}){tail}")
            } else {
                format!("{head} WHERE ({time_pred}){tail}")
            };
        }

        let wrapped = format!("SELECT * FROM ({effective}) AS _debrix_q LIMIT {limit}");

        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare(&wrapped).map_err(|e| e.to_string())?;
        let col_count = stmt.column_count();
        let col_names: Vec<String> = (0..col_count)
            .map(|i| stmt.column_name(i).unwrap_or("?").to_string())
            .collect();

        let mut rows = stmt.query([]).map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            let mut obj = serde_json::Map::new();
            for (i, name) in col_names.iter().enumerate() {
                let val = rusqlite_value_to_json(row, i)?;
                obj.insert(name.clone(), val);
            }
            out.push(serde_json::Value::Object(obj));
        }
        Ok(out)
    }

    /// Histogram buckets of span starts over `[from_ns, to_ns]` (or data range).
    pub fn timeline_buckets(
        &self,
        from_ns: Option<i64>,
        to_ns: Option<i64>,
        bucket_count: i64,
    ) -> Result<Vec<TimelineBucket>, rusqlite::Error> {
        let bucket_count = bucket_count.clamp(1, 120);
        let conn = self.conn.lock().expect("db lock");

        let (data_min, data_max): (Option<i64>, Option<i64>) = conn.query_row(
            "SELECT MIN(start_time_unix_nano), MAX(start_time_unix_nano) FROM spans",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;

        let (Some(min_start), Some(max_start)) = (data_min, data_max) else {
            return Ok(vec![]);
        };

        let range_start = from_ns.unwrap_or(min_start);
        // Exclusive end for half-open buckets: bump past max start when unbounded
        // so the latest span is not dropped by `start < end`.
        let range_end = to_ns.unwrap_or_else(|| max_start.saturating_add(1).max(min_start + 1));
        let range_end = range_end.max(range_start + 1);
        let width = (range_end - range_start) / bucket_count;
        let width = width.max(1);

        let mut buckets = Vec::with_capacity(bucket_count as usize);
        for i in 0..bucket_count {
            let start = range_start + i * width;
            let end = if i == bucket_count - 1 {
                range_end
            } else {
                start + width
            };
            let (count, error_count): (i64, i64) = conn.query_row(
                r#"
                SELECT
                  COUNT(*),
                  COALESCE(SUM(CASE WHEN status_code = ?1 THEN 1 ELSE 0 END), 0)
                FROM spans
                WHERE start_time_unix_nano >= ?2 AND start_time_unix_nano < ?3
                "#,
                params![STATUS_ERROR, start, end],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            buckets.push(TimelineBucket {
                start_ns: start,
                end_ns: end,
                count,
                error_count,
            });
        }
        Ok(buckets)
    }

    pub fn upsert_payload(&self, payload: PayloadUpsert<'_>) -> Result<(), rusqlite::Error> {
        let PayloadUpsert {
            sha256,
            path,
            bytes,
            kind,
            service_name,
            agent_name,
            trace_id,
        } = payload;
        let conn = self.conn.lock().expect("db lock");
        // Blob index (content-addressed). Do not let a later identical upload
        // erase earlier trace linkage — that lives in payload_refs.
        conn.execute(
            r#"
            INSERT INTO payloads (sha256, path, bytes, original_bytes, kind, service_name, agent_name, trace_id, truncated)
            VALUES (?1, ?2, ?3, ?3, ?4, ?5, ?6, ?7, 0)
            ON CONFLICT(sha256) DO UPDATE SET
              path = excluded.path,
              bytes = excluded.bytes,
              kind = COALESCE(excluded.kind, payloads.kind),
              service_name = COALESCE(excluded.service_name, payloads.service_name),
              agent_name = COALESCE(excluded.agent_name, payloads.agent_name),
              trace_id = COALESCE(payloads.trace_id, excluded.trace_id)
            "#,
            params![sha256, path, bytes, kind, service_name, agent_name, trace_id],
        )?;
        if let Some(tid) = trace_id.filter(|t| !t.is_empty()) {
            conn.execute(
                r#"
                INSERT INTO payload_refs (sha256, trace_id, kind, service_name, agent_name, bytes)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                ON CONFLICT(sha256, trace_id) DO UPDATE SET
                  kind = COALESCE(excluded.kind, payload_refs.kind),
                  service_name = COALESCE(excluded.service_name, payload_refs.service_name),
                  agent_name = COALESCE(excluded.agent_name, payload_refs.agent_name),
                  bytes = excluded.bytes
                "#,
                params![sha256, tid, kind, service_name, agent_name, bytes],
            )?;
        }
        Ok(())
    }

    pub fn get_payload_meta(&self, sha256: &str) -> Result<Option<PayloadMeta>, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        conn.query_row(
            r#"
            SELECT sha256, path, bytes, original_bytes, kind, service_name, agent_name, trace_id, truncated
            FROM payloads WHERE sha256 = ?1
            "#,
            params![sha256],
            |row| {
                Ok(PayloadMeta {
                    sha256: row.get(0)?,
                    path: row.get(1)?,
                    bytes: row.get(2)?,
                    original_bytes: row.get(3)?,
                    kind: row.get(4)?,
                    service_name: row.get(5)?,
                    agent_name: row.get(6)?,
                    trace_id: row.get(7)?,
                    truncated: row.get::<_, i64>(8)? != 0,
                })
            },
        )
        .optional()
    }

    pub fn mark_payload_truncated(
        &self,
        sha256: &str,
        new_bytes: i64,
        original_bytes: i64,
        path: &str,
    ) -> Result<(), rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            r#"
            UPDATE payloads
            SET bytes = ?2,
                original_bytes = COALESCE(original_bytes, ?3),
                path = ?4,
                truncated = 1
            WHERE sha256 = ?1
            "#,
            params![sha256, new_bytes, original_bytes, path],
        )?;
        conn.execute(
            "UPDATE payload_refs SET bytes = ?2 WHERE sha256 = ?1",
            params![sha256, new_bytes],
        )?;
        Ok(())
    }

    pub fn replace_payload_sha(
        &self,
        old_sha: &str,
        new_sha: &str,
        path: &str,
        new_bytes: i64,
        original_bytes: i64,
    ) -> Result<bool, rusqlite::Error> {
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn.transaction()?;
        let pinned: i64 = tx.query_row(
            r#"
            SELECT
              (SELECT COUNT(*) FROM failure_evidence_payload_pins WHERE sha256 = ?1) +
              (SELECT COUNT(*) FROM branch_execution_payload_pins WHERE sha256 = ?1)
            "#,
            params![old_sha],
            |row| row.get(0),
        )?;
        // Update span attribute refs pointing at old blob
        let old_ref = format!("sha256:{old_sha}");
        let new_ref = format!("sha256:{new_sha}");
        tx.execute(
            r#"
            UPDATE attributes SET value = ?2
            WHERE key IN ('debrix.messages.blob_ref', 'debrix.response.blob_ref')
              AND value = ?1
            "#,
            params![old_ref, new_ref],
        )?;
        tx.execute(
            r#"
            UPDATE attributes SET value = 'true'
            WHERE key IN ('debrix.messages.truncated', 'debrix.response.truncated')
              AND span_id IN (
                SELECT span_id FROM attributes
                WHERE key IN ('debrix.messages.blob_ref', 'debrix.response.blob_ref')
                  AND value = ?1
              )
            "#,
            params![new_ref],
        )?;
        // Move index row
        let row: Option<PayloadOwnership> = tx
            .query_row(
                "SELECT kind, service_name, agent_name, trace_id FROM payloads WHERE sha256 = ?1",
                params![old_sha],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        if let Some((kind, service_name, agent_name, trace_id)) = row {
            tx.execute(
                r#"
                INSERT INTO payloads (sha256, path, bytes, original_bytes, kind, service_name, agent_name, trace_id, truncated)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 1)
                ON CONFLICT(sha256) DO UPDATE SET
                  bytes = excluded.bytes,
                  original_bytes = excluded.original_bytes,
                  truncated = 1,
                  path = excluded.path
                "#,
                params![
                    new_sha,
                    path,
                    new_bytes,
                    original_bytes,
                    kind,
                    service_name,
                    agent_name,
                    trace_id
                ],
            )?;
        }
        // Move all per-trace refs to the new content hash.
        let mut stmt = tx.prepare(
            "SELECT trace_id, kind, service_name, agent_name FROM payload_refs WHERE sha256 = ?1",
        )?;
        let refs: Vec<PayloadTraceRef> = stmt
            .query_map(params![old_sha], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        drop(stmt);
        tx.execute(
            "DELETE FROM payload_refs WHERE sha256 = ?1",
            params![old_sha],
        )?;
        for (tid, kind, service_name, agent_name) in refs {
            tx.execute(
                r#"
                INSERT INTO payload_refs (sha256, trace_id, kind, service_name, agent_name, bytes)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                ON CONFLICT(sha256, trace_id) DO UPDATE SET
                  bytes = excluded.bytes,
                  kind = COALESCE(excluded.kind, payload_refs.kind),
                  service_name = COALESCE(excluded.service_name, payload_refs.service_name),
                  agent_name = COALESCE(excluded.agent_name, payload_refs.agent_name)
                "#,
                params![new_sha, tid, kind, service_name, agent_name, new_bytes],
            )?;
        }
        if pinned == 0 {
            tx.execute("DELETE FROM payloads WHERE sha256 = ?1", params![old_sha])?;
        } else {
            tx.execute(
                "UPDATE payloads SET trace_id = NULL WHERE sha256 = ?1",
                params![old_sha],
            )?;
        }
        tx.commit()?;
        Ok(pinned == 0)
    }

    pub fn list_payload_shas_for_trace(
        &self,
        trace_id: &str,
    ) -> Result<Vec<String>, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt =
            conn.prepare("SELECT DISTINCT sha256 FROM payload_refs WHERE trace_id = ?1")?;
        let rows = stmt.query_map(params![trace_id], |row| row.get(0))?;
        rows.collect()
    }

    /// Resolve Memory grouping key: prefer payload agent_name, else span attribute, else service.
    /// `p` is expected to be an alias for `payload_refs` (or payloads with the same columns).
    fn payload_agent_expr() -> &'static str {
        r#"
        COALESCE(
          NULLIF(p.agent_name, ''),
          (
            SELECT a.value
            FROM attributes a
            JOIN spans s ON s.span_id = a.span_id
            WHERE s.trace_id = p.trace_id AND a.key = 'debrix.agent.name'
            ORDER BY s.start_time_unix_nano ASC
            LIMIT 1
          ),
          NULLIF(p.service_name, ''),
          '(unknown)'
        )
        "#
    }

    pub fn list_payload_shas_for_agent(
        &self,
        agent_name: &str,
    ) -> Result<Vec<String>, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        let sql = format!(
            "SELECT DISTINCT p.sha256 FROM payload_refs p WHERE {} = ?1",
            Self::payload_agent_expr()
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params![agent_name], |row| row.get(0))?;
        rows.collect()
    }

    pub fn list_all_payload_shas(&self) -> Result<Vec<String>, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare("SELECT sha256 FROM payloads")?;
        let rows = stmt.query_map([], |row| row.get(0))?;
        rows.collect()
    }

    /// Delete blob index rows for `shas` that have no remaining payload_refs.
    /// Returns the shas that were removed (safe to delete from disk).
    pub fn delete_orphan_payload_rows(
        &self,
        shas: &[String],
    ) -> Result<Vec<String>, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        let mut removed = Vec::new();
        for sha in shas {
            let refs: i64 = conn.query_row(
                r#"
                SELECT
                  (SELECT COUNT(*) FROM payload_refs WHERE sha256 = ?1) +
                  (SELECT COUNT(*) FROM failure_evidence_payload_pins WHERE sha256 = ?1) +
                  (SELECT COUNT(*) FROM branch_execution_payload_pins WHERE sha256 = ?1)
                "#,
                params![sha],
                |row| row.get(0),
            )?;
            if refs == 0 {
                conn.execute("DELETE FROM payloads WHERE sha256 = ?1", params![sha])?;
                removed.push(sha.clone());
            }
        }
        Ok(removed)
    }

    /// Backward-compatible helper used by older call sites: force-delete payload rows.
    pub fn delete_payload_rows(&self, shas: &[String]) -> Result<(), rusqlite::Error> {
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn.transaction()?;
        for sha in shas {
            tx.execute("DELETE FROM payload_refs WHERE sha256 = ?1", params![sha])?;
            let pins: i64 = tx.query_row(
                r#"
                SELECT
                  (SELECT COUNT(*) FROM failure_evidence_payload_pins WHERE sha256 = ?1) +
                  (SELECT COUNT(*) FROM branch_execution_payload_pins WHERE sha256 = ?1)
                "#,
                params![sha],
                |row| row.get(0),
            )?;
            if pins == 0 {
                tx.execute("DELETE FROM payloads WHERE sha256 = ?1", params![sha])?;
            } else {
                tx.execute(
                    "UPDATE payloads SET trace_id = NULL WHERE sha256 = ?1",
                    params![sha],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Remove payload_refs for a trace; return blob shas that became unreferenced.
    pub fn unlink_payloads_for_trace(
        &self,
        trace_id: &str,
    ) -> Result<Vec<String>, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt =
            conn.prepare("SELECT DISTINCT sha256 FROM payload_refs WHERE trace_id = ?1")?;
        let shas: Vec<String> = stmt
            .query_map(params![trace_id], |row| row.get(0))?
            .collect::<Result<Vec<_>, _>>()?;
        drop(stmt);
        conn.execute(
            "DELETE FROM payload_refs WHERE trace_id = ?1",
            params![trace_id],
        )?;
        // Also clear legacy payloads.trace_id pointer for this trace.
        conn.execute(
            "UPDATE payloads SET trace_id = NULL WHERE trace_id = ?1",
            params![trace_id],
        )?;
        drop(conn);
        self.delete_orphan_payload_rows(&shas)
    }

    /// Delete a trace skeleton and its payload refs. Returns blob shas that became
    /// unreferenced (safe to delete from disk).
    pub fn delete_trace(&self, trace_id: &str) -> Result<Vec<String>, rusqlite::Error> {
        let orphans = self.unlink_payloads_for_trace(trace_id)?;
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn.transaction()?;
        // Collect span ids
        let mut stmt = tx.prepare("SELECT span_id FROM spans WHERE trace_id = ?1")?;
        let span_ids: Vec<String> = stmt
            .query_map(params![trace_id], |row| row.get(0))?
            .collect::<Result<Vec<_>, _>>()?;
        drop(stmt);
        for sid in &span_ids {
            tx.execute("DELETE FROM attributes WHERE span_id = ?1", params![sid])?;
            tx.execute("DELETE FROM events WHERE span_id = ?1", params![sid])?;
            tx.execute("DELETE FROM spans WHERE span_id = ?1", params![sid])?;
        }
        tx.execute("DELETE FROM traces WHERE trace_id = ?1", params![trace_id])?;
        tx.commit()?;
        Ok(orphans)
    }

    /// Delete all traces/payloads for an agent. Returns blob shas safe to delete from disk.
    pub fn delete_agent(&self, agent_name: &str) -> Result<Vec<String>, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        let sql = format!(
            "SELECT DISTINCT p.trace_id FROM payload_refs p WHERE {} = ?1 AND p.trace_id IS NOT NULL",
            Self::payload_agent_expr()
        );
        let mut stmt = conn.prepare(&sql)?;
        let trace_ids: Vec<String> = stmt
            .query_map(params![agent_name], |row| row.get(0))?
            .collect::<Result<Vec<_>, _>>()?;
        drop(stmt);
        drop(conn);
        let mut orphaned = Vec::new();
        for tid in &trace_ids {
            orphaned.extend(self.delete_trace(tid)?);
        }
        orphaned.sort();
        orphaned.dedup();
        Ok(orphaned)
    }

    pub fn delete_everything(&self) -> Result<Vec<String>, rusqlite::Error> {
        let mut conn = self.conn.lock().expect("db lock");
        let _authorization = self.authorize_aggregate_delete();
        let tx = conn.transaction()?;
        let shas = {
            let mut stmt = tx.prepare("SELECT sha256 FROM payloads ORDER BY sha256")?;
            let rows = stmt
                .query_map([], |row| row.get(0))?
                .collect::<Result<Vec<String>, _>>()?;
            rows
        };
        tx.execute_batch(
            r#"
            DELETE FROM replay_sessions;
            DELETE FROM failure_verification_attempts
              WHERE purpose = 'regression_rerun';
            DELETE FROM local_export_audit;
            DELETE FROM failures;
            DELETE FROM events;
            DELETE FROM attributes;
            DELETE FROM spans;
            DELETE FROM traces;
            DELETE FROM payload_refs;
            DELETE FROM payloads;
            "#,
        )?;
        tx.commit()?;
        Ok(shas)
    }

    pub fn memory_summary(
        &self,
        payloads_disk_bytes: i64,
        db_bytes: i64,
    ) -> Result<MemorySummary, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        // Unique blob files (matches on-disk count); agent breakdown uses per-trace refs.
        let (total_payload_bytes, total_payload_count): (i64, i64) = conn.query_row(
            "SELECT COALESCE(SUM(bytes), 0), COUNT(*) FROM payloads",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let sql = format!(
            r#"
            SELECT
              {agent} AS agent_name,
              COALESCE(SUM(p.bytes), 0) AS payload_bytes,
              COUNT(*) AS payload_count,
              COUNT(DISTINCT p.trace_id) AS conversation_count
            FROM payload_refs p
            GROUP BY {agent}
            ORDER BY payload_bytes DESC
            "#,
            agent = Self::payload_agent_expr()
        );
        let mut stmt = conn.prepare(&sql)?;
        let agents = stmt
            .query_map([], |row| {
                Ok(MemoryAgent {
                    agent_name: row.get(0)?,
                    payload_bytes: row.get(1)?,
                    payload_count: row.get(2)?,
                    conversation_count: row.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(MemorySummary {
            total_payload_bytes,
            total_payload_count,
            payloads_disk_bytes,
            db_bytes,
            agents,
        })
    }

    pub fn memory_conversations_for_agent(
        &self,
        agent_name: &str,
    ) -> Result<Vec<MemoryConversation>, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        let sql = format!(
            r#"
            SELECT
              p.trace_id,
              {agent} AS agent_name,
              p.service_name,
              (
                SELECT s.name FROM spans s
                WHERE s.trace_id = p.trace_id AND (s.parent_span_id IS NULL OR s.parent_span_id = '')
                ORDER BY s.start_time_unix_nano ASC LIMIT 1
              ) AS title,
              (SELECT t.started_at_ns FROM traces t WHERE t.trace_id = p.trace_id) AS started_at_ns,
              EXISTS (
                SELECT 1 FROM spans s WHERE s.trace_id = p.trace_id AND s.status_code = 2
              ) AS has_error,
              COALESCE(SUM(p.bytes), 0) AS payload_bytes,
              COUNT(*) AS payload_count
            FROM payload_refs p
            WHERE {agent} = ?1
            GROUP BY p.trace_id
            ORDER BY started_at_ns DESC
            "#,
            agent = Self::payload_agent_expr()
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params![agent_name], |row| {
            Ok(MemoryConversation {
                trace_id: row.get(0)?,
                agent_name: row.get(1)?,
                service_name: row.get(2)?,
                title: row.get(3)?,
                started_at_ns: row.get(4)?,
                has_error: row.get::<_, i64>(5)? != 0,
                payload_bytes: row.get(6)?,
                payload_count: row.get(7)?,
            })
        })?;
        rows.collect()
    }

    /// Set truncated=true attributes on spans that reference this blob.
    pub fn mark_spans_truncated_for_blob(&self, blob_ref: &str) -> Result<(), rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare(
            r#"
            SELECT DISTINCT span_id, key FROM attributes
            WHERE value = ?1 AND key IN ('debrix.messages.blob_ref', 'debrix.response.blob_ref')
            "#,
        )?;
        let pairs: Vec<(String, String)> = stmt
            .query_map(params![blob_ref], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        drop(stmt);
        for (span_id, key) in pairs {
            let trunc_key = if key.contains("messages") {
                "debrix.messages.truncated"
            } else {
                "debrix.response.truncated"
            };
            conn.execute(
                "DELETE FROM attributes WHERE span_id = ?1 AND key = ?2",
                params![span_id, trunc_key],
            )?;
            conn.execute(
                "INSERT INTO attributes (span_id, key, value) VALUES (?1, ?2, 'true')",
                params![span_id, trunc_key],
            )?;
        }
        Ok(())
    }

    // --- Tool Mocker -------------------------------------------------------

    pub fn list_mock_rules(&self) -> Result<Vec<MockRule>, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare(
            r#"
            SELECT id, kind, name, server, enabled, match_args_json, mode, delay_ms,
                   result_json, error_kind, error_message, created_at, updated_at
            FROM mock_rules
            ORDER BY kind ASC, name ASC,
                     CASE WHEN match_args_json IS NULL OR match_args_json IN ('', '{}', 'null')
                          THEN 1 ELSE 0 END ASC,
                     updated_at DESC
            "#,
        )?;
        let rows = stmt.query_map([], map_mock_rule)?;
        rows.collect()
    }

    pub fn list_enabled_mock_rules(
        &self,
        kind: &str,
        name: &str,
        server: Option<&str>,
    ) -> Result<Vec<MockRule>, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        let server_key = server.unwrap_or("");
        let mut stmt = conn.prepare(
            r#"
            SELECT id, kind, name, server, enabled, match_args_json, mode, delay_ms,
                   result_json, error_kind, error_message, created_at, updated_at
            FROM mock_rules
            WHERE enabled = 1
              AND kind = ?1
              AND name = ?2
              AND IFNULL(server, '') = ?3
            ORDER BY updated_at DESC
            "#,
        )?;
        let rows = stmt.query_map(params![kind, name, server_key], map_mock_rule)?;
        rows.collect()
    }

    pub fn upsert_mock_rule(&self, input: MockRuleUpsert) -> Result<MockRule, String> {
        let kind = input.kind.trim().to_string();
        if kind != "tool" && kind != "mcp" {
            return Err(format!("invalid mock kind: {kind}"));
        }
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err("mock name must not be empty".into());
        }
        let mode = match input.mode.trim() {
            "delay" => "fixed".to_string(), // legacy: delay is now optional delay_ms on fixed
            m @ ("fixed" | "error" | "timeout" | "partial") => m.to_string(),
            other => return Err(format!("invalid mock mode: {other}")),
        };
        if let Some(ref raw) = input.match_args_json {
            let trimmed = raw.trim();
            if !trimmed.is_empty() && trimmed != "null" {
                let v: serde_json::Value = serde_json::from_str(trimmed)
                    .map_err(|e| format!("match_args_json is not valid JSON: {e}"))?;
                if !v.is_object() && !v.is_null() {
                    return Err("match_args_json must be a JSON object".into());
                }
            }
        }

        let id = input
            .id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(new_mock_id);
        let enabled = input.enabled.unwrap_or(true);
        let server = input
            .server
            .as_ref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            r#"
            INSERT INTO mock_rules (
              id, kind, name, server, enabled, match_args_json, mode, delay_ms,
              result_json, error_kind, error_message, created_at, updated_at
            ) VALUES (
              ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11,
              datetime('now'), datetime('now')
            )
            ON CONFLICT(id) DO UPDATE SET
              kind = excluded.kind,
              name = excluded.name,
              server = excluded.server,
              enabled = excluded.enabled,
              match_args_json = excluded.match_args_json,
              mode = excluded.mode,
              delay_ms = excluded.delay_ms,
              result_json = excluded.result_json,
              error_kind = excluded.error_kind,
              error_message = excluded.error_message,
              updated_at = datetime('now')
            "#,
            params![
                id,
                kind,
                name,
                server,
                if enabled { 1 } else { 0 },
                input.match_args_json,
                mode,
                input.delay_ms,
                input.result_json,
                input.error_kind,
                input.error_message,
            ],
        )
        .map_err(|e| e.to_string())?;

        conn.query_row(
            r#"
            SELECT id, kind, name, server, enabled, match_args_json, mode, delay_ms,
                   result_json, error_kind, error_message, created_at, updated_at
            FROM mock_rules WHERE id = ?1
            "#,
            params![id],
            map_mock_rule,
        )
        .map_err(|e| e.to_string())
    }

    pub fn delete_mock_rule(&self, id: &str) -> Result<bool, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        let n = conn.execute("DELETE FROM mock_rules WHERE id = ?1", params![id])?;
        Ok(n > 0)
    }

    pub fn set_mock_rule_enabled(&self, id: &str, enabled: bool) -> Result<bool, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        let n = conn.execute(
            r#"
            UPDATE mock_rules
            SET enabled = ?1, updated_at = datetime('now')
            WHERE id = ?2
            "#,
            params![if enabled { 1 } else { 0 }, id],
        )?;
        Ok(n > 0)
    }

    /// Distinct tools/MCP calls from recent spans (for the Tool Mocks picker).
    pub fn discover_tools_from_spans(
        &self,
        limit: i64,
    ) -> Result<Vec<DiscoveredTool>, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        let lim = limit.clamp(1, 500);
        let mut stmt = conn.prepare(
            r#"
            SELECT
              s.debrix_kind AS kind,
              COALESCE(
                (SELECT a.value FROM attributes a
                 WHERE a.span_id = s.span_id AND a.key = 'debrix.tool.name' LIMIT 1),
                (SELECT a.value FROM attributes a
                 WHERE a.span_id = s.span_id AND a.key = 'debrix.mcp.tool' LIMIT 1),
                s.name
              ) AS tool_name,
              (SELECT a.value FROM attributes a
               WHERE a.span_id = s.span_id AND a.key = 'debrix.mcp.server' LIMIT 1) AS server,
              (SELECT a.value FROM attributes a
               WHERE a.span_id = s.span_id AND a.key = 'debrix.replay.input' LIMIT 1) AS last_input,
              (SELECT a.value FROM attributes a
               WHERE a.span_id = s.span_id AND a.key = 'debrix.replay.output' LIMIT 1) AS last_output,
              s.start_time_unix_nano AS seen_ns
            FROM spans s
            WHERE s.debrix_kind IN ('tool', 'mcp')
            ORDER BY s.start_time_unix_nano DESC
            LIMIT ?1
            "#,
        )?;
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        let rows = stmt.query_map(params![lim * 4], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, i64>(5)?,
            ))
        })?;
        for row in rows {
            let (kind_opt, name, server, last_input, last_output, seen_ns) = row?;
            let kind = match kind_opt.as_deref() {
                Some("mcp") => "mcp".to_string(),
                _ => "tool".to_string(),
            };
            let key = format!("{kind}\0{name}\0{}", server.as_deref().unwrap_or(""));
            if !seen.insert(key) {
                continue;
            }
            out.push(DiscoveredTool {
                kind,
                name,
                server,
                last_input_json: last_input,
                last_output_json: last_output,
                last_seen_ns: seen_ns,
            });
            if out.len() as i64 >= lim {
                break;
            }
        }
        Ok(out)
    }

    // --- Deterministic Replay (Mode A / Mode B) ----------------------------

    /// Build an ordered tool/MCP/(optional LLM) tape from a source trace.
    ///
    /// `read_blob`: optional loader for `sha256` hex → uncompressed UTF-8 body
    /// (used for LLM `debrix.response.blob_ref` when inline attrs are absent).
    pub fn build_replay_tape(
        &self,
        trace_id: &str,
        mode: &str,
        read_blob: Option<&ReplayBlobReader<'_>>,
    ) -> Result<Vec<ReplayTapeEntry>, String> {
        let include_llm = mode == "with_llm";
        let conn = self.conn.lock().expect("db lock");
        let kinds = if include_llm {
            "('tool', 'mcp', 'llm')"
        } else {
            "('tool', 'mcp')"
        };
        let sql = format!(
            r#"
                SELECT
                  s.span_id,
                  s.debrix_kind,
                  s.name,
                  COALESCE(
                    (SELECT a.value FROM attributes a
                     WHERE a.span_id = s.span_id AND a.key = 'debrix.tool.name' LIMIT 1),
                    (SELECT a.value FROM attributes a
                     WHERE a.span_id = s.span_id AND a.key = 'debrix.mcp.tool' LIMIT 1),
                    s.name
                  ) AS tool_name,
                  (SELECT a.value FROM attributes a
                   WHERE a.span_id = s.span_id AND a.key = 'debrix.mcp.server' LIMIT 1) AS server,
                  (SELECT a.value FROM attributes a
                   WHERE a.span_id = s.span_id AND a.key = 'debrix.replay.output' LIMIT 1) AS replay_out,
                  (SELECT a.value FROM attributes a
                   WHERE a.span_id = s.span_id AND a.key = 'debrix.response' LIMIT 1) AS response_inline,
                  (SELECT a.value FROM attributes a
                   WHERE a.span_id = s.span_id AND a.key = 'debrix.response.blob_ref' LIMIT 1) AS response_blob,
                  (SELECT a.value FROM attributes a
                   WHERE a.span_id = s.span_id AND a.key = 'debrix.response.truncated' LIMIT 1) AS response_trunc,
                  (SELECT a.value FROM attributes a
                   WHERE a.span_id = s.span_id AND a.key = 'debrix.replay.sequence_index' LIMIT 1) AS seq,
                  s.start_time_unix_nano
                FROM spans s
                WHERE s.trace_id = ?1
                  AND s.debrix_kind IN {kinds}
                "#
        );
        let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map(params![trace_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, Option<String>>(6)?,
                    row.get::<_, Option<String>>(7)?,
                    row.get::<_, Option<String>>(8)?,
                    row.get::<_, Option<String>>(9)?,
                    row.get::<_, i64>(10)?,
                ))
            })
            .map_err(|e| e.to_string())?;

        let mut entries: Vec<(i64, i64, ReplayTapeEntry)> = Vec::new();
        for row in rows {
            let (
                span_id,
                kind_opt,
                span_name,
                tool_name,
                server,
                replay_out,
                response_inline,
                response_blob,
                response_trunc,
                seq_raw,
                start_ns,
            ) = row.map_err(|e| e.to_string())?;

            let kind = match kind_opt.as_deref() {
                Some("mcp") => "mcp".to_string(),
                Some("llm") => "llm".to_string(),
                _ => "tool".to_string(),
            };

            let output_json = if kind == "llm" {
                if response_trunc
                    .as_deref()
                    .map(|s| s.eq_ignore_ascii_case("true") || s == "1")
                    .unwrap_or(false)
                {
                    // Prefer full body; skip truncated-only unless replay.output exists.
                    if let Some(out) = replay_out.filter(|s| !s.trim().is_empty()) {
                        Some(out)
                    } else {
                        continue;
                    }
                } else if let Some(out) = replay_out.filter(|s| !s.trim().is_empty()) {
                    Some(out)
                } else if let Some(inline) = response_inline.filter(|s| !s.trim().is_empty()) {
                    Some(inline)
                } else if let Some(bref) = response_blob.filter(|s| !s.trim().is_empty()) {
                    let hex = bref.strip_prefix("sha256:").unwrap_or(bref.as_str());
                    match read_blob {
                        Some(loader) => loader(hex),
                        None => None,
                    }
                } else {
                    None
                }
            } else {
                replay_out.filter(|s| !s.trim().is_empty())
            };

            let Some(output_json) = output_json else {
                continue;
            };

            let name = if kind == "llm" { span_name } else { tool_name };
            let sequence_index = seq_raw
                .as_deref()
                .and_then(|s| s.trim().parse::<i64>().ok())
                .unwrap_or(i64::MAX);
            let seq_stored = if sequence_index == i64::MAX {
                start_ns
            } else {
                sequence_index
            };
            let preview = Some(replay_output_preview(&output_json));
            entries.push((
                sequence_index,
                start_ns,
                ReplayTapeEntry {
                    kind,
                    name,
                    server,
                    sequence_index: seq_stored,
                    output_json,
                    enabled: true,
                    span_id: Some(span_id),
                    preview,
                },
            ));
        }
        entries.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
        Ok(entries.into_iter().map(|(_, _, e)| e).collect())
    }

    pub fn trace_has_replay_tape(&self, trace_id: &str) -> Result<bool, String> {
        Ok(!self
            .build_replay_tape(trace_id, "tools_only", None)?
            .is_empty())
    }

    pub fn trace_has_llm_replay_tape(
        &self,
        trace_id: &str,
        read_blob: Option<&ReplayBlobReader<'_>>,
    ) -> Result<bool, String> {
        let tape = self.build_replay_tape(trace_id, "with_llm", read_blob)?;
        Ok(tape.iter().any(|e| e.kind == "llm"))
    }

    /// Preview tape for the Replay arm UI (does not start a session).
    pub fn preview_replay_tape(
        &self,
        source_trace_id: &str,
        mode: &str,
        read_blob: Option<&ReplayBlobReader<'_>>,
    ) -> Result<Vec<ReplayTapeEntry>, String> {
        let mode = normalize_replay_mode(mode)?;
        let tape = self.build_replay_tape(source_trace_id, mode, read_blob)?;
        if tape.is_empty() {
            return Err("trace has no replayable tool/MCP spans".into());
        }
        if mode == "with_llm" && !tape.iter().any(|e| e.kind == "llm") {
            return Err(
                "trace has no LLM spans with recorded responses (need full capture)".into(),
            );
        }
        Ok(tape)
    }

    pub fn start_replay_session(
        &self,
        source_trace_id: &str,
        mode: &str,
        llm_enabled_span_ids: Option<Vec<String>>,
        read_blob: Option<&ReplayBlobReader<'_>>,
    ) -> Result<ReplaySession, String> {
        let mode = normalize_replay_mode(mode)?;
        let mut tape = self.build_replay_tape(source_trace_id, mode, read_blob)?;
        if tape.is_empty() {
            return Err("trace has no tool/MCP spans with recorded replay output".into());
        }
        if mode == "with_llm" {
            if !tape.iter().any(|e| e.kind == "llm") {
                return Err(
                    "trace has no LLM spans with recorded responses (need full capture)".into(),
                );
            }
            if let Some(ref enabled_ids) = llm_enabled_span_ids {
                let set: std::collections::HashSet<&str> =
                    enabled_ids.iter().map(|s| s.as_str()).collect();
                for entry in &mut tape {
                    if entry.kind == "llm" {
                        entry.enabled = entry
                            .span_id
                            .as_deref()
                            .map(|id| set.contains(id))
                            .unwrap_or(false);
                    }
                }
            }
        }

        let agent_name = {
            let conn = self.conn.lock().expect("db lock");
            conn.query_row(
                r#"
                SELECT a.value FROM attributes a
                JOIN spans s ON s.span_id = a.span_id
                WHERE s.trace_id = ?1 AND a.key = 'debrix.agent.name'
                ORDER BY s.start_time_unix_nano ASC
                LIMIT 1
                "#,
                params![source_trace_id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(|e| e.to_string())?
        };

        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|error| error.to_string())?;
        let active_verification: Option<String> = tx
            .query_row(
                r#"
                SELECT id FROM failure_verification_attempts
                WHERE status IN ('armed', 'bound', 'awaiting_result')
                LIMIT 1
                "#,
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| error.to_string())?;
        if let Some(id) = active_verification {
            return Err(format!(
                "a managed verification attempt is already active ({id}); cancel it first"
            ));
        }
        let active_branch: Option<(String, String)> = tx
            .query_row(
                r#"
                SELECT id, branch_id FROM branch_attempts
                WHERE status IN ('armed', 'replaying', 'waiting', 'running_live')
                LIMIT 1
                "#,
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(|error| error.to_string())?;
        if let Some((attempt_id, branch_id)) = active_branch {
            return Err(format!(
                "a controlled branch attempt is already active ({attempt_id}, branch {branch_id}); cancel it first"
            ));
        }
        let active: Option<String> = tx
            .query_row(
                r#"
                SELECT id FROM replay_sessions
                WHERE status IN ('armed', 'running')
                LIMIT 1
                "#,
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if let Some(id) = active {
            return Err(format!(
                "a replay session is already active ({id}); cancel it first"
            ));
        }

        let id = new_replay_session_id();
        let tape_json = serde_json::to_string(&tape).map_err(|e| e.to_string())?;
        let cursor_json = "{}";
        tx.execute(
            r#"
            INSERT INTO replay_sessions (
              id, source_trace_id, mode, status, result_trace_id, agent_name,
              tape_json, cursor_json, diff_json, created_at, updated_at, completed_at
            ) VALUES (
              ?1, ?2, ?3, 'armed', NULL, ?4,
              ?5, ?6, NULL,
              strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
              strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
              NULL
            )
            "#,
            params![
                id,
                source_trace_id,
                mode,
                agent_name,
                tape_json,
                cursor_json
            ],
        )
        .map_err(|e| e.to_string())?;
        tx.commit().map_err(|error| error.to_string())?;
        drop(conn);
        self.get_replay_session(&id)?
            .ok_or_else(|| "failed to load new replay session".into())
    }

    pub fn get_active_replay_session(&self) -> Result<Option<ReplaySession>, String> {
        let conn = self.conn.lock().expect("db lock");
        let id: Option<String> = conn
            .query_row(
                r#"
                SELECT id FROM replay_sessions
                WHERE status IN ('armed', 'running')
                ORDER BY created_at DESC
                LIMIT 1
                "#,
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        drop(conn);
        match id {
            Some(id) => self.get_replay_session(&id),
            None => Ok(None),
        }
    }

    pub fn get_replay_session(&self, id: &str) -> Result<Option<ReplaySession>, String> {
        let conn = self.conn.lock().expect("db lock");
        let row = conn
            .query_row(
                r#"
                SELECT id, source_trace_id, failure_id, source_snapshot_id,
                       source_evidence_digest, mode, status, result_trace_id,
                       result_seen_at, agent_name, tape_json, cursor_json, diff_json,
                       created_at, started_at, updated_at, completed_at,
                       failure_code, failure_message
                FROM replay_sessions WHERE id = ?1
                "#,
                params![id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<String>>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, Option<String>>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, String>(6)?,
                        row.get::<_, Option<String>>(7)?,
                        row.get::<_, Option<String>>(8)?,
                        row.get::<_, Option<String>>(9)?,
                        row.get::<_, String>(10)?,
                        row.get::<_, Option<String>>(11)?,
                        row.get::<_, Option<String>>(12)?,
                        row.get::<_, String>(13)?,
                        row.get::<_, Option<String>>(14)?,
                        row.get::<_, String>(15)?,
                        row.get::<_, Option<String>>(16)?,
                        row.get::<_, Option<String>>(17)?,
                        row.get::<_, Option<String>>(18)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let Some((
            id,
            source_trace_id,
            failure_id,
            source_snapshot_id,
            source_evidence_digest,
            mode,
            status,
            result_trace_id,
            result_seen_at,
            agent_name,
            tape_json,
            cursor_json,
            diff_json,
            created_at,
            started_at,
            updated_at,
            completed_at,
            failure_code,
            failure_message,
        )) = row
        else {
            return Ok(None);
        };
        let tape: Vec<ReplayTapeEntry> =
            serde_json::from_str(&tape_json).map_err(|e| e.to_string())?;
        let cursor = parse_cursor_json(cursor_json.as_deref());
        let consumed = cursor_consumed(&cursor);
        let tape_len = tape.len();
        let llm_total = tape.iter().filter(|e| e.kind == "llm").count();
        let llm_pinned = tape.iter().filter(|e| e.kind == "llm" && e.enabled).count();
        Ok(Some(ReplaySession {
            id,
            source_trace_id,
            failure_id,
            source_snapshot_id,
            source_evidence_digest,
            mode,
            status,
            result_trace_id,
            result_seen_at,
            agent_name,
            tape,
            cursor,
            consumed,
            tape_len,
            llm_pinned,
            llm_total,
            diff_json,
            created_at,
            started_at,
            updated_at,
            completed_at,
            failure_code,
            failure_message,
        }))
    }

    pub fn list_replay_sessions(&self, limit: i64) -> Result<Vec<ReplaySession>, String> {
        let lim = limit.clamp(1, 100);
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn
            .prepare(
                r#"
                SELECT id FROM replay_sessions
                ORDER BY created_at DESC
                LIMIT ?1
                "#,
            )
            .map_err(|e| e.to_string())?;
        let ids: Vec<String> = stmt
            .query_map(params![lim], |row| row.get(0))
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        drop(stmt);
        drop(conn);
        let mut out = Vec::new();
        for id in ids {
            if let Some(s) = self.get_replay_session(&id)? {
                out.push(s);
            }
        }
        Ok(out)
    }

    pub fn cancel_replay_session(&self, id: &str) -> Result<Option<ReplaySession>, String> {
        if self
            .get_replay_session(id)?
            .and_then(|session| session.failure_id)
            .is_some()
        {
            return Err(
                "Failure-linked reproductions must be cancelled with cancel_failure_reproduction"
                    .into(),
            );
        }
        let conn = self.conn.lock().expect("db lock");
        let n = conn
            .execute(
                r#"
                UPDATE replay_sessions
                SET status = 'cancelled',
                    updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
                    completed_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
                WHERE id = ?1 AND status IN ('armed', 'running')
                "#,
                params![id],
            )
            .map_err(|e| e.to_string())?;
        drop(conn);
        if n == 0 {
            return Ok(None);
        }
        self.get_replay_session(id)
    }

    /// Try to consume the next tape entry for `(kind, name, server)`.
    ///
    /// Always advances the per-key cursor when a matching entry exists.
    /// Disabled LLM entries return [`ReplayConsume::Passthrough`] (skip mocks).
    pub fn try_consume_replay(
        &self,
        kind: &str,
        name: &str,
        server: Option<&str>,
    ) -> Result<ReplayConsume, String> {
        self.try_consume_replay_with_trace(kind, name, server, None)
    }

    pub fn try_consume_replay_with_trace(
        &self,
        kind: &str,
        name: &str,
        server: Option<&str>,
        trace_id: Option<&str>,
    ) -> Result<ReplayConsume, String> {
        let active = match self.get_active_replay_session()? {
            Some(s) => s,
            None => return Ok(ReplayConsume::Miss),
        };
        if active.failure_id.is_some() {
            return self.consume_failure_reproduction(&active, kind, name, server, trace_id);
        }
        let key = replay_tool_key(kind, name, server);
        let want_idx = active.cursor.get(&key).copied().unwrap_or(0);
        let mut seen = 0usize;
        let mut matched: Option<&ReplayTapeEntry> = None;
        for entry in &active.tape {
            let ek = replay_tool_key(&entry.kind, &entry.name, entry.server.as_deref());
            if ek != key {
                continue;
            }
            if seen == want_idx {
                matched = Some(entry);
                break;
            }
            seen += 1;
        }
        let Some(entry) = matched else {
            return Ok(ReplayConsume::Miss);
        };
        let enabled = entry.enabled;
        let output_json = entry.output_json.clone();

        let mut cursor = active.cursor.clone();
        cursor.insert(key, want_idx + 1);
        let consumed = cursor_consumed(&cursor);
        let tape_len = active.tape_len;
        let done = consumed >= tape_len;
        let cursor_json = serde_json::to_string(&cursor).map_err(|e| e.to_string())?;
        let new_status = if done {
            "completed"
        } else if active.status == "armed" {
            "running"
        } else {
            active.status.as_str()
        };

        let conn = self.conn.lock().expect("db lock");
        if done {
            conn.execute(
                r#"
                UPDATE replay_sessions
                SET status = ?1,
                    cursor_json = ?2,
                    started_at = COALESCE(
                      started_at,
                      strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
                    ),
                    updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
                    completed_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
                WHERE id = ?3
                "#,
                params![new_status, cursor_json, active.id],
            )
            .map_err(|e| e.to_string())?;
        } else {
            conn.execute(
                r#"
                UPDATE replay_sessions
                SET status = ?1,
                    cursor_json = ?2,
                    started_at = COALESCE(
                      started_at,
                      strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
                    ),
                    updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
                WHERE id = ?3
                "#,
                params![new_status, cursor_json, active.id],
            )
            .map_err(|e| e.to_string())?;
        }
        drop(conn);

        if done {
            let _ = self.finalize_replay_session(&active.id);
        }
        if enabled {
            Ok(ReplayConsume::Replay(output_json))
        } else {
            Ok(ReplayConsume::Passthrough)
        }
    }

    /// Link result trace + compute status diff once the tape is exhausted.
    pub fn finalize_replay_session(&self, id: &str) -> Result<Option<ReplaySession>, String> {
        let session = match self.get_replay_session(id)? {
            Some(s) => s,
            None => return Ok(None),
        };
        if session.status != "completed" && session.status != "running" {
            // Allow finalize after we just marked completed.
        }

        let result_trace_id = self.find_result_trace_for_session(&session)?;
        let diff_json = match &result_trace_id {
            Some(rid) => Some(self.build_replay_diff(&session.source_trace_id, rid)?),
            None => Some(
                serde_json::json!({
                    "summary": "tape consumed; waiting for result trace",
                    "sourceStatus": self.trace_status_label(&session.source_trace_id)?,
                    "resultStatus": null,
                })
                .to_string(),
            ),
        };

        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            r#"
            UPDATE replay_sessions
            SET status = 'completed',
                result_trace_id = COALESCE(?1, result_trace_id),
                diff_json = ?2,
                updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
                completed_at = COALESCE(
                  completed_at,
                  strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
                )
            WHERE id = ?3
            "#,
            params![result_trace_id, diff_json, id],
        )
        .map_err(|e| e.to_string())?;
        drop(conn);
        self.get_replay_session(id)
    }

    fn find_result_trace_for_session(
        &self,
        session: &ReplaySession,
    ) -> Result<Option<String>, String> {
        let conn = self.conn.lock().expect("db lock");
        // Prefer same agent_name; exclude the source trace; created after session start.
        if let Some(ref agent) = session.agent_name {
            let tid: Option<String> = conn
                .query_row(
                    r#"
                    SELECT t.trace_id
                    FROM traces t
                    WHERE t.trace_id != ?1
                      AND t.created_at >= ?2
                      AND EXISTS (
                        SELECT 1 FROM spans s
                        JOIN attributes a ON a.span_id = s.span_id
                        WHERE s.trace_id = t.trace_id
                          AND a.key = 'debrix.agent.name'
                          AND a.value = ?3
                      )
                    ORDER BY t.created_at DESC
                    LIMIT 1
                    "#,
                    params![session.source_trace_id, session.created_at, agent],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            if tid.is_some() {
                return Ok(tid);
            }
        }
        let tid = conn
            .query_row(
                r#"
                SELECT trace_id FROM traces
                WHERE trace_id != ?1 AND created_at >= ?2
                ORDER BY created_at DESC
                LIMIT 1
                "#,
                params![session.source_trace_id, session.created_at],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        Ok(tid)
    }

    fn trace_status_label(&self, trace_id: &str) -> Result<String, String> {
        let conn = self.conn.lock().expect("db lock");
        let (has_error, manual_failed): (i64, i64) = conn
            .query_row(
                r#"
                SELECT
                  CASE WHEN EXISTS (
                    SELECT 1 FROM spans s
                    WHERE s.trace_id = t.trace_id AND s.status_code = 2
                  ) THEN 1 ELSE 0 END,
                  t.manual_failed
                FROM traces t
                WHERE t.trace_id = ?1
                "#,
                params![trace_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(|e| e.to_string())?;
        if has_error != 0 || manual_failed != 0 {
            Ok("error".into())
        } else {
            Ok("ok".into())
        }
    }

    fn trace_error_summary(&self, trace_id: &str) -> Result<Option<String>, String> {
        let conn = self.conn.lock().expect("db lock");
        conn.query_row(
            r#"
            SELECT a.value
            FROM attributes a
            JOIN spans s ON s.span_id = a.span_id
            WHERE s.trace_id = ?1 AND a.key = 'debrix.error.summary'
            ORDER BY s.start_time_unix_nano ASC
            LIMIT 1
            "#,
            params![trace_id],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    fn build_replay_diff(
        &self,
        source_trace_id: &str,
        result_trace_id: &str,
    ) -> Result<String, String> {
        let source_status = self.trace_status_label(source_trace_id)?;
        let result_status = self.trace_status_label(result_trace_id)?;
        let source_err = self.trace_error_summary(source_trace_id)?;
        let result_err = self.trace_error_summary(result_trace_id)?;
        let summary = if source_status == result_status {
            if source_status == "error" {
                "same error".to_string()
            } else {
                "both ok".to_string()
            }
        } else {
            format!("different status: {source_status} → {result_status}")
        };
        Ok(serde_json::json!({
            "summary": summary,
            "sourceStatus": source_status,
            "resultStatus": result_status,
            "sourceErrorSummary": source_err,
            "resultErrorSummary": result_err,
        })
        .to_string())
    }

    /// Refresh result link for a completed session that may have finished before
    /// the result trace was ingested (best-effort UI poll).
    pub fn refresh_replay_session_result(&self, id: &str) -> Result<Option<ReplaySession>, String> {
        let session = match self.get_replay_session(id)? {
            Some(s) => s,
            None => return Ok(None),
        };
        if session.status != "completed" {
            return Ok(Some(session));
        }
        if session.result_trace_id.is_some() {
            return Ok(Some(session));
        }
        self.finalize_replay_session(id)
    }
}

fn configure_common_connection(conn: &Connection) -> Result<(), rusqlite::Error> {
    conn.busy_timeout(Duration::from_secs(5))?;
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA trusted_schema = OFF;",
    )
}

fn configure_file_connection(conn: &Connection) -> Result<(), rusqlite::Error> {
    configure_common_connection(conn)?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = FULL;
         PRAGMA wal_autocheckpoint = 1000;",
    )
}

fn verify_connection(conn: &Connection) -> Result<(), rusqlite::Error> {
    let quick_check: String = conn.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))?;
    if quick_check != "ok" {
        return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
            std::io::Error::other("SQLite quick_check failed"),
        )));
    }
    let foreign_key_violation: Option<String> = conn
        .query_row(
            "SELECT \"table\" FROM pragma_foreign_key_check LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()?;
    if foreign_key_violation.is_some() {
        return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
            std::io::Error::other("SQLite foreign_key_check failed"),
        )));
    }
    Ok(())
}

pub fn verify_database_file(path: &Path) -> Result<(), rusqlite::Error> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    configure_common_connection(&conn)?;
    verify_connection(&conn)
}

fn current_schema_version(conn: &Connection) -> Result<i64, rusqlite::Error> {
    let migrations_exist: bool = conn.query_row(
        "SELECT EXISTS(
           SELECT 1 FROM sqlite_master
           WHERE type = 'table' AND name = 'schema_migrations'
         )",
        [],
        |row| row.get(0),
    )?;
    if !migrations_exist {
        return Ok(0);
    }
    conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
        [],
        |row| row.get(0),
    )
}

fn backup_connection_to_file(
    source: &Connection,
    destination: &Path,
) -> Result<(), rusqlite::Error> {
    let parent = destination
        .parent()
        .ok_or_else(|| rusqlite::Error::InvalidPath(destination.to_path_buf()))?;
    std::fs::create_dir_all(parent)
        .map_err(|_| rusqlite::Error::InvalidPath(parent.to_path_buf()))?;
    let temporary = destination.with_extension("db.tmp");
    if temporary.exists() {
        std::fs::remove_file(&temporary)
            .map_err(|_| rusqlite::Error::InvalidPath(temporary.clone()))?;
    }
    {
        let mut target = Connection::open(&temporary)?;
        let backup = Backup::new(source, &mut target)?;
        backup.run_to_completion(128, Duration::from_millis(5), None)?;
    }
    verify_database_file(&temporary)?;
    if destination.exists() {
        std::fs::remove_file(destination)
            .map_err(|_| rusqlite::Error::InvalidPath(destination.to_path_buf()))?;
    }
    std::fs::rename(&temporary, destination)
        .map_err(|_| rusqlite::Error::InvalidPath(destination.to_path_buf()))
}

fn new_mock_id() -> String {
    let ns = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("mock_{ns}")
}

fn map_mock_rule(row: &rusqlite::Row<'_>) -> Result<MockRule, rusqlite::Error> {
    let mut mode: String = row.get(6)?;
    if mode == "delay" {
        mode = "fixed".into();
    }
    Ok(MockRule {
        id: row.get(0)?,
        kind: row.get(1)?,
        name: row.get(2)?,
        server: row.get(3)?,
        enabled: row.get::<_, i64>(4)? != 0,
        match_args_json: row.get(5)?,
        mode,
        delay_ms: row.get(7)?,
        result_json: row.get(8)?,
        error_kind: row.get(9)?,
        error_message: row.get(10)?,
        created_at: row.get(11)?,
        updated_at: row.get(12)?,
    })
}

fn map_span_row(row: &rusqlite::Row<'_>) -> Result<SpanRow, rusqlite::Error> {
    Ok(SpanRow {
        span_id: row.get(0)?,
        trace_id: row.get(1)?,
        parent_span_id: row.get(2)?,
        name: row.get(3)?,
        debrix_kind: row.get(4)?,
        status_code: row.get(5)?,
        status_message: row.get(6)?,
        start_time_unix_nano: row.get(7)?,
        end_time_unix_nano: row.get(8)?,
        service_name: row.get(9)?,
        stub: row.get(10)?,
    })
}

fn replay_tool_key(kind: &str, name: &str, server: Option<&str>) -> String {
    format!("{kind}|{name}|{}", server.unwrap_or(""))
}

fn normalize_replay_mode(mode: &str) -> Result<&'static str, String> {
    match mode.trim() {
        "" | "tools_only" => Ok("tools_only"),
        "with_llm" => Ok("with_llm"),
        other => Err(format!(
            "invalid replay mode: {other} (expected tools_only or with_llm)"
        )),
    }
}

fn replay_output_preview(output_json: &str) -> String {
    const MAX: usize = 80;
    let text = if let Ok(v) = serde_json::from_str::<serde_json::Value>(output_json) {
        if let Some(c) = v.get("content").and_then(|x| x.as_str()) {
            c.to_string()
        } else if let Some(s) = v.as_str() {
            s.to_string()
        } else {
            output_json.to_string()
        }
    } else {
        output_json.to_string()
    };
    let mut out = String::new();
    for (i, ch) in text.chars().enumerate() {
        if i >= MAX {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

fn new_replay_session_id() -> String {
    let ns = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("replay_{ns}")
}

fn parse_cursor_json(raw: Option<&str>) -> std::collections::HashMap<String, usize> {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return std::collections::HashMap::new();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(s) else {
        return std::collections::HashMap::new();
    };
    let Some(obj) = value.as_object() else {
        return std::collections::HashMap::new();
    };
    let mut out = std::collections::HashMap::new();
    for (k, v) in obj {
        if let Some(n) = v.as_u64() {
            out.insert(k.clone(), n as usize);
        } else if let Some(n) = v.as_i64() {
            if n >= 0 {
                out.insert(k.clone(), n as usize);
            }
        }
    }
    out
}

fn cursor_consumed(cursor: &std::collections::HashMap<String, usize>) -> usize {
    cursor.values().copied().sum()
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn any_value_to_string(value: &Option<AnyValue>) -> String {
    match value.as_ref().and_then(|v| v.value.as_ref()) {
        Some(AnyValueKind::StringValue(s)) => s.clone(),
        Some(AnyValueKind::BoolValue(b)) => b.to_string(),
        Some(AnyValueKind::IntValue(i)) => i.to_string(),
        Some(AnyValueKind::DoubleValue(d)) => d.to_string(),
        Some(AnyValueKind::BytesValue(b)) => bytes_to_hex(b),
        Some(other) => serde_json::to_string(other).unwrap_or_else(|_| format!("{other:?}")),
        None => String::new(),
    }
}

fn kv_string(attrs: &[KeyValue], key: &str) -> Option<String> {
    attrs
        .iter()
        .find(|kv| kv.key == key)
        .map(|kv| any_value_to_string(&kv.value))
}

fn resource_attr_string(
    resource: &Option<opentelemetry_proto::tonic::resource::v1::Resource>,
    key: &str,
) -> Option<String> {
    resource
        .as_ref()
        .and_then(|r| kv_string(&r.attributes, key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use opentelemetry_proto::tonic::common::v1::any_value::Value;
    use opentelemetry_proto::tonic::common::v1::AnyValue;
    use opentelemetry_proto::tonic::resource::v1::Resource;
    use opentelemetry_proto::tonic::trace::v1::{ResourceSpans, ScopeSpans, Span, Status};

    fn kv(key: &str, value: &str) -> KeyValue {
        KeyValue {
            key: key.into(),
            value: Some(AnyValue {
                value: Some(Value::StringValue(value.into())),
            }),
            key_strindex: 0,
        }
    }

    fn sample_request() -> ExportTraceServiceRequest {
        ExportTraceServiceRequest {
            resource_spans: vec![ResourceSpans {
                resource: Some(Resource {
                    attributes: vec![kv("service.name", "test-svc")],
                    ..Default::default()
                }),
                scope_spans: vec![ScopeSpans {
                    spans: vec![Span {
                        trace_id: vec![1u8; 16],
                        // Distinct from nested_agent_request tool span (0x02…),
                        // which used to collide under ON CONFLICT(span_id).
                        span_id: vec![0xFEu8; 8],
                        name: "hello-db".into(),
                        start_time_unix_nano: 100,
                        end_time_unix_nano: 200,
                        attributes: vec![kv(semconv::attr::SPAN_KIND, "custom")],
                        status: Some(Status {
                            code: 1,
                            message: "ok".into(),
                        }),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }],
        }
    }

    fn nested_agent_request() -> ExportTraceServiceRequest {
        let trace_id = vec![0xABu8; 16];
        let agent_id = vec![0x01u8; 8];
        let tool_id = vec![0x02u8; 8];
        let llm_id = vec![0x03u8; 8];

        ExportTraceServiceRequest {
            resource_spans: vec![ResourceSpans {
                resource: Some(Resource {
                    attributes: vec![kv("service.name", "basic-agent")],
                    ..Default::default()
                }),
                scope_spans: vec![ScopeSpans {
                    spans: vec![
                        Span {
                            trace_id: trace_id.clone(),
                            span_id: agent_id.clone(),
                            name: "research_agent".into(),
                            start_time_unix_nano: 1_000,
                            end_time_unix_nano: 5_000,
                            attributes: vec![
                                kv(semconv::attr::SPAN_KIND, "agent"),
                                kv(semconv::attr::AGENT_NAME, "research_agent"),
                            ],
                            status: Some(Status {
                                code: 1,
                                message: String::new(),
                            }),
                            ..Default::default()
                        },
                        Span {
                            trace_id: trace_id.clone(),
                            span_id: tool_id.clone(),
                            parent_span_id: agent_id.clone(),
                            name: "lookup".into(),
                            start_time_unix_nano: 1_500,
                            end_time_unix_nano: 2_500,
                            attributes: vec![
                                kv(semconv::attr::SPAN_KIND, "tool"),
                                kv(semconv::attr::TOOL_NAME, "lookup"),
                            ],
                            status: Some(Status {
                                code: 1,
                                message: String::new(),
                            }),
                            ..Default::default()
                        },
                        Span {
                            trace_id: trace_id.clone(),
                            span_id: llm_id,
                            parent_span_id: agent_id,
                            name: "complete".into(),
                            start_time_unix_nano: 2_600,
                            end_time_unix_nano: 4_800,
                            attributes: vec![
                                kv(semconv::attr::SPAN_KIND, "llm"),
                                kv(
                                    semconv::attr::MESSAGES,
                                    r#"[{"role":"user","content":"hi"}]"#,
                                ),
                            ],
                            status: Some(Status {
                                code: 2,
                                message: "boom".into(),
                            }),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }],
                ..Default::default()
            }],
        }
    }

    #[test]
    fn migrate_and_ingest_span() {
        let db = Db::open_in_memory().unwrap();
        let n = db.ingest_export(&sample_request()).unwrap();
        assert_eq!(n, 1);
        assert_eq!(db.span_count().unwrap(), 1);

        let rows = db.list_recent_spans(10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "hello-db");
        assert_eq!(rows[0].debrix_kind.as_deref(), Some("custom"));
        assert_eq!(rows[0].service_name.as_deref(), Some("test-svc"));
    }

    #[test]
    fn reexport_does_not_increment_trace_or_span_analytics_counts() {
        let db = Db::open_in_memory().unwrap();
        db.configure_telemetry_identity(crate::telemetry_identity::TelemetryIdentityState::new(
            Some(uuid::Uuid::new_v4()),
        ));
        db.ingest_export(&sample_request()).unwrap();
        db.ingest_export(&sample_request()).unwrap();

        let rows = db.due_analytics(10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].event_name, "traces_recorded");
        assert_eq!(rows[0].trace_count, Some(1));
        assert_eq!(rows[0].span_count, Some(1));
        let traces = db.list_traces(10, TraceListFilter::default()).unwrap();
        assert_eq!(traces[0].span_count, 1);
    }

    #[test]
    fn migration_v10_installs_the_complete_branch_kernel_atomically() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn.lock().expect("db lock");
        let applied: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM schema_migrations WHERE version = 10",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(applied, 1);

        for table in [
            "failure_branches",
            "branch_boundary_rules",
            "branch_attempts",
            "branch_control_claims",
            "branch_occurrences",
            "branch_decisions",
            "branch_execution_snapshots",
            "branch_execution_payload_pins",
            "branch_assessments",
            "branch_findings",
        ] {
            let exists: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master \
                     WHERE type = 'table' AND name = ?1",
                    params![table],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(exists, 1, "missing schema-v10 table {table}");
        }
    }

    #[test]
    fn migration_v13_repairs_legacy_branch_attempts_without_prefix_cursor() {
        let path = std::env::temp_dir().join(format!(
            "debrix-v13-branch-prefix-repair-{}-{}.db",
            std::process::id(),
            crate::failures::generate_prefixed_id("test")
        ));
        let _ = std::fs::remove_file(&path);

        let db = Db::open(&path).unwrap();
        {
            let conn = db.conn.lock().expect("db lock");
            conn.execute("DELETE FROM schema_migrations WHERE version = 13", [])
                .unwrap();
            conn.execute_batch("ALTER TABLE branch_attempts DROP COLUMN prefix_cursor;")
                .unwrap();
            let missing: i64 = conn
                .query_row(
                    r#"
                    SELECT COUNT(*)
                    FROM pragma_table_info('branch_attempts')
                    WHERE name = 'prefix_cursor'
                    "#,
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(missing, 0);
        }
        drop(db);

        let repaired = Db::open(&path).unwrap();
        let conn = repaired.conn.lock().expect("db lock");
        let applied: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM schema_migrations WHERE version = 13",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(applied, 1);
        let column: (i64, String, i64) = conn
            .query_row(
                r#"
                SELECT "notnull", dflt_value, pk
                FROM pragma_table_info('branch_attempts')
                WHERE name = 'prefix_cursor'
                "#,
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(column, (1, "0".into(), 0));
        drop(conn);
        drop(repaired);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn migration_v14_repairs_legacy_branch_claim_status_constraint() {
        let path = std::env::temp_dir().join(format!(
            "debrix-v14-branch-claim-repair-{}-{}.db",
            std::process::id(),
            crate::failures::generate_prefixed_id("test")
        ));
        let _ = std::fs::remove_file(&path);

        let db = Db::open(&path).unwrap();
        {
            let conn = db.conn.lock().expect("db lock");
            conn.execute("DELETE FROM schema_migrations WHERE version = 14", [])
                .unwrap();
            conn.execute_batch(
                r#"
                DROP TABLE branch_control_claims;
                CREATE TABLE branch_control_claims (
                  id TEXT PRIMARY KEY,
                  attempt_id TEXT NOT NULL
                    REFERENCES branch_attempts(id) ON DELETE CASCADE,
                  request_id TEXT NOT NULL,
                  request_hash TEXT NOT NULL,
                  token_digest TEXT NOT NULL,
                  status TEXT NOT NULL CHECK (
                    status IN ('reserved', 'acknowledged', 'expired')
                  ),
                  expires_at TEXT NOT NULL,
                  acknowledged_at TEXT,
                  created_at TEXT NOT NULL,
                  CHECK (
                    (status = 'reserved' AND acknowledged_at IS NULL)
                    OR (status = 'acknowledged' AND acknowledged_at IS NOT NULL)
                    OR status = 'expired'
                  ),
                  UNIQUE (attempt_id, request_id)
                );
                CREATE INDEX idx_branch_control_claim_expiry
                  ON branch_control_claims(status, expires_at);
                "#,
            )
            .unwrap();
        }
        drop(db);

        let repaired = Db::open(&path).unwrap();
        let conn = repaired.conn.lock().expect("db lock");
        let applied: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM schema_migrations WHERE version = 14",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(applied, 1);
        let schema: String = conn
            .query_row(
                "SELECT sql FROM sqlite_master \
                 WHERE type = 'table' AND name = 'branch_control_claims'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(schema.contains("'consumed'"));
        drop(conn);
        drop(repaired);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn migration_v15_installs_durable_experiment_sessions_and_multi_breakpoints() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn.lock().expect("db lock");
        let applied: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM schema_migrations WHERE version = 15",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(applied, 1);

        let session_table: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master \
                 WHERE type = 'table' AND name = 'failure_experiment_sessions'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(session_table, 1);

        let single_selected_index: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master \
                 WHERE type = 'index' AND name = 'uq_branch_one_selected_rule'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(single_selected_index, 0);
    }

    #[test]
    fn migration_v16_persists_promoted_intervention_and_skip_counts() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn.lock().expect("db lock");
        let applied: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM schema_migrations WHERE version = 16",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(applied, 1);

        let columns = conn
            .prepare("PRAGMA table_info(failure_branches)")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(1))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert!(columns.contains(&"intervention_count".to_owned()));
        assert!(columns.contains(&"skipped_boundary_count".to_owned()));
    }

    #[test]
    fn file_connections_enforce_durability_and_create_verified_pre_migration_backup() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("debrix.db");
        let db = Db::open(&path).unwrap();
        {
            let conn = db.conn.lock().expect("db lock");
            let journal_mode: String = conn
                .query_row("PRAGMA journal_mode", [], |row| row.get(0))
                .unwrap();
            let foreign_keys: i64 = conn
                .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
                .unwrap();
            let synchronous: i64 = conn
                .query_row("PRAGMA synchronous", [], |row| row.get(0))
                .unwrap();
            assert_eq!(journal_mode, "wal");
            assert_eq!(foreign_keys, 1);
            assert_eq!(synchronous, 2);
            conn.execute_batch(
                "DROP INDEX idx_analytics_outbox_due;
                 DROP TABLE analytics_outbox;",
            )
            .unwrap();
            conn.execute("DELETE FROM schema_migrations WHERE version = 18", [])
                .unwrap();
        }
        drop(db);

        let reopened = Db::open(&path).unwrap();
        reopened.verify_integrity().unwrap();
        let backup = root
            .path()
            .join("recovery")
            .join("debrix-pre-migration-v17.db");
        assert!(backup.is_file());
        verify_database_file(&backup).unwrap();
        let backup_conn =
            Connection::open_with_flags(&backup, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let backup_version: i64 = backup_conn
            .query_row(
                "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(backup_version, 17);
    }

    #[test]
    fn empty_incomplete_and_future_database_generations_fail_closed() {
        let root = tempfile::tempdir().unwrap();

        let empty = root.path().join("empty.db");
        std::fs::write(&empty, []).unwrap();
        assert!(Db::open(&empty).is_err());
        assert_eq!(std::fs::metadata(&empty).unwrap().len(), 0);

        let incomplete = root.path().join("incomplete.db");
        let incomplete_conn = Connection::open(&incomplete).unwrap();
        incomplete_conn
            .execute(
                "CREATE TABLE interrupted_marker (id INTEGER PRIMARY KEY)",
                [],
            )
            .unwrap();
        drop(incomplete_conn);
        assert!(Db::open(&incomplete).is_err());
        let incomplete_conn = Connection::open(&incomplete).unwrap();
        let marker_exists: i64 = incomplete_conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type = 'table' AND name = 'interrupted_marker'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(marker_exists, 1);

        let future = root.path().join("future.db");
        let future_db = Db::open(&future).unwrap();
        {
            let conn = future_db.conn.lock().expect("db lock");
            conn.execute(
                "INSERT INTO schema_migrations (version) VALUES (?1)",
                params![LATEST_SCHEMA_VERSION + 1],
            )
            .unwrap();
        }
        drop(future_db);
        assert!(Db::open(&future).is_err());
        let future_conn = Connection::open(&future).unwrap();
        let future_version: i64 = future_conn
            .query_row("SELECT MAX(version) FROM schema_migrations", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(future_version, LATEST_SCHEMA_VERSION + 1);
    }

    #[test]
    fn verified_backup_rotation_replaces_interrupted_temp_and_retains_previous_generation() {
        let root = tempfile::tempdir().unwrap();
        let database = root.path().join("debrix.db");
        let destination = root.path().join("recovery").join("debrix-latest.db");
        let temporary = destination.with_extension("db.tmp");
        let previous = destination.with_extension("previous.db");
        let db = Db::open(&database).unwrap();

        db.create_verified_backup(&destination).unwrap();
        db.ingest_export(&sample_request()).unwrap();
        db.create_verified_backup(&destination).unwrap();
        assert!(previous.is_file());
        verify_database_file(&previous).unwrap();

        std::fs::write(&temporary, b"interrupted backup candidate").unwrap();
        db.create_verified_backup(&destination).unwrap();
        assert!(!temporary.exists());
        verify_database_file(&destination).unwrap();
        verify_database_file(&previous).unwrap();

        let latest =
            Connection::open_with_flags(&destination, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let spans: i64 = latest
            .query_row("SELECT COUNT(*) FROM spans", [], |row| row.get(0))
            .unwrap();
        assert_eq!(spans, 1);
    }

    #[test]
    fn list_traces_nested_and_failed_filter() {
        let db = Db::open_in_memory().unwrap();
        db.ingest_export(&sample_request()).unwrap();
        db.ingest_export(&nested_agent_request()).unwrap();

        let all = db.list_traces(10, TraceListFilter::default()).unwrap();
        assert_eq!(all.len(), 2);

        let failed = db
            .list_traces(
                10,
                TraceListFilter {
                    failed_only: true,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(failed.len(), 1);
        assert!(failed[0].has_error);
        assert_eq!(failed[0].agent_name.as_deref(), Some("research_agent"));
        assert_eq!(failed[0].span_count, 3);

        let by_agent = db
            .list_traces(
                10,
                TraceListFilter {
                    agent_name: Some("research".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(by_agent.len(), 1);
        assert_eq!(by_agent[0].agent_name.as_deref(), Some("research_agent"));
    }

    #[test]
    fn list_traces_time_range_all_is_unbounded() {
        // sample_request starts at 100ns; nested_agent_request at 1000ns.
        let db = Db::open_in_memory().unwrap();
        db.ingest_export(&sample_request()).unwrap();
        db.ingest_export(&nested_agent_request()).unwrap();

        let all = db.list_traces(10, TraceListFilter::default()).unwrap();
        assert_eq!(all.len(), 2, "null from/to must return every trace");

        let recent_only = db
            .list_traces(
                10,
                TraceListFilter {
                    from_ns: Some(500),
                    to_ns: None,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(recent_only.len(), 1);
        assert_eq!(recent_only[0].agent_name.as_deref(), Some("research_agent"));

        let early_only = db
            .list_traces(
                10,
                TraceListFilter {
                    from_ns: None,
                    to_ns: Some(200),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(early_only.len(), 1);
        assert_eq!(early_only[0].service_name.as_deref(), Some("test-svc"));

        let empty_window = db
            .list_traces(
                10,
                TraceListFilter {
                    from_ns: Some(10_000),
                    to_ns: Some(20_000),
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(empty_window.is_empty());
    }

    #[test]
    fn timeline_buckets_null_bounds_use_full_data_range() {
        let db = Db::open_in_memory().unwrap();
        db.ingest_export(&sample_request()).unwrap();
        db.ingest_export(&nested_agent_request()).unwrap();

        let buckets = db.timeline_buckets(None, None, 4).unwrap();
        assert_eq!(buckets.len(), 4);
        let total: i64 = buckets.iter().map(|b| b.count).sum();
        // sample (1 span) + nested (3 spans) — requires non-colliding span_ids
        assert_eq!(total, 4);
        assert!(buckets[0].start_ns <= 100);
        // Exclusive end must sit past the latest span start (2600).
        assert!(buckets[3].end_ns > 2_600);
    }

    #[test]
    fn list_spans_and_detail_for_nested_trace() {
        let db = Db::open_in_memory().unwrap();
        db.ingest_export(&nested_agent_request()).unwrap();

        let traces = db.list_traces(1, TraceListFilter::default()).unwrap();
        let trace_id = &traces[0].trace_id;

        let spans = db.list_spans_for_trace(trace_id).unwrap();
        assert_eq!(spans.len(), 3);
        assert_eq!(spans[0].name, "research_agent");
        assert_eq!(
            spans[1].parent_span_id.as_deref(),
            Some(spans[0].span_id.as_str())
        );
        assert_eq!(spans[2].debrix_kind.as_deref(), Some("llm"));
        assert_eq!(spans[2].status_code, STATUS_ERROR);

        let detail = db.get_span_detail(&spans[2].span_id).unwrap().unwrap();
        assert!(detail
            .attributes
            .iter()
            .any(|a| a.key == semconv::attr::MESSAGES && a.value.contains("hi")));
    }

    #[test]
    fn validate_where_rejects_dangerous_sql() {
        assert!(validate_where_clause("debrix_kind = 'tool'").is_ok());
        assert!(validate_where_clause("status_code = 2; DROP TABLE spans").is_err());
        assert!(validate_where_clause("1=1 DROP TABLE x").is_err());
        assert!(validate_where_clause("name = 'a' -- comment").is_err());
    }

    #[test]
    fn validate_readonly_select_allows_records() {
        assert!(
            validate_readonly_select("SELECT trace_id, name FROM records WHERE has_error = 1")
                .is_ok()
        );
        assert!(validate_readonly_select("DELETE FROM spans").is_err());
        assert!(validate_readonly_select("SELECT * FROM sqlite_master").is_err());
    }

    #[test]
    fn find_spans_and_manual_failed() {
        let db = Db::open_in_memory().unwrap();
        let req = nested_agent_request();
        db.ingest_export(&req).unwrap();
        let found = db
            .find_spans(
                10,
                FindSpansFilter {
                    span_name: Some("lookup".into()),
                    agent_name: None,
                    trace_id: None,
                    debrix_kind: None,
                    has_error: None,
                    from_ns: None,
                    to_ns: None,
                },
            )
            .unwrap();
        assert!(!found.is_empty());

        let traces = db.list_traces(10, TraceListFilter::default()).unwrap();
        let tid = &traces[0].trace_id;
        assert!(db.set_manual_failed(tid, true).unwrap());
        let failed = db
            .list_traces(
                10,
                TraceListFilter {
                    failed_only: true,
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(failed.iter().any(|t| t.trace_id == *tid && t.manual_failed));
    }

    #[test]
    fn query_records_where_filters_by_kind() {
        // Nested fixture only — sample_request shares a span_id byte pattern with the
        // nested tool span and would collide under ON CONFLICT(span_id).
        let db = Db::open_in_memory().unwrap();
        db.ingest_export(&nested_agent_request()).unwrap();

        let tools = db
            .query_records_where("debrix_kind = 'tool'", 10, None, None)
            .unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].agent_name.as_deref(), Some("research_agent"));
        assert_eq!(tools[0].span_count, 3);

        let errors = db
            .query_records_where("has_error = 1", 10, None, None)
            .unwrap();
        assert_eq!(errors.len(), 1);
        assert!(errors[0].has_error);

        // Nested spans start at 1000 / 1500 / 2600 — a high from_ns excludes them.
        let none = db
            .query_records_where("debrix_kind = 'tool'", 10, Some(10_000), None)
            .unwrap();
        assert!(none.is_empty());
        let unbounded = db
            .query_records_where("debrix_kind = 'tool'", 10, None, None)
            .unwrap();
        assert_eq!(unbounded.len(), 1);
    }

    #[test]
    fn timeline_buckets_counts_spans() {
        let db = Db::open_in_memory().unwrap();
        db.ingest_export(&nested_agent_request()).unwrap();
        let buckets = db.timeline_buckets(Some(0), Some(10_000), 4).unwrap();
        assert_eq!(buckets.len(), 4);
        let total: i64 = buckets.iter().map(|b| b.count).sum();
        assert_eq!(total, 3);
        let errors: i64 = buckets.iter().map(|b| b.error_count).sum();
        assert_eq!(errors, 1);
    }

    #[test]
    fn payload_index_and_memory_summary() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_payload(PayloadUpsert {
            sha256: "abc",
            path: "/tmp/abc.json.gz",
            bytes: 100,
            kind: Some("messages"),
            service_name: Some("basic-agent"),
            agent_name: Some("research_agent"),
            trace_id: Some("trace-1"),
        })
        .unwrap();
        db.upsert_payload(PayloadUpsert {
            sha256: "def",
            path: "/tmp/def.json.gz",
            bytes: 50,
            kind: Some("response"),
            service_name: Some("basic-agent"),
            agent_name: Some("research_agent"),
            trace_id: Some("trace-1"),
        })
        .unwrap();
        let summary = db.memory_summary(800, 1024).unwrap();
        assert_eq!(summary.total_payload_bytes, 150);
        assert_eq!(summary.payloads_disk_bytes, 800);
        assert_eq!(summary.total_payload_count, 2);
        assert_eq!(summary.agents.len(), 1);
        assert_eq!(summary.agents[0].agent_name, "research_agent");
        assert_eq!(summary.agents[0].conversation_count, 1);

        let convos = db.memory_conversations_for_agent("research_agent").unwrap();
        assert_eq!(convos.len(), 1);
        assert_eq!(convos[0].trace_id, "trace-1");
        assert_eq!(convos[0].agent_name.as_deref(), Some("research_agent"));
        assert_eq!(convos[0].payload_bytes, 150);

        db.delete_payload_rows(&["abc".into(), "def".into()])
            .unwrap();
        let summary2 = db.memory_summary(0, 1024).unwrap();
        assert_eq!(summary2.total_payload_count, 0);
    }

    #[test]
    fn delete_agent_removes_payloads_and_traces() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_payload(PayloadUpsert {
            sha256: "sha-a",
            path: "/tmp/a.json.gz",
            bytes: 100,
            kind: Some("messages"),
            service_name: Some("svc"),
            agent_name: Some("agent_x"),
            trace_id: Some("trace-a"),
        })
        .unwrap();
        db.upsert_payload(PayloadUpsert {
            sha256: "sha-b",
            path: "/tmp/b.json.gz",
            bytes: 50,
            kind: Some("messages"),
            service_name: Some("svc"),
            agent_name: Some("agent_y"),
            trace_id: Some("trace-b"),
        })
        .unwrap();

        let shas = db.list_payload_shas_for_agent("agent_x").unwrap();
        assert_eq!(shas, vec!["sha-a".to_string()]);

        let orphans = db.delete_agent("agent_x").unwrap();
        assert_eq!(orphans, vec!["sha-a".to_string()]);
        assert!(db
            .list_payload_shas_for_agent("agent_x")
            .unwrap()
            .is_empty());
        assert_eq!(db.list_payload_shas_for_agent("agent_y").unwrap().len(), 1);

        let summary = db.memory_summary(0, 0).unwrap();
        assert_eq!(summary.agents.len(), 1);
        assert_eq!(summary.agents[0].agent_name, "agent_y");
    }

    #[test]
    fn identical_payloads_across_runs_are_separate_conversations() {
        let db = Db::open_in_memory().unwrap();
        // Same content hash uploaded for two different traces (content-addressed dedupe).
        db.upsert_payload(PayloadUpsert {
            sha256: "same-msg",
            path: "/tmp/same-msg.json.gz",
            bytes: 100,
            kind: Some("messages"),
            service_name: Some("basic-agent"),
            agent_name: Some("research_agent"),
            trace_id: Some("trace-run-1"),
        })
        .unwrap();
        db.upsert_payload(PayloadUpsert {
            sha256: "same-msg",
            path: "/tmp/same-msg.json.gz",
            bytes: 100,
            kind: Some("messages"),
            service_name: Some("basic-agent"),
            agent_name: Some("research_agent"),
            trace_id: Some("trace-run-2"),
        })
        .unwrap();
        db.upsert_payload(PayloadUpsert {
            sha256: "same-resp",
            path: "/tmp/same-resp.json.gz",
            bytes: 50,
            kind: Some("response"),
            service_name: Some("basic-agent"),
            agent_name: Some("research_agent"),
            trace_id: Some("trace-run-1"),
        })
        .unwrap();
        db.upsert_payload(PayloadUpsert {
            sha256: "same-resp",
            path: "/tmp/same-resp.json.gz",
            bytes: 50,
            kind: Some("response"),
            service_name: Some("basic-agent"),
            agent_name: Some("research_agent"),
            trace_id: Some("trace-run-2"),
        })
        .unwrap();

        // Only 2 unique blobs on disk / in payloads index.
        let summary = db.memory_summary(200, 0).unwrap();
        assert_eq!(summary.total_payload_count, 2);
        assert_eq!(summary.agents.len(), 1);
        assert_eq!(summary.agents[0].conversation_count, 2);

        let convos = db.memory_conversations_for_agent("research_agent").unwrap();
        assert_eq!(convos.len(), 2);
        let ids: Vec<_> = convos.iter().map(|c| c.trace_id.as_str()).collect();
        assert!(ids.contains(&"trace-run-1"));
        assert!(ids.contains(&"trace-run-2"));

        // Deleting one conversation must not remove the shared blob while the other refs it.
        let orphans = db.unlink_payloads_for_trace("trace-run-1").unwrap();
        assert!(orphans.is_empty());
        assert_eq!(
            db.memory_conversations_for_agent("research_agent")
                .unwrap()
                .len(),
            1
        );
        assert_eq!(db.memory_summary(200, 0).unwrap().total_payload_count, 2);

        let orphans2 = db.unlink_payloads_for_trace("trace-run-2").unwrap();
        assert_eq!(orphans2.len(), 2);
        assert_eq!(db.memory_summary(0, 0).unwrap().total_payload_count, 0);
    }

    fn replay_source_request() -> ExportTraceServiceRequest {
        let trace_id = vec![0xCDu8; 16];
        let agent_id = vec![0x11u8; 8];
        let tool_a = vec![0x12u8; 8];
        let tool_b = vec![0x13u8; 8];
        ExportTraceServiceRequest {
            resource_spans: vec![ResourceSpans {
                resource: Some(Resource {
                    attributes: vec![kv("service.name", "basic-agent")],
                    ..Default::default()
                }),
                scope_spans: vec![ScopeSpans {
                    spans: vec![
                        Span {
                            trace_id: trace_id.clone(),
                            span_id: agent_id.clone(),
                            name: "replay_agent".into(),
                            start_time_unix_nano: 1_000,
                            end_time_unix_nano: 5_000,
                            attributes: vec![
                                kv(semconv::attr::SPAN_KIND, "agent"),
                                kv(semconv::attr::AGENT_NAME, "replay_agent"),
                            ],
                            ..Default::default()
                        },
                        Span {
                            trace_id: trace_id.clone(),
                            span_id: tool_a,
                            parent_span_id: agent_id.clone(),
                            name: "lookup".into(),
                            start_time_unix_nano: 1_500,
                            end_time_unix_nano: 2_000,
                            attributes: vec![
                                kv(semconv::attr::SPAN_KIND, "tool"),
                                kv(semconv::attr::TOOL_NAME, "lookup"),
                                kv(semconv::attr::REPLAY_OUTPUT, r#""fact-a""#),
                                kv(semconv::attr::REPLAY_SEQUENCE_INDEX, "0"),
                            ],
                            ..Default::default()
                        },
                        Span {
                            trace_id: trace_id.clone(),
                            span_id: tool_b,
                            parent_span_id: agent_id,
                            name: "lookup".into(),
                            start_time_unix_nano: 2_100,
                            end_time_unix_nano: 2_500,
                            attributes: vec![
                                kv(semconv::attr::SPAN_KIND, "tool"),
                                kv(semconv::attr::TOOL_NAME, "lookup"),
                                kv(semconv::attr::REPLAY_OUTPUT, r#""fact-b""#),
                                kv(semconv::attr::REPLAY_SEQUENCE_INDEX, "1"),
                            ],
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }],
                ..Default::default()
            }],
        }
    }

    #[test]
    fn replay_session_fifo_and_priority() {
        let db = Db::open_in_memory().unwrap();
        db.ingest_export(&replay_source_request()).unwrap();
        let trace_id = hex::encode(vec![0xCDu8; 16]);

        assert!(db.trace_has_replay_tape(&trace_id).unwrap());
        let session = db
            .start_replay_session(&trace_id, "tools_only", None, None)
            .unwrap();
        assert_eq!(session.status, "armed");
        assert_eq!(session.tape_len, 2);
        assert_eq!(session.agent_name.as_deref(), Some("replay_agent"));

        match db.try_consume_replay("tool", "lookup", None).unwrap() {
            ReplayConsume::Replay(first) => assert_eq!(first, r#""fact-a""#),
            other => panic!("unexpected: {other:?}"),
        }
        let running = db.get_active_replay_session().unwrap().unwrap();
        assert_eq!(running.status, "running");
        assert_eq!(running.consumed, 1);

        match db.try_consume_replay("tool", "lookup", None).unwrap() {
            ReplayConsume::Replay(second) => assert_eq!(second, r#""fact-b""#),
            other => panic!("unexpected: {other:?}"),
        }
        assert!(db.get_active_replay_session().unwrap().is_none());
        let done = db.get_replay_session(&session.id).unwrap().unwrap();
        assert_eq!(done.status, "completed");
        assert_eq!(done.consumed, 2);
    }

    fn replay_llm_source_request() -> ExportTraceServiceRequest {
        let trace_id = vec![0xEEu8; 16];
        let agent_id = vec![0x21u8; 8];
        let llm0 = vec![0x22u8; 8];
        let llm1 = vec![0x23u8; 8];
        let llm2 = vec![0x24u8; 8];
        ExportTraceServiceRequest {
            resource_spans: vec![ResourceSpans {
                resource: Some(Resource {
                    attributes: vec![kv("service.name", "basic-agent")],
                    ..Default::default()
                }),
                scope_spans: vec![ScopeSpans {
                    spans: vec![
                        Span {
                            trace_id: trace_id.clone(),
                            span_id: agent_id.clone(),
                            name: "multi_llm".into(),
                            start_time_unix_nano: 1_000,
                            end_time_unix_nano: 9_000,
                            attributes: vec![
                                kv(semconv::attr::SPAN_KIND, "agent"),
                                kv(semconv::attr::AGENT_NAME, "multi_llm"),
                            ],
                            ..Default::default()
                        },
                        Span {
                            trace_id: trace_id.clone(),
                            span_id: llm0,
                            parent_span_id: agent_id.clone(),
                            name: "complete".into(),
                            start_time_unix_nano: 2_000,
                            end_time_unix_nano: 3_000,
                            attributes: vec![
                                kv(semconv::attr::SPAN_KIND, "llm"),
                                kv(
                                    semconv::attr::REPLAY_OUTPUT,
                                    r#"{"content":"one","model":"t"}"#,
                                ),
                                kv(semconv::attr::REPLAY_SEQUENCE_INDEX, "0"),
                            ],
                            ..Default::default()
                        },
                        Span {
                            trace_id: trace_id.clone(),
                            span_id: llm1,
                            parent_span_id: agent_id.clone(),
                            name: "complete".into(),
                            start_time_unix_nano: 4_000,
                            end_time_unix_nano: 5_000,
                            attributes: vec![
                                kv(semconv::attr::SPAN_KIND, "llm"),
                                kv(
                                    semconv::attr::REPLAY_OUTPUT,
                                    r#"{"content":"two","model":"t"}"#,
                                ),
                                kv(semconv::attr::REPLAY_SEQUENCE_INDEX, "1"),
                            ],
                            ..Default::default()
                        },
                        Span {
                            trace_id: trace_id.clone(),
                            span_id: llm2,
                            parent_span_id: agent_id,
                            name: "complete".into(),
                            start_time_unix_nano: 6_000,
                            end_time_unix_nano: 7_000,
                            attributes: vec![
                                kv(semconv::attr::SPAN_KIND, "llm"),
                                kv(
                                    semconv::attr::REPLAY_OUTPUT,
                                    r#"{"content":"three","model":"t"}"#,
                                ),
                                kv(semconv::attr::REPLAY_SEQUENCE_INDEX, "2"),
                            ],
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }],
                ..Default::default()
            }],
        }
    }

    #[test]
    fn replay_llm_selective_passthrough_advances_cursor() {
        let db = Db::open_in_memory().unwrap();
        db.ingest_export(&replay_llm_source_request()).unwrap();
        let trace_id = hex::encode(vec![0xEEu8; 16]);
        let llm0 = hex::encode(vec![0x22u8; 8]);
        let llm2 = hex::encode(vec![0x24u8; 8]);

        // Also need a tool span for tools_only base — with_llm requires tools OR we allow llm-only?
        // Plan: with_llm needs tools from build — currently tools_only empty fails.
        // Our build includes tools+mcp+llm; if only llm, tape is non-empty. Good.

        let session = db
            .start_replay_session(&trace_id, "with_llm", Some(vec![llm0, llm2]), None)
            .unwrap();
        assert_eq!(session.llm_total, 3);
        assert_eq!(session.llm_pinned, 2);

        match db.try_consume_replay("llm", "complete", None).unwrap() {
            ReplayConsume::Replay(s) => assert!(s.contains("one")),
            other => panic!("expected replay one: {other:?}"),
        }
        match db.try_consume_replay("llm", "complete", None).unwrap() {
            ReplayConsume::Passthrough => {}
            other => panic!("expected passthrough for middle: {other:?}"),
        }
        match db.try_consume_replay("llm", "complete", None).unwrap() {
            ReplayConsume::Replay(s) => assert!(s.contains("three")),
            other => panic!("expected replay three: {other:?}"),
        }
        assert!(db.get_active_replay_session().unwrap().is_none());
    }
}
