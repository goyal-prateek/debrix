//! SQLite storage for ingested OTLP traces.
//!
//! Schema: `traces`, `spans`, `attributes`, `events`. Migrations run on open.

use std::path::Path;
use std::sync::{Arc, Mutex};

use opentelemetry_proto::tonic::collector::trace::v1::ExportTraceServiceRequest;
use opentelemetry_proto::tonic::common::v1::any_value::Value as AnyValueKind;
use opentelemetry_proto::tonic::common::v1::{AnyValue, KeyValue};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::semconv;

/// OTel StatusCode::Error (proto enum value).
const STATUS_ERROR: i32 = 2;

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

#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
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
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).ok();
        }
        let conn = Connection::open(path)?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.migrate()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self, rusqlite::Error> {
        let conn = Connection::open_in_memory()?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&self) -> Result<(), rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        conn.execute_batch(MIGRATION_V1)?;
        let applied: Option<i64> = conn
            .query_row(
                "SELECT version FROM schema_migrations WHERE version = 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if applied.is_none() {
            conn.execute("INSERT INTO schema_migrations (version) VALUES (1)", [])?;
        }
        conn.execute_batch(RECORDS_VIEW)?;
        println!("[debrix/db] migrations ok (v1 + records view)");
        Ok(())
    }

    /// Insert all spans from an OTLP export request. Returns number of spans written.
    pub fn ingest_export(&self, request: &ExportTraceServiceRequest) -> Result<u64, rusqlite::Error> {
        let mut conn = self.conn.lock().expect("db lock");
        let tx = conn.transaction()?;
        let mut written = 0u64;

        for resource_spans in &request.resource_spans {
            let service_name = resource_attr_string(&resource_spans.resource, "service.name");

            for scope_spans in &resource_spans.scope_spans {
                for span in &scope_spans.spans {
                    let trace_id = bytes_to_hex(&span.trace_id);
                    let span_id = bytes_to_hex(&span.span_id);
                    if trace_id.is_empty() || span_id.is_empty() {
                        continue;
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
                        VALUES (?1, ?2, ?3, ?4, 1)
                        ON CONFLICT(trace_id) DO UPDATE SET
                          service_name = COALESCE(excluded.service_name, traces.service_name),
                          started_at_ns = CASE
                            WHEN traces.started_at_ns IS NULL OR excluded.started_at_ns < traces.started_at_ns
                            THEN excluded.started_at_ns ELSE traces.started_at_ns END,
                          ended_at_ns = CASE
                            WHEN traces.ended_at_ns IS NULL OR excluded.ended_at_ns > traces.ended_at_ns
                            THEN excluded.ended_at_ns ELSE traces.ended_at_ns END,
                          span_count = traces.span_count + 1
                        "#,
                        params![
                            trace_id,
                            service_name,
                            span.start_time_unix_nano as i64,
                            span.end_time_unix_nano as i64,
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

                    // Replace attributes / events for this span (idempotent re-export)
                    tx.execute("DELETE FROM attributes WHERE span_id = ?1", params![span_id])?;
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
                            params![
                                span_id,
                                event.name,
                                event.time_unix_nano as i64,
                                attrs_json,
                            ],
                        )?;
                    }

                    written += 1;
                }
            }
        }

        tx.commit()?;
        Ok(written)
    }

    pub fn list_recent_spans(&self, limit: i64) -> Result<Vec<SpanRow>, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare(
            r#"
            SELECT span_id, trace_id, parent_span_id, name, debrix_kind, status_code,
                   status_message, start_time_unix_nano, end_time_unix_nano, service_name
            FROM spans
            ORDER BY start_time_unix_nano DESC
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
              EXISTS (
                SELECT 1 FROM spans s
                WHERE s.trace_id = t.trace_id AND s.status_code = ?2
              ) AS has_error
            FROM traces t
            WHERE
              (?3 = 0 OR EXISTS (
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
                })
            },
        )?;
        rows.collect()
    }

    pub fn list_spans_for_trace(&self, trace_id: &str) -> Result<Vec<SpanRow>, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare(
            r#"
            SELECT span_id, trace_id, parent_span_id, name, debrix_kind, status_code,
                   status_message, start_time_unix_nano, end_time_unix_nano, service_name
            FROM spans
            WHERE trace_id = ?1
            ORDER BY start_time_unix_nano ASC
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
                SELECT span_id, trace_id, parent_span_id, name, debrix_kind, status_code,
                       status_message, start_time_unix_nano, end_time_unix_nano, service_name
                FROM spans
                WHERE span_id = ?1
                "#,
                params![span_id],
                map_span_row,
            )
            .optional()?;

        let Some(span) = span else {
            return Ok(None);
        };

        let mut attr_stmt = conn.prepare(
            "SELECT key, value FROM attributes WHERE span_id = ?1 ORDER BY id ASC",
        )?;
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
              EXISTS (
                SELECT 1 FROM spans s
                WHERE s.trace_id = t.trace_id AND s.status_code = {status_error}
              ) AS has_error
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
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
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
        let range_end = to_ns.unwrap_or_else(|| max_start.max(min_start + 1));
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
    })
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
                        span_id: vec![2u8; 8],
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
    fn list_traces_nested_and_failed_filter() {
        let db = Db::open_in_memory().unwrap();
        db.ingest_export(&sample_request()).unwrap();
        db.ingest_export(&nested_agent_request()).unwrap();

        let all = db
            .list_traces(10, TraceListFilter::default())
            .unwrap();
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
    fn list_spans_and_detail_for_nested_trace() {
        let db = Db::open_in_memory().unwrap();
        db.ingest_export(&nested_agent_request()).unwrap();

        let traces = db
            .list_traces(1, TraceListFilter::default())
            .unwrap();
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
        assert!(
            detail
                .attributes
                .iter()
                .any(|a| a.key == semconv::attr::MESSAGES && a.value.contains("hi"))
        );
    }

    #[test]
    fn validate_where_rejects_dangerous_sql() {
        assert!(validate_where_clause("debrix_kind = 'tool'").is_ok());
        assert!(validate_where_clause("status_code = 2; DROP TABLE spans").is_err());
        assert!(validate_where_clause("1=1 DROP TABLE x").is_err());
        assert!(validate_where_clause("name = 'a' -- comment").is_err());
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
}
