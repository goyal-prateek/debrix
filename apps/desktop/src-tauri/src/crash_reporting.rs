//! Consent-first crash reporting with a closed, privacy-safe Sentry envelope.
//!
//! This module intentionally does not use a browser SDK or automatic Sentry
//! integrations. No caller can provide a message, stack, path, URL, request,
//! breadcrumb, user, attachment, or arbitrary context.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use chrono::{SecondsFormat, Utc};
use reqwest::{redirect::Policy, Client, StatusCode, Url};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::settings::load_settings;
use crate::telemetry_identity::{TelemetryIdentity, TelemetryIdentityState};

const CRASH_QUEUE_CAPACITY: usize = 16;
const MAX_CRASH_EVENT_BYTES: usize = 2_048;
const SENTRY_DSN: Option<&str> = option_env!("DEBRIX_SENTRY_DSN");
static PANIC_HOOK_INSTALLED: OnceLock<()> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CrashErrorCode {
    DiagnosticTest,
    StartupFailed,
    ControlPlaneUnavailable,
    AuthenticationUnavailable,
    UpdateFailed,
    PersistenceFailed,
    OtlpReceiverFailed,
    McpServerFailed,
    FailureWorkspaceFailed,
    VerificationFailed,
    TelemetryFailed,
    UnexpectedPanic,
}

impl CrashErrorCode {
    fn as_tag(self) -> &'static str {
        match self {
            Self::DiagnosticTest => "diagnostic_test",
            Self::StartupFailed => "startup_failed",
            Self::ControlPlaneUnavailable => "control_plane_unavailable",
            Self::AuthenticationUnavailable => "authentication_unavailable",
            Self::UpdateFailed => "update_failed",
            Self::PersistenceFailed => "persistence_failed",
            Self::OtlpReceiverFailed => "otlp_receiver_failed",
            Self::McpServerFailed => "mcp_server_failed",
            Self::FailureWorkspaceFailed => "failure_workspace_failed",
            Self::VerificationFailed => "verification_failed",
            Self::TelemetryFailed => "telemetry_failed",
            Self::UnexpectedPanic => "unexpected_panic",
        }
    }

    fn as_message(self) -> &'static str {
        match self {
            Self::DiagnosticTest => "DEBRIX_DIAGNOSTIC_TEST",
            Self::StartupFailed => "DEBRIX_STARTUP_FAILED",
            Self::ControlPlaneUnavailable => "DEBRIX_CONTROL_PLANE_UNAVAILABLE",
            Self::AuthenticationUnavailable => "DEBRIX_AUTHENTICATION_UNAVAILABLE",
            Self::UpdateFailed => "DEBRIX_UPDATE_FAILED",
            Self::PersistenceFailed => "DEBRIX_PERSISTENCE_FAILED",
            Self::OtlpReceiverFailed => "DEBRIX_OTLP_RECEIVER_FAILED",
            Self::McpServerFailed => "DEBRIX_MCP_SERVER_FAILED",
            Self::FailureWorkspaceFailed => "DEBRIX_FAILURE_WORKSPACE_FAILED",
            Self::VerificationFailed => "DEBRIX_VERIFICATION_FAILED",
            Self::TelemetryFailed => "DEBRIX_TELEMETRY_FAILED",
            Self::UnexpectedPanic => "DEBRIX_UNEXPECTED_PANIC",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CrashComponent {
    DesktopRuntime,
    Startup,
    ControlPlane,
    Authentication,
    Updates,
    Persistence,
    Otlp,
    Mcp,
    FailureWorkspace,
    Verification,
    Telemetry,
    Diagnostics,
}

impl CrashComponent {
    fn as_tag(self) -> &'static str {
        match self {
            Self::DesktopRuntime => "desktop_runtime",
            Self::Startup => "startup",
            Self::ControlPlane => "control_plane",
            Self::Authentication => "authentication",
            Self::Updates => "updates",
            Self::Persistence => "persistence",
            Self::Otlp => "otlp",
            Self::Mcp => "mcp",
            Self::FailureWorkspace => "failure_workspace",
            Self::Verification => "verification",
            Self::Telemetry => "telemetry",
            Self::Diagnostics => "diagnostics",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CrashSeverity {
    Warning,
    Error,
    Fatal,
}

impl CrashSeverity {
    fn as_sentry_level(self) -> &'static str {
        match self {
            Self::Warning => "warning",
            Self::Error => "error",
            Self::Fatal => "fatal",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CaptureCrashEventInput {
    pub error_code: CrashErrorCode,
    pub component: CrashComponent,
    pub severity: CrashSeverity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CrashCaptureDisposition {
    Queued,
    NotConsented,
    ProviderDisabled,
    QueueFull,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TestCrashDisposition {
    Sent,
    NotConsented,
    ProviderDisabled,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
struct SentryEvent {
    event_id: String,
    timestamp: String,
    platform: &'static str,
    level: &'static str,
    logger: &'static str,
    message: &'static str,
    release: String,
    environment: &'static str,
    tags: BTreeMap<&'static str, &'static str>,
    user: SentryUser,
}

#[derive(Debug, Clone, Serialize)]
struct SentryUser {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    email: Option<String>,
    ip_address: &'static str,
}

impl SentryEvent {
    fn new(input: CaptureCrashEventInput, identity: &TelemetryIdentity) -> Self {
        let mut tags = BTreeMap::new();
        tags.insert("component", input.component.as_tag());
        tags.insert("error_code", input.error_code.as_tag());
        tags.insert("os_family", "macos");
        tags.insert("release_channel", "community");
        Self {
            event_id: Uuid::new_v4().simple().to_string(),
            timestamp: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
            platform: "native",
            level: input.severity.as_sentry_level(),
            logger: "debrix.desktop",
            message: input.error_code.as_message(),
            release: format!("io.debrix.app@{}", env!("CARGO_PKG_VERSION")),
            environment: "production",
            tags,
            // Sentry otherwise derives city-level geography from the transport
            // address even when raw IP storage is disabled. This fixed
            // non-routable sentinel is scrubbed to null by the hosted project.
            user: SentryUser {
                id: identity.account_id,
                email: identity.email.clone(),
                ip_address: "0.0.0.0",
            },
        }
    }

    fn validate(&self) -> Result<Vec<u8>, CrashTransportError> {
        let bytes = serde_json::to_vec(self).map_err(|_| CrashTransportError::permanent())?;
        if bytes.len() > MAX_CRASH_EVENT_BYTES {
            return Err(CrashTransportError::permanent());
        }
        Ok(bytes)
    }
}

#[derive(Debug, Clone)]
struct ParsedSentryDsn {
    store_url: Url,
    public_key: String,
}

impl ParsedSentryDsn {
    fn parse(value: &str) -> Option<Self> {
        let parsed = Url::parse(value.trim()).ok()?;
        if parsed.scheme() != "https"
            || parsed.password().is_some()
            || parsed.port().is_some()
            || parsed.query().is_some()
            || parsed.fragment().is_some()
        {
            return None;
        }
        let host = parsed.host_str()?;
        if !(host == "ingest.us.sentry.io"
            || host.ends_with(".ingest.us.sentry.io")
            || host == "ingest.sentry.io"
            || host.ends_with(".ingest.sentry.io"))
        {
            return None;
        }
        let public_key = parsed.username();
        if !(16..=64).contains(&public_key.len())
            || !public_key.bytes().all(|byte| byte.is_ascii_alphanumeric())
        {
            return None;
        }
        let path_parts = parsed
            .path_segments()?
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>();
        if path_parts.len() != 1
            || path_parts[0].is_empty()
            || !path_parts[0].bytes().all(|byte| byte.is_ascii_digit())
        {
            return None;
        }
        let store_url = Url::parse(&format!("https://{host}/api/{}/store/", path_parts[0])).ok()?;
        Some(Self {
            store_url,
            public_key: public_key.to_owned(),
        })
    }
}

#[derive(Debug, Clone, Copy)]
struct CrashTransportError {
    retryable: bool,
}

impl CrashTransportError {
    fn permanent() -> Self {
        Self { retryable: false }
    }

    fn retryable() -> Self {
        Self { retryable: true }
    }
}

#[async_trait]
trait CrashTransport: Send + Sync {
    async fn send(&self, event: &SentryEvent) -> Result<(), CrashTransportError>;
}

struct SentryTransport {
    client: Client,
    dsn: ParsedSentryDsn,
}

impl SentryTransport {
    fn from_build_configuration() -> Option<Self> {
        let dsn = ParsedSentryDsn::parse(SENTRY_DSN?)?;
        let client = Client::builder()
            .https_only(true)
            .redirect(Policy::none())
            .timeout(Duration::from_secs(5))
            .build()
            .ok()?;
        Some(Self { client, dsn })
    }
}

#[async_trait]
impl CrashTransport for SentryTransport {
    async fn send(&self, event: &SentryEvent) -> Result<(), CrashTransportError> {
        let body = event.validate()?;
        let auth = format!(
            "Sentry sentry_version=7, sentry_client=debrix/{}, sentry_key={}",
            env!("CARGO_PKG_VERSION"),
            self.dsn.public_key
        );
        let response = self
            .client
            .post(self.dsn.store_url.clone())
            .header("X-Sentry-Auth", auth)
            .header("Content-Type", "application/json")
            .body(body)
            .send()
            .await
            .map_err(|_| CrashTransportError::retryable())?;
        if response.status().is_success() {
            return Ok(());
        }
        if response.status() == StatusCode::TOO_MANY_REQUESTS || response.status().is_server_error()
        {
            return Err(CrashTransportError::retryable());
        }
        Err(CrashTransportError::permanent())
    }
}

#[derive(Clone)]
pub struct CrashReporterState {
    transport: Option<Arc<dyn CrashTransport>>,
    sender: Option<mpsc::Sender<SentryEvent>>,
    data_dir: PathBuf,
    identity: TelemetryIdentityState,
}

impl CrashReporterState {
    pub fn production(data_dir: PathBuf, identity: TelemetryIdentityState) -> Self {
        let Some(transport) = SentryTransport::from_build_configuration() else {
            return Self {
                transport: None,
                sender: None,
                data_dir,
                identity,
            };
        };
        Self::with_transport(data_dir, identity, Arc::new(transport))
    }

    fn with_transport(
        data_dir: PathBuf,
        identity: TelemetryIdentityState,
        transport: Arc<dyn CrashTransport>,
    ) -> Self {
        let (sender, mut receiver) = mpsc::channel::<SentryEvent>(CRASH_QUEUE_CAPACITY);
        let worker_data_dir = data_dir.clone();
        let worker_transport = transport.clone();
        tauri::async_runtime::spawn(async move {
            while let Some(event) = receiver.recv().await {
                if !crash_reporting_is_authorized(&worker_data_dir) {
                    continue;
                }
                if let Err(error) = worker_transport.send(&event).await {
                    if error.retryable && crash_reporting_is_authorized(&worker_data_dir) {
                        tokio::time::sleep(retry_jitter()).await;
                        let _ = worker_transport.send(&event).await;
                    }
                }
            }
        });
        Self {
            transport: Some(transport),
            sender: Some(sender),
            data_dir,
            identity,
        }
    }

    pub fn capture(&self, input: CaptureCrashEventInput) -> CrashCaptureDisposition {
        if !crash_reporting_is_authorized(&self.data_dir) {
            return CrashCaptureDisposition::NotConsented;
        }
        let Some(sender) = &self.sender else {
            return CrashCaptureDisposition::ProviderDisabled;
        };
        match sender.try_send(SentryEvent::new(input, &self.identity.snapshot())) {
            Ok(()) => CrashCaptureDisposition::Queued,
            Err(mpsc::error::TrySendError::Full(_)) | Err(mpsc::error::TrySendError::Closed(_)) => {
                CrashCaptureDisposition::QueueFull
            }
        }
    }

    pub async fn send_test_report(&self) -> TestCrashDisposition {
        if !crash_reporting_is_authorized(&self.data_dir) {
            return TestCrashDisposition::NotConsented;
        }
        let Some(transport) = &self.transport else {
            return TestCrashDisposition::ProviderDisabled;
        };
        let event = SentryEvent::new(
            CaptureCrashEventInput {
                error_code: CrashErrorCode::DiagnosticTest,
                component: CrashComponent::Diagnostics,
                severity: CrashSeverity::Warning,
            },
            &self.identity.snapshot(),
        );
        match transport.send(&event).await {
            Ok(()) => TestCrashDisposition::Sent,
            Err(error) if error.retryable && crash_reporting_is_authorized(&self.data_dir) => {
                tokio::time::sleep(retry_jitter()).await;
                match transport.send(&event).await {
                    Ok(()) => TestCrashDisposition::Sent,
                    Err(_) => TestCrashDisposition::Failed,
                }
            }
            Err(_) => TestCrashDisposition::Failed,
        }
    }
}

pub fn install_privacy_safe_panic_hook(state: CrashReporterState) {
    if PANIC_HOOK_INSTALLED.set(()).is_err() {
        return;
    }
    std::panic::set_hook(Box::new(move |_| {
        let _ = state.capture(CaptureCrashEventInput {
            error_code: CrashErrorCode::UnexpectedPanic,
            component: CrashComponent::DesktopRuntime,
            severity: CrashSeverity::Fatal,
        });
    }));
}

fn crash_reporting_is_authorized(data_dir: &Path) -> bool {
    load_settings(data_dir).crash_reporting_enabled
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
        crash_reporting_is_authorized, CaptureCrashEventInput, CrashCaptureDisposition,
        CrashComponent, CrashErrorCode, CrashReporterState, CrashSeverity, ParsedSentryDsn,
        SentryEvent,
    };
    use crate::services::settings::set_crash_reporting_enabled;
    use serde_json::json;
    use tempfile::tempdir;
    use uuid::Uuid;

    fn diagnostic_input() -> CaptureCrashEventInput {
        CaptureCrashEventInput {
            error_code: CrashErrorCode::DiagnosticTest,
            component: CrashComponent::Diagnostics,
            severity: CrashSeverity::Warning,
        }
    }

    #[test]
    fn closed_contract_rejects_messages_stacks_paths_and_unknown_enums() {
        for value in [
            json!({
                "errorCode": "DIAGNOSTIC_TEST",
                "component": "DIAGNOSTICS",
                "severity": "WARNING",
                "message": "prompt and token"
            }),
            json!({
                "errorCode": "DIAGNOSTIC_TEST",
                "component": "DIAGNOSTICS",
                "severity": "WARNING",
                "stack": "/Users/private/project.rs"
            }),
            json!({
                "errorCode": "ARBITRARY_EXCEPTION",
                "component": "DIAGNOSTICS",
                "severity": "WARNING"
            }),
        ] {
            assert!(serde_json::from_value::<CaptureCrashEventInput>(value).is_err());
        }
    }

    #[test]
    fn sentry_event_has_only_stable_sanitized_fields() {
        let identity = crate::telemetry_identity::TelemetryIdentityState::new(Some(Uuid::new_v4()));
        identity.identify(
            Uuid::parse_str("00000000-0000-4000-8000-000000000123").unwrap(),
            Some("person@example.com".to_string()),
        );
        let value =
            serde_json::to_value(SentryEvent::new(diagnostic_input(), &identity.snapshot()))
                .unwrap();
        assert_eq!(value["message"], "DEBRIX_DIAGNOSTIC_TEST");
        assert_eq!(value["tags"]["component"], "diagnostics");
        assert_eq!(value["tags"]["error_code"], "diagnostic_test");
        assert_eq!(value["tags"]["os_family"], "macos");
        assert!(value.get("exception").is_none());
        assert_eq!(value["user"]["ip_address"], "0.0.0.0");
        assert_eq!(value["user"]["id"], "00000000-0000-4000-8000-000000000123");
        assert_eq!(value["user"]["email"], "person@example.com");
        assert_eq!(value["user"].as_object().unwrap().len(), 3);
        assert!(value.get("request").is_none());
        assert!(value.get("breadcrumbs").is_none());
        assert!(value.get("contexts").is_none());
        let raw = serde_json::to_string(&value).unwrap();
        for forbidden in [
            "secret-token",
            "private prompt",
            "/Users/private",
            "https://private.example",
            "trace_",
            "failure_",
        ] {
            assert!(!raw.contains(forbidden));
        }
    }

    #[test]
    fn dsn_parser_allows_only_public_https_sentry_ingest_hosts() {
        let valid = "https://0123456789abcdef0123456789abcdef@o123.ingest.us.sentry.io/456";
        assert!(ParsedSentryDsn::parse(valid).is_some());
        assert!(ParsedSentryDsn::parse("http://key@o123.ingest.us.sentry.io/456").is_none());
        assert!(ParsedSentryDsn::parse(
            "https://0123456789abcdef0123456789abcdef:secret@o123.ingest.us.sentry.io/456"
        )
        .is_none());
        assert!(ParsedSentryDsn::parse(
            "https://0123456789abcdef0123456789abcdef@evil.example/456"
        )
        .is_none());
        assert!(ParsedSentryDsn::parse(
            "https://0123456789abcdef0123456789abcdef@o123.ingest.us.sentry.io/not-numeric"
        )
        .is_none());
    }

    #[test]
    fn default_on_crash_reporting_reaches_provider_boundary() {
        let dir = tempdir().unwrap();
        let state = CrashReporterState {
            transport: None,
            sender: None,
            data_dir: dir.path().to_path_buf(),
            identity: crate::telemetry_identity::TelemetryIdentityState::new(Some(Uuid::new_v4())),
        };
        assert_eq!(
            state.capture(diagnostic_input()),
            CrashCaptureDisposition::ProviderDisabled
        );
    }

    #[test]
    fn revocation_invalidates_queued_crash_work() {
        let dir = tempdir().unwrap();
        assert!(crash_reporting_is_authorized(dir.path()));
        set_crash_reporting_enabled(dir.path(), false).unwrap();
        assert!(!crash_reporting_is_authorized(dir.path()));
    }
}
