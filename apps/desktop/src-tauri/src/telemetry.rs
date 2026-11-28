//! Default-on, privacy-bounded product analytics with a durable SQLite outbox.
//!
//! Callers select closed enums only. Trace/span IDs, prompts, payloads, URLs,
//! paths, and free-form errors have no representation in this contract.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use reqwest::{redirect::Policy, Client, StatusCode};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::db::analytics::{AnalyticsEvent, AnalyticsEventName, AnalyticsOutboxRow};
use crate::db::Db;
use crate::settings::load_settings;
use crate::telemetry_identity::TelemetryIdentityState;

const POSTHOG_CAPTURE_URL: &str = "https://us.i.posthog.com/capture/";
const ANALYTICS_WAKE_CAPACITY: usize = 8;
const MAX_ENVELOPE_BYTES: usize = 4_096;
const PRODUCT_ANALYTICS_TOKEN: Option<&str> = option_env!("DEBRIX_POSTHOG_PROJECT_TOKEN");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ProductAnalyticsEventName {
    AppOpened,
    AuthCompleted,
    UpdatePrompted,
    UpdateInstalled,
    DiagnosticsExported,
}

impl ProductAnalyticsEventName {
    fn outbox_name(self) -> AnalyticsEventName {
        match self {
            Self::AppOpened => AnalyticsEventName::AppOpened,
            Self::AuthCompleted => AnalyticsEventName::AuthCompleted,
            Self::UpdatePrompted => AnalyticsEventName::UpdatePrompted,
            Self::UpdateInstalled => AnalyticsEventName::UpdateInstalled,
            Self::DiagnosticsExported => AnalyticsEventName::DiagnosticsExported,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AnalyticsRoute {
    Failures,
    Traces,
    ToolMocks,
    Connections,
    Appearance,
    DataCapture,
    Privacy,
    Auth,
    Update,
    Diagnostics,
    Recovery,
}

impl AnalyticsRoute {
    fn as_property(self) -> &'static str {
        match self {
            Self::Failures => "failures",
            Self::Traces => "traces",
            Self::ToolMocks => "tool_mocks",
            Self::Connections => "connections",
            Self::Appearance => "appearance",
            Self::DataCapture => "data_capture",
            Self::Privacy => "privacy",
            Self::Auth => "auth",
            Self::Update => "update",
            Self::Diagnostics => "diagnostics",
            Self::Recovery => "recovery",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AnalyticsOutcome {
    Succeeded,
    Failed,
    Cancelled,
    Skipped,
    Blocked,
}

impl AnalyticsOutcome {
    fn as_property(self) -> &'static str {
        match self {
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Skipped => "skipped",
            Self::Blocked => "blocked",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DurationBucket {
    UnderOneSecond,
    UnderTenSeconds,
    UnderOneMinute,
    UnderFiveMinutes,
    FiveMinutesOrMore,
}

impl DurationBucket {
    fn as_property(self) -> &'static str {
        match self {
            Self::UnderOneSecond => "under_1s",
            Self::UnderTenSeconds => "under_10s",
            Self::UnderOneMinute => "under_1m",
            Self::UnderFiveMinutes => "under_5m",
            Self::FiveMinutesOrMore => "5m_or_more",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CountBucket {
    Zero,
    One,
    TwoToFive,
    SixToTwenty,
    TwentyOneOrMore,
}

impl CountBucket {
    fn as_property(self) -> &'static str {
        match self {
            Self::Zero => "zero",
            Self::One => "one",
            Self::TwoToFive => "two_to_five",
            Self::SixToTwenty => "six_to_twenty",
            Self::TwentyOneOrMore => "twenty_one_or_more",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CaptureProductEventInput {
    pub event: ProductAnalyticsEventName,
    #[serde(default)]
    pub route: Option<AnalyticsRoute>,
    #[serde(default)]
    pub outcome: Option<AnalyticsOutcome>,
    #[serde(default)]
    pub duration_bucket: Option<DurationBucket>,
    #[serde(default)]
    pub count_bucket: Option<CountBucket>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CaptureDisposition {
    Queued,
    NotConsented,
    ProviderDisabled,
    QueueFull,
}

#[derive(Debug, Clone, Serialize)]
struct AnalyticsProperties {
    distinct_id: String,
    #[serde(rename = "$insert_id")]
    insert_id: String,
    #[serde(rename = "$process_person_profile")]
    process_person_profile: bool,
    #[serde(rename = "$geoip_disable")]
    geoip_disable: bool,
    #[serde(rename = "$time")]
    occurred_at: String,
    app_version: &'static str,
    os_family: &'static str,
    release_channel: &'static str,
    unattributed_installation: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    failure_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    actor_channel: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    manual_failure_marking: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    trace_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    span_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    attempt_ordinal: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    outcome: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    duration_bucket: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    route: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    count_bucket: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct AnalyticsEnvelope {
    event: String,
    properties: AnalyticsProperties,
}

impl From<AnalyticsOutboxRow> for AnalyticsEnvelope {
    fn from(row: AnalyticsOutboxRow) -> Self {
        Self {
            event: row.event_name,
            properties: AnalyticsProperties {
                distinct_id: row.distinct_id,
                insert_id: row.event_id,
                process_person_profile: row.attribution_kind == "account",
                geoip_disable: true,
                occurred_at: row.occurred_at,
                app_version: env!("CARGO_PKG_VERSION"),
                os_family: "macos",
                release_channel: "community",
                unattributed_installation: row.attribution_kind == "installation",
                failure_id: row.failure_id,
                actor_channel: row.actor_channel,
                manual_failure_marking: row.manual_failure_marking,
                trace_count: row.trace_count,
                span_count: row.span_count,
                attempt_ordinal: row.attempt_ordinal,
                outcome: row.outcome,
                duration_bucket: row.duration_bucket,
                route: row.route,
                count_bucket: row.count_bucket,
            },
        }
    }
}

impl AnalyticsEnvelope {
    fn validate_size(&self) -> Result<(), TransportError> {
        let bytes = serde_json::to_vec(self).map_err(|_| TransportError::provider())?;
        if bytes.len() > MAX_ENVELOPE_BYTES {
            return Err(TransportError::provider());
        }
        Ok(())
    }
}

#[derive(Debug, Serialize)]
struct PosthogCaptureRequest<'a, T> {
    api_key: &'a str,
    event: &'a str,
    properties: &'a T,
}

#[derive(Debug, Serialize)]
struct IdentifyProperties<'a> {
    distinct_id: &'a str,
    #[serde(rename = "$process_person_profile")]
    process_person_profile: bool,
    #[serde(rename = "$geoip_disable")]
    geoip_disable: bool,
    #[serde(rename = "$set_once")]
    set_once: IdentifySetOnce<'a>,
}

#[derive(Debug, Serialize)]
struct IdentifySetOnce<'a> {
    email: &'a str,
}

#[derive(Debug, Clone, Copy)]
struct TransportError {
    code: &'static str,
}

impl TransportError {
    fn transport() -> Self {
        Self { code: "transport" }
    }

    fn rate_limited() -> Self {
        Self {
            code: "rate_limited",
        }
    }

    fn provider() -> Self {
        Self { code: "provider" }
    }
}

#[async_trait]
trait AnalyticsTransport: Send + Sync {
    async fn send(&self, envelope: &AnalyticsEnvelope) -> Result<(), TransportError>;
    async fn identify(&self, account_id: &str, email: &str) -> Result<(), TransportError>;
}

struct PosthogTransport {
    client: Client,
    project_token: String,
}

impl PosthogTransport {
    fn from_build_configuration() -> Option<Self> {
        let project_token = PRODUCT_ANALYTICS_TOKEN?.trim();
        if !valid_project_token(project_token) {
            return None;
        }
        let client = Client::builder()
            .https_only(true)
            .redirect(Policy::none())
            .timeout(Duration::from_secs(5))
            .build()
            .ok()?;
        Some(Self {
            client,
            project_token: project_token.to_owned(),
        })
    }

    async fn post<T: Serialize + Sync>(
        &self,
        event: &str,
        properties: &T,
    ) -> Result<(), TransportError> {
        let response = self
            .client
            .post(POSTHOG_CAPTURE_URL)
            .json(&PosthogCaptureRequest {
                api_key: &self.project_token,
                event,
                properties,
            })
            .send()
            .await
            .map_err(|_| TransportError::transport())?;
        if response.status().is_success() {
            Ok(())
        } else if response.status() == StatusCode::TOO_MANY_REQUESTS {
            Err(TransportError::rate_limited())
        } else {
            Err(TransportError::provider())
        }
    }
}

#[async_trait]
impl AnalyticsTransport for PosthogTransport {
    async fn send(&self, envelope: &AnalyticsEnvelope) -> Result<(), TransportError> {
        envelope.validate_size()?;
        self.post(&envelope.event, &envelope.properties).await
    }

    async fn identify(&self, account_id: &str, email: &str) -> Result<(), TransportError> {
        self.post(
            "$identify",
            &IdentifyProperties {
                distinct_id: account_id,
                process_person_profile: true,
                geoip_disable: true,
                set_once: IdentifySetOnce { email },
            },
        )
        .await
    }
}

fn valid_project_token(value: &str) -> bool {
    (16..=128).contains(&value.len())
        && value.starts_with("phc_")
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

#[derive(Clone)]
pub struct ProductAnalyticsState {
    wake: Option<mpsc::Sender<()>>,
    data_dir: PathBuf,
    db: Db,
    session_id: Uuid,
    opened_failures: Arc<Mutex<HashSet<String>>>,
}

impl ProductAnalyticsState {
    pub fn production(data_dir: PathBuf, db: Db, identity: TelemetryIdentityState) -> Self {
        let transport = identity
            .snapshot()
            .distinct_id()
            .and_then(|_| PosthogTransport::from_build_configuration());
        let Some(transport) = transport else {
            return Self {
                wake: None,
                data_dir,
                db,
                session_id: Uuid::new_v4(),
                opened_failures: Arc::new(Mutex::new(HashSet::new())),
            };
        };
        Self::with_transport(data_dir, db, identity, Arc::new(transport))
    }

    fn with_transport(
        data_dir: PathBuf,
        db: Db,
        identity: TelemetryIdentityState,
        transport: Arc<dyn AnalyticsTransport>,
    ) -> Self {
        let (wake, mut receiver) = mpsc::channel::<()>(ANALYTICS_WAKE_CAPACITY);
        let worker_data_dir = data_dir.clone();
        let worker_db = db.clone();
        tauri::async_runtime::spawn(async move {
            let mut identified_accounts = HashSet::new();
            loop {
                drain_outbox(
                    &worker_data_dir,
                    &worker_db,
                    &identity,
                    transport.as_ref(),
                    &mut identified_accounts,
                )
                .await;
                tokio::select! {
                    value = receiver.recv() => {
                        if value.is_none() { break; }
                    }
                    _ = tokio::time::sleep(Duration::from_secs(2)) => {}
                }
            }
        });
        let state = Self {
            wake: Some(wake),
            data_dir,
            db,
            session_id: Uuid::new_v4(),
            opened_failures: Arc::new(Mutex::new(HashSet::new())),
        };
        state.wake_worker();
        state
    }

    pub fn capture(&self, input: CaptureProductEventInput) -> CaptureDisposition {
        if !load_settings(&self.data_dir).product_analytics_enabled {
            let _ = self.db.purge_analytics();
            return CaptureDisposition::NotConsented;
        }
        let mut event = AnalyticsEvent::new(input.event.outbox_name(), Uuid::new_v4().to_string());
        event.route = input.route.map(AnalyticsRoute::as_property);
        event.outcome = input.outcome.map(AnalyticsOutcome::as_property);
        event.duration_bucket = input.duration_bucket.map(DurationBucket::as_property);
        event.count_bucket = input.count_bucket.map(CountBucket::as_property);
        match self.db.enqueue_analytics(event) {
            Ok(true) => {
                self.wake_worker();
                if self.wake.is_some() {
                    CaptureDisposition::Queued
                } else {
                    CaptureDisposition::ProviderDisabled
                }
            }
            Ok(false) | Err(_) => CaptureDisposition::QueueFull,
        }
    }

    pub fn wake_worker(&self) {
        if let Some(wake) = &self.wake {
            let _ = wake.try_send(());
        }
    }

    pub fn failure_opened(&self, failure_id: &str) -> CaptureDisposition {
        if !load_settings(&self.data_dir).product_analytics_enabled {
            return CaptureDisposition::NotConsented;
        }
        let mut opened = self
            .opened_failures
            .lock()
            .expect("opened Failure analytics lock poisoned");
        if !opened.insert(failure_id.to_string()) {
            return CaptureDisposition::Queued;
        }
        let mut event = AnalyticsEvent::new(
            AnalyticsEventName::FailureOpened,
            format!("{}:{failure_id}", self.session_id),
        );
        event.failure_id = Some(failure_id.to_string());
        event.actor_channel = Some("desktop");
        event.route = Some("failures");
        match self.db.enqueue_analytics(event) {
            Ok(true) => {
                drop(opened);
                self.wake_worker();
                CaptureDisposition::Queued
            }
            Ok(false) | Err(_) => {
                opened.remove(failure_id);
                CaptureDisposition::QueueFull
            }
        }
    }
}

async fn drain_outbox(
    data_dir: &Path,
    db: &Db,
    identity: &TelemetryIdentityState,
    transport: &dyn AnalyticsTransport,
    identified_accounts: &mut HashSet<String>,
) {
    if !load_settings(data_dir).product_analytics_enabled {
        let _ = db.purge_analytics();
        return;
    }
    // An identity-free community build must not send a prior Gate install's queue.
    if identity.snapshot().distinct_id().is_none() {
        return;
    }
    let Ok(rows) = db.due_analytics(64) else {
        return;
    };
    for row in rows {
        if !load_settings(data_dir).product_analytics_enabled {
            let _ = db.purge_analytics();
            return;
        }
        if row.attribution_kind == "account" && !identified_accounts.contains(&row.distinct_id) {
            let current = identity.snapshot();
            if current.account_id.map(|id| id.to_string()).as_deref()
                == Some(row.distinct_id.as_str())
            {
                if let Some(email) = current.email.as_deref() {
                    if transport.identify(&row.distinct_id, email).await.is_ok() {
                        identified_accounts.insert(row.distinct_id.clone());
                    }
                }
            }
        }
        let retry_count = row.retry_count;
        let event_id = row.event_id.clone();
        match transport.send(&row.into()).await {
            Ok(()) => {
                let _ = db.accept_analytics(&event_id);
            }
            Err(error) => {
                let next_retry = retry_count.saturating_add(1);
                let delay = retry_delay_seconds(next_retry);
                let _ = db.retry_analytics(&event_id, next_retry, delay, error.code);
            }
        }
    }
}

fn retry_delay_seconds(retry_count: u32) -> u64 {
    2u64.saturating_pow(retry_count.min(12)).min(21_600)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::{Arc, Mutex};

    use super::{
        retry_delay_seconds, valid_project_token, CaptureDisposition, CaptureProductEventInput,
        ProductAnalyticsEventName, ProductAnalyticsState,
    };
    use crate::db::Db;
    use crate::services::settings::set_product_analytics_enabled;
    use crate::telemetry_identity::TelemetryIdentityState;
    use serde_json::json;
    use tempfile::tempdir;
    use uuid::Uuid;

    fn app_opened() -> CaptureProductEventInput {
        CaptureProductEventInput {
            event: ProductAnalyticsEventName::AppOpened,
            route: None,
            outcome: None,
            duration_bucket: None,
            count_bucket: None,
        }
    }

    #[test]
    fn closed_contract_rejects_unknown_events_and_properties() {
        assert!(serde_json::from_value::<CaptureProductEventInput>(json!({
            "event": "PROMPT_SUBMITTED"
        }))
        .is_err());
        assert!(serde_json::from_value::<CaptureProductEventInput>(json!({
            "event": "APP_OPENED",
            "prompt": "private"
        }))
        .is_err());
    }

    #[test]
    fn default_on_capture_is_durable_even_when_provider_is_disabled() {
        let dir = tempdir().unwrap();
        let db = Db::open_in_memory().unwrap();
        let identity = TelemetryIdentityState::new(Some(Uuid::new_v4()));
        db.configure_telemetry_identity(identity);
        let state = ProductAnalyticsState {
            wake: None,
            data_dir: dir.path().to_path_buf(),
            db: db.clone(),
            session_id: Uuid::new_v4(),
            opened_failures: Arc::new(Mutex::new(HashSet::new())),
        };
        assert_eq!(
            state.capture(app_opened()),
            CaptureDisposition::ProviderDisabled
        );
        assert_eq!(db.analytics_outbox_health().unwrap().pending, 1);

        set_product_analytics_enabled(dir.path(), false).unwrap();
        assert_eq!(
            state.capture(app_opened()),
            CaptureDisposition::NotConsented
        );
        assert_eq!(db.analytics_outbox_health().unwrap().pending, 0);
    }

    struct RejectDelivery;

    #[async_trait::async_trait]
    impl super::AnalyticsTransport for RejectDelivery {
        async fn send(
            &self,
            _envelope: &super::AnalyticsEnvelope,
        ) -> Result<(), super::TransportError> {
            panic!("Legacy account analytics must not leave an identity-free build");
        }

        async fn identify(
            &self,
            _account_id: &str,
            _email: &str,
        ) -> Result<(), super::TransportError> {
            panic!("An identity-free build must not identify an account");
        }
    }

    #[tokio::test]
    async fn community_build_preserves_legacy_analytics_without_delivering_it() {
        use crate::db::analytics::{AnalyticsEvent, AnalyticsEventName};

        let dir = tempdir().unwrap();
        let database_path = dir.path().join("debrix.db");
        {
            let legacy_db = Db::open(&database_path).unwrap();
            let legacy_identity = TelemetryIdentityState::new(None);
            legacy_identity.identify(Uuid::new_v4(), Some("legacy@example.com".into()));
            legacy_db.configure_telemetry_identity(legacy_identity);
            assert!(legacy_db
                .enqueue_analytics(AnalyticsEvent::new(AnalyticsEventName::AppOpened, "legacy"))
                .unwrap());
        }
        let db = Db::open(&database_path).unwrap();
        let community_identity = TelemetryIdentityState::new(None);
        db.configure_telemetry_identity(community_identity.clone());
        super::drain_outbox(
            dir.path(),
            &db,
            &community_identity,
            &RejectDelivery,
            &mut HashSet::new(),
        )
        .await;
        assert_eq!(db.analytics_outbox_health().unwrap().pending, 1);
    }

    #[test]
    fn retry_backoff_is_bounded() {
        assert_eq!(retry_delay_seconds(1), 2);
        assert_eq!(retry_delay_seconds(2), 4);
        assert_eq!(retry_delay_seconds(99), 4_096);
    }

    #[test]
    fn provider_configuration_accepts_only_public_project_tokens() {
        assert!(valid_project_token("phc_1234567890abcdef"));
        assert!(!valid_project_token("phx_1234567890abcdef"));
        assert!(!valid_project_token("phc_short"));
        assert!(!valid_project_token("phc_1234567890abc/def"));
    }
}
