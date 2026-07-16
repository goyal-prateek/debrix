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
    pub start_time_unix_nano: i64,
    pub end_time_unix_nano: i64,
    pub service_name: Option<String>,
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
        println!("[debrix/db] migrations ok (v1)");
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
                   start_time_unix_nano, end_time_unix_nano, service_name
            FROM spans
            ORDER BY start_time_unix_nano DESC
            LIMIT ?1
            "#,
        )?;
        let rows = stmt.query_map(params![limit], |row| {
            Ok(SpanRow {
                span_id: row.get(0)?,
                trace_id: row.get(1)?,
                parent_span_id: row.get(2)?,
                name: row.get(3)?,
                debrix_kind: row.get(4)?,
                status_code: row.get(5)?,
                start_time_unix_nano: row.get(6)?,
                end_time_unix_nano: row.get(7)?,
                service_name: row.get(8)?,
            })
        })?;
        rows.collect()
    }

    pub fn span_count(&self) -> Result<i64, rusqlite::Error> {
        let conn = self.conn.lock().expect("db lock");
        conn.query_row("SELECT COUNT(*) FROM spans", [], |row| row.get(0))
    }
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
    use opentelemetry_proto::tonic::trace::v1::{ResourceSpans, ScopeSpans, Span, Status};
    use opentelemetry_proto::tonic::resource::v1::Resource;

    fn sample_request() -> ExportTraceServiceRequest {
        ExportTraceServiceRequest {
            resource_spans: vec![ResourceSpans {
                resource: Some(Resource {
                    attributes: vec![KeyValue {
                        key: "service.name".into(),
                        value: Some(AnyValue {
                            value: Some(Value::StringValue("test-svc".into())),
                        }),
                        key_strindex: 0,
                    }],
                    ..Default::default()
                }),
                scope_spans: vec![ScopeSpans {
                    spans: vec![Span {
                        trace_id: vec![1u8; 16],
                        span_id: vec![2u8; 8],
                        name: "hello-db".into(),
                        start_time_unix_nano: 100,
                        end_time_unix_nano: 200,
                        attributes: vec![KeyValue {
                            key: semconv::attr::SPAN_KIND.into(),
                            value: Some(AnyValue {
                                value: Some(Value::StringValue("custom".into())),
                            }),
                            key_strindex: 0,
                        }],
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
}
