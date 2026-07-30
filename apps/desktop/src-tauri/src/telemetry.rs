//! Consent-first, privacy-bounded product analytics.
//!
//! The webview can select only closed enums. It cannot supply strings, IDs,
//! URLs, paths, payloads, prompts, or arbitrary properties.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use reqwest::{redirect::Policy, Client, StatusCode};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::settings::{load_settings, ConsentState};

const POSTHOG_CAPTURE_URL: &str = "https://us.i.posthog.com/capture/";
const ANALYTICS_QUEUE_CAPACITY: usize = 32;
const MAX_ENVELOPE_BYTES: usize = 2_048;
const PRODUCT_ANALYTICS_TOKEN: Option<&str> = option_env!("DEBRIX_POSTHOG_PROJECT_TOKEN");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ProductAnalyticsEventName {
    AppOpened,
    AuthCompleted,
    FailureOpened,
    ExperimentStarted,
    ExperimentCompleted,
    VerificationStarted,
    VerificationCompleted,
    RegressionStarted,
    RegressionCompleted,
    UpdatePrompted,
    UpdateInstalled,
    DiagnosticsExported,
}

impl ProductAnalyticsEventName {
    fn as_posthog_name(self) -> &'static str {
        match self {
            Self::AppOpened => "app_opened",
            Self::AuthCompleted => "auth_completed",
            Self::FailureOpened => "failure_opened",
            Self::ExperimentStarted => "experiment_started",
            Self::ExperimentCompleted => "experiment_completed",
            Self::VerificationStarted => "verification_started",
            Self::VerificationCompleted => "verification_completed",
            Self::RegressionStarted => "regression_started",
            Self::RegressionCompleted => "regression_completed",
            Self::UpdatePrompted => "update_prompted",
            Self::UpdateInstalled => "update_installed",
            Self::DiagnosticsExported => "diagnostics_exported",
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
    distinct_id: Uuid,
    #[serde(rename = "$process_person_profile")]
    process_person_profile: bool,
    #[serde(rename = "$geoip_disable")]
    geoip_disable: bool,
    app_version: &'static str,
    os_family: &'static str,
    release_channel: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    route: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    outcome: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    duration_bucket: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    count_bucket: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
struct AnalyticsEnvelope {
    event: &'static str,
    properties: AnalyticsProperties,
}

impl AnalyticsEnvelope {
    fn new(input: CaptureProductEventInput, telemetry_id: Uuid) -> Self {
        Self {
            event: input.event.as_posthog_name(),
            properties: AnalyticsProperties {
                distinct_id: telemetry_id,
                process_person_profile: false,
                geoip_disable: true,
                app_version: env!("CARGO_PKG_VERSION"),
                os_family: "macos",
                release_channel: "gate",
                route: input.route.map(AnalyticsRoute::as_property),
                outcome: input.outcome.map(AnalyticsOutcome::as_property),
                duration_bucket: input.duration_bucket.map(DurationBucket::as_property),
                count_bucket: input.count_bucket.map(CountBucket::as_property),
            },
        }
    }

    fn validate_size(&self) -> Result<(), TransportError> {
        let bytes = serde_json::to_vec(self).map_err(|_| TransportError::permanent())?;
        if bytes.len() > MAX_ENVELOPE_BYTES {
            return Err(TransportError::permanent());
        }
        Ok(())
    }
}

#[derive(Debug, Serialize)]
struct PosthogCaptureRequest<'a> {
    api_key: &'a str,
    event: &'static str,
    properties: &'a AnalyticsProperties,
}

#[derive(Debug, Clone, Copy)]
struct TransportError {
    retryable: bool,
}

impl TransportError {
    fn permanent() -> Self {
        Self { retryable: false }
    }

    fn retryable() -> Self {
        Self { retryable: true }
    }
}

#[async_trait]
trait AnalyticsTransport: Send + Sync {
    async fn send(&self, envelope: &AnalyticsEnvelope) -> Result<(), TransportError>;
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
}

#[async_trait]
impl AnalyticsTransport for PosthogTransport {
    async fn send(&self, envelope: &AnalyticsEnvelope) -> Result<(), TransportError> {
        envelope.validate_size()?;
        let response = self
            .client
            .post(POSTHOG_CAPTURE_URL)
            .json(&PosthogCaptureRequest {
                api_key: &self.project_token,
                event: envelope.event,
                properties: &envelope.properties,
            })
            .send()
            .await
            .map_err(|_| TransportError::retryable())?;
        if response.status().is_success() {
            return Ok(());
        }
        if response.status() == StatusCode::TOO_MANY_REQUESTS || response.status().is_server_error()
        {
            return Err(TransportError::retryable());
        }
        Err(TransportError::permanent())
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
    sender: Option<mpsc::Sender<QueuedEvent>>,
    data_dir: PathBuf,
}

#[derive(Debug)]
struct QueuedEvent {
    telemetry_id: Uuid,
    envelope: AnalyticsEnvelope,
}

impl ProductAnalyticsState {
    pub fn production(data_dir: PathBuf) -> Self {
        let Some(transport) = PosthogTransport::from_build_configuration() else {
            return Self {
                sender: None,
                data_dir,
            };
        };
        Self::with_transport(data_dir, Arc::new(transport))
    }

    fn with_transport(data_dir: PathBuf, transport: Arc<dyn AnalyticsTransport>) -> Self {
        let (sender, mut receiver) = mpsc::channel::<QueuedEvent>(ANALYTICS_QUEUE_CAPACITY);
        let worker_data_dir = data_dir.clone();
        tauri::async_runtime::spawn(async move {
            while let Some(queued) = receiver.recv().await {
                if !queued_event_is_still_authorized(&worker_data_dir, queued.telemetry_id) {
                    continue;
                }
                if let Err(error) = transport.send(&queued.envelope).await {
                    if error.retryable
                        && queued_event_is_still_authorized(&worker_data_dir, queued.telemetry_id)
                    {
                        tokio::time::sleep(retry_jitter()).await;
                        let _ = transport.send(&queued.envelope).await;
                    }
                }
            }
        });
        Self {
            sender: Some(sender),
            data_dir,
        }
    }

    pub fn capture(&self, input: CaptureProductEventInput) -> CaptureDisposition {
        let settings = load_settings(&self.data_dir);
        if settings.product_analytics_consent != ConsentState::Granted {
            return CaptureDisposition::NotConsented;
        }
        let Some(telemetry_id) = settings.telemetry_id else {
            return CaptureDisposition::NotConsented;
        };
        let Some(sender) = &self.sender else {
            return CaptureDisposition::ProviderDisabled;
        };
        let queued = QueuedEvent {
            telemetry_id,
            envelope: AnalyticsEnvelope::new(input, telemetry_id),
        };
        match sender.try_send(queued) {
            Ok(()) => CaptureDisposition::Queued,
            Err(mpsc::error::TrySendError::Full(_)) | Err(mpsc::error::TrySendError::Closed(_)) => {
                CaptureDisposition::QueueFull
            }
        }
    }
}

fn queued_event_is_still_authorized(data_dir: &Path, telemetry_id: Uuid) -> bool {
    let settings = load_settings(data_dir);
    settings.product_analytics_consent == ConsentState::Granted
        && settings.telemetry_id == Some(telemetry_id)
}

fn retry_jitter() -> Duration {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.subsec_nanos() as u64)
        .unwrap_or(0);
    Duration::from_millis(100 + (nanos % 101))
}

#[cfg(test)]
mod tests {
    use super::{
        queued_event_is_still_authorized, valid_project_token, AnalyticsEnvelope,
        CaptureDisposition, CaptureProductEventInput, ProductAnalyticsEventName,
        ProductAnalyticsState,
    };
    use crate::services::settings::set_product_analytics_consent;
    use crate::settings::ConsentState;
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
    fn envelope_is_personless_and_contains_only_reviewed_properties() {
        let telemetry_id = Uuid::new_v4();
        let value =
            serde_json::to_value(AnalyticsEnvelope::new(app_opened(), telemetry_id)).unwrap();
        assert_eq!(value["event"], "app_opened");
        assert_eq!(value["properties"]["distinct_id"], telemetry_id.to_string());
        assert_eq!(value["properties"]["$process_person_profile"], false);
        assert_eq!(value["properties"]["$geoip_disable"], true);
        assert_eq!(value["properties"]["os_family"], "macos");
        assert_eq!(value["properties"]["release_channel"], "gate");
        assert!(value["properties"].get("email").is_none());
        assert!(value["properties"].get("installation_id").is_none());
        assert!(value["properties"].get("trace_id").is_none());
        assert!(value["properties"].get("url").is_none());
        assert!(value["properties"].get("path").is_none());
        assert!(value["properties"].get("prompt").is_none());
    }

    #[test]
    fn no_event_is_queued_before_consent_or_without_provider_configuration() {
        let dir = tempdir().unwrap();
        let state = ProductAnalyticsState {
            sender: None,
            data_dir: dir.path().to_path_buf(),
        };
        assert_eq!(
            state.capture(app_opened()),
            CaptureDisposition::NotConsented
        );

        set_product_analytics_consent(dir.path(), ConsentState::Granted).unwrap();
        assert_eq!(
            state.capture(app_opened()),
            CaptureDisposition::ProviderDisabled
        );
    }

    #[test]
    fn revocation_invalidates_already_queued_identity() {
        let dir = tempdir().unwrap();
        let granted = set_product_analytics_consent(dir.path(), ConsentState::Granted).unwrap();
        let telemetry_id = granted.telemetry_id.unwrap();
        assert!(queued_event_is_still_authorized(dir.path(), telemetry_id));

        set_product_analytics_consent(dir.path(), ConsentState::Denied).unwrap();
        assert!(!queued_event_is_still_authorized(dir.path(), telemetry_id));
    }

    #[test]
    fn provider_configuration_accepts_only_public_project_tokens() {
        assert!(valid_project_token("phc_1234567890abcdef"));
        assert!(!valid_project_token("phx_1234567890abcdef"));
        assert!(!valid_project_token("phc_short"));
        assert!(!valid_project_token("phc_1234567890abc/def"));
    }
}
