//! Rust-only boundary for the production Desktop Gate control plane.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use reqwest::{redirect::Policy as RedirectPolicy, StatusCode, Url};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::RwLock;
use uuid::Uuid;

const API_VERSION: &str = "desktop-gate.v1";
const PRODUCTION_BOOTSTRAP_URL: &str = "https://api.debrix.io/www/desktop-gate/v1/bootstrap";
const INSTALLATION_FILE: &str = "desktop-gate-settings.json";
const POLICY_CACHE_FILE: &str = "desktop-gate-policy.json";
const MAX_RESPONSE_BYTES: usize = 1_048_576;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const TOTAL_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum UpdatePolicy {
    None,
    Optional,
    Required,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReleaseChannel {
    Gate,
    Stable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Platform {
    Macos,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Architecture {
    Arm64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapRequest {
    pub installation_id: Uuid,
    pub app_version: String,
    pub platform: Platform,
    pub architecture: Architecture,
    pub os_version: String,
}

impl BootstrapRequest {
    fn production(installation_id: Uuid) -> Self {
        Self {
            installation_id,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            platform: Platform::Macos,
            architecture: Architecture::Arm64,
            os_version: macos_version(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapAuth {
    pub required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GatePolicy {
    pub release_channel: ReleaseChannel,
    pub latest_version: String,
    pub minimum_supported_version: String,
    pub update_policy: UpdatePolicy,
    pub offline_grace_seconds: u64,
    pub disabled_features: Vec<String>,
    pub config_version: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapResponse {
    pub api_version: String,
    pub request_id: Uuid,
    pub server_time: String,
    pub auth: BootstrapAuth,
    pub policy: GatePolicy,
}

impl BootstrapResponse {
    pub fn validate(&self, request: &BootstrapRequest) -> Result<(), ControlPlaneError> {
        if self.api_version != API_VERSION {
            return Err(ControlPlaneError::safety(
                "UNSUPPORTED_API_VERSION",
                "This Debrix version cannot safely read the control-plane response.",
            ));
        }
        DateTime::parse_from_rfc3339(&self.server_time).map_err(|_| {
            ControlPlaneError::safety(
                "INVALID_SERVER_TIME",
                "The control-plane response has an invalid server time.",
            )
        })?;
        let current = parse_version(&request.app_version, "INVALID_CLIENT_VERSION")?;
        let latest = parse_version(&self.policy.latest_version, "INVALID_LATEST_VERSION")?;
        let minimum = parse_version(
            &self.policy.minimum_supported_version,
            "INVALID_MINIMUM_VERSION",
        )?;
        if minimum > latest {
            return Err(ControlPlaneError::safety(
                "INVALID_VERSION_RANGE",
                "The control-plane response has an invalid supported-version range.",
            ));
        }
        let expected = calculate_update_policy(&current, &latest, &minimum);
        if self.policy.update_policy != expected {
            return Err(ControlPlaneError::safety(
                "INCONSISTENT_UPDATE_POLICY",
                "The control-plane response contains an inconsistent update policy.",
            ));
        }
        if self.policy.offline_grace_seconds > 604_800 {
            return Err(ControlPlaneError::safety(
                "INVALID_OFFLINE_GRACE",
                "The control-plane response has an invalid offline grace period.",
            ));
        }
        if self.policy.disabled_features.len() > 128
            || self.policy.disabled_features.iter().any(|feature| {
                feature.is_empty()
                    || feature.len() > 128
                    || !feature
                        .chars()
                        .all(|character| character.is_alphanumeric() || "._-".contains(character))
            })
        {
            return Err(ControlPlaneError::safety(
                "INVALID_DISABLED_FEATURES",
                "The control-plane response has an invalid feature policy.",
            ));
        }
        Ok(())
    }
}

fn parse_version(value: &str, code: &'static str) -> Result<Version, ControlPlaneError> {
    Version::parse(value).map_err(|_| {
        ControlPlaneError::safety(code, "The control-plane response contains invalid SemVer.")
    })
}

pub fn calculate_update_policy(
    current: &Version,
    latest: &Version,
    minimum: &Version,
) -> UpdatePolicy {
    if current < minimum || (current < latest && latest.major > current.major) {
        UpdatePolicy::Required
    } else if current < latest {
        UpdatePolicy::Optional
    } else {
        UpdatePolicy::None
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlPlaneError {
    pub code: String,
    pub message: String,
    pub request_id: Option<Uuid>,
    pub retryable: bool,
}

impl ControlPlaneError {
    fn safety(code: &'static str, message: &'static str) -> Self {
        Self {
            code: code.to_string(),
            message: message.to_string(),
            request_id: None,
            retryable: false,
        }
    }

    fn transport(retryable: bool) -> Self {
        Self {
            code: "CONTROL_PLANE_UNAVAILABLE".to_string(),
            message: "Debrix could not reach the control plane safely.".to_string(),
            request_id: None,
            retryable,
        }
    }

    fn response_too_large() -> Self {
        Self {
            code: "CONTROL_PLANE_RESPONSE_TOO_LARGE".to_string(),
            message: "The control-plane response exceeded the safe size limit.".to_string(),
            request_id: None,
            retryable: false,
        }
    }
}

#[derive(Debug, Deserialize)]
struct ErrorEnvelope {
    error: ErrorBody,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ErrorBody {
    code: String,
    message: String,
    request_id: Uuid,
    retryable: bool,
}

#[async_trait]
pub trait ControlPlaneClient: Send + Sync {
    async fn bootstrap(
        &self,
        request: &BootstrapRequest,
    ) -> Result<BootstrapResponse, ControlPlaneError>;
}

#[derive(Clone)]
pub struct HttpControlPlaneClient {
    client: reqwest::Client,
    bootstrap_url: Url,
}

impl HttpControlPlaneClient {
    pub fn production() -> Result<Self, ControlPlaneError> {
        let bootstrap_url = Url::parse(PRODUCTION_BOOTSTRAP_URL).map_err(|_| {
            ControlPlaneError::safety(
                "INVALID_CONTROL_PLANE_URL",
                "The embedded control-plane URL is invalid.",
            )
        })?;
        if bootstrap_url.scheme() != "https" || bootstrap_url.host_str() != Some("api.debrix.io") {
            return Err(ControlPlaneError::safety(
                "INVALID_CONTROL_PLANE_ORIGIN",
                "The embedded control-plane origin is invalid.",
            ));
        }
        let client = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .redirect(RedirectPolicy::none())
            .https_only(true)
            .user_agent(format!("DebrixDesktop/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| ControlPlaneError::transport(false))?;
        Ok(Self {
            client,
            bootstrap_url,
        })
    }

    async fn bootstrap_with_retry(
        &self,
        request: &BootstrapRequest,
    ) -> Result<BootstrapResponse, ControlPlaneError> {
        let first = self.bootstrap_once(request).await;
        match first {
            Err(error) if error.retryable => {
                tokio::time::sleep(retry_jitter()).await;
                self.bootstrap_once(request).await
            }
            result => result,
        }
    }

    async fn bootstrap_once(
        &self,
        request: &BootstrapRequest,
    ) -> Result<BootstrapResponse, ControlPlaneError> {
        let response = self
            .client
            .post(self.bootstrap_url.clone())
            .json(request)
            .send()
            .await
            .map_err(|error| {
                ControlPlaneError::transport(error.is_timeout() || error.is_connect())
            })?;
        let status = response.status();
        if response
            .content_length()
            .is_some_and(|length| length > MAX_RESPONSE_BYTES as u64)
        {
            return Err(ControlPlaneError::response_too_large());
        }
        let bytes = read_bounded_body(response).await?;
        if !status.is_success() {
            return Err(parse_api_error(status, &bytes));
        }
        let parsed: BootstrapResponse = serde_json::from_slice(&bytes).map_err(|_| {
            ControlPlaneError::safety(
                "INVALID_CONTROL_PLANE_RESPONSE",
                "Debrix received a malformed control-plane response.",
            )
        })?;
        parsed.validate(request)?;
        Ok(parsed)
    }
}

#[async_trait]
impl ControlPlaneClient for HttpControlPlaneClient {
    async fn bootstrap(
        &self,
        request: &BootstrapRequest,
    ) -> Result<BootstrapResponse, ControlPlaneError> {
        tokio::time::timeout(TOTAL_TIMEOUT, self.bootstrap_with_retry(request))
            .await
            .unwrap_or_else(|_| Err(ControlPlaneError::transport(true)))
    }
}

async fn read_bounded_body(mut response: reqwest::Response) -> Result<Vec<u8>, ControlPlaneError> {
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| ControlPlaneError::transport(true))?
    {
        if body.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
            return Err(ControlPlaneError::response_too_large());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn parse_api_error(status: StatusCode, bytes: &[u8]) -> ControlPlaneError {
    if let Ok(envelope) = serde_json::from_slice::<ErrorEnvelope>(bytes) {
        return ControlPlaneError {
            code: sanitize_machine_code(&envelope.error.code),
            message: sanitize_user_message(&envelope.error.message),
            request_id: Some(envelope.error.request_id),
            retryable: envelope.error.retryable,
        };
    }
    ControlPlaneError {
        code: "CONTROL_PLANE_HTTP_ERROR".to_string(),
        message: "The control plane rejected the request safely.".to_string(),
        request_id: None,
        retryable: is_transient_status(status),
    }
}

fn sanitize_machine_code(value: &str) -> String {
    if !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|byte| byte == b'_' || byte.is_ascii_uppercase() || byte.is_ascii_digit())
    {
        value.to_string()
    } else {
        "CONTROL_PLANE_ERROR".to_string()
    }
}

fn sanitize_user_message(value: &str) -> String {
    let sanitized: String = value
        .chars()
        .filter(|character| !character.is_control() || character.is_whitespace())
        .take(512)
        .collect();
    if sanitized.trim().is_empty() {
        "The control plane rejected the request safely.".to_string()
    } else {
        sanitized
    }
}

fn is_transient_status(status: StatusCode) -> bool {
    matches!(
        status,
        StatusCode::REQUEST_TIMEOUT
            | StatusCode::TOO_MANY_REQUESTS
            | StatusCode::INTERNAL_SERVER_ERROR
            | StatusCode::BAD_GATEWAY
            | StatusCode::SERVICE_UNAVAILABLE
            | StatusCode::GATEWAY_TIMEOUT
    )
}

fn retry_jitter() -> Duration {
    let mut random = [0u8; 2];
    let _ = getrandom::fill(&mut random);
    Duration::from_millis(100 + u16::from_le_bytes(random) as u64 % 201)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstallationSettings {
    installation_id: Uuid,
}

pub(crate) fn load_or_create_installation_id(data_root: &Path) -> Result<Uuid, ControlPlaneError> {
    let path = data_root.join(INSTALLATION_FILE);
    if path.exists() {
        let bytes = fs::read(path).map_err(|_| {
            ControlPlaneError::safety(
                "INSTALLATION_SETTINGS_UNREADABLE",
                "The local installation settings could not be read.",
            )
        })?;
        let settings: InstallationSettings = serde_json::from_slice(&bytes).map_err(|_| {
            ControlPlaneError::safety(
                "INSTALLATION_SETTINGS_INVALID",
                "The local installation settings are invalid.",
            )
        })?;
        return Ok(settings.installation_id);
    }

    let installation_id = Uuid::new_v4();
    let bytes =
        serde_json::to_vec_pretty(&InstallationSettings { installation_id }).map_err(|_| {
            ControlPlaneError::safety(
                "INSTALLATION_SETTINGS_SERIALIZATION_FAILED",
                "The local installation settings could not be prepared.",
            )
        })?;
    atomic_write_private(&path, &bytes)?;
    Ok(installation_id)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CachedGatePolicy {
    pub received_at: String,
    #[serde(default)]
    pub request_id: Option<Uuid>,
    pub policy: GatePolicy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GateFetchStatus {
    Idle,
    Refreshing,
    Ready,
    Degraded,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopGateSnapshot {
    pub status: GateFetchStatus,
    pub last_valid_policy: Option<CachedGatePolicy>,
    pub last_error: Option<ControlPlaneError>,
}

#[derive(Clone)]
pub struct DesktopGateState {
    snapshot: Arc<RwLock<DesktopGateSnapshot>>,
    data_root: PathBuf,
}

impl DesktopGateState {
    pub fn load(data_root: PathBuf) -> Self {
        let (last_valid_policy, last_error) = load_cached_policy(&data_root)
            .map(|cache| (cache, None))
            .unwrap_or_else(|error| (None, Some(error)));
        let status = if last_error.is_some() {
            GateFetchStatus::Degraded
        } else if last_valid_policy.is_some() {
            GateFetchStatus::Ready
        } else {
            GateFetchStatus::Idle
        };
        Self {
            snapshot: Arc::new(RwLock::new(DesktopGateSnapshot {
                status,
                last_valid_policy,
                last_error,
            })),
            data_root,
        }
    }

    pub async fn snapshot(&self) -> DesktopGateSnapshot {
        self.snapshot.read().await.clone()
    }

    pub async fn refresh_production(&self) -> Result<DesktopGateSnapshot, ControlPlaneError> {
        if cfg!(debug_assertions)
            && std::env::var("DEBRIX_GATE_ENABLE_IN_DEBUG").as_deref() != Ok("true")
        {
            return Ok(self.snapshot().await);
        }
        let client = HttpControlPlaneClient::production()?;
        self.refresh_with(&client).await?;
        Ok(self.snapshot().await)
    }

    async fn refresh_with(&self, client: &dyn ControlPlaneClient) -> Result<(), ControlPlaneError> {
        {
            let mut snapshot = self.snapshot.write().await;
            snapshot.status = GateFetchStatus::Refreshing;
            snapshot.last_error = None;
        }
        let result = async {
            let installation_id = load_or_create_installation_id(&self.data_root)?;
            let request = BootstrapRequest::production(installation_id);
            let response = client.bootstrap(&request).await?;
            let cached = CachedGatePolicy {
                received_at: Utc::now().to_rfc3339(),
                request_id: Some(response.request_id),
                policy: response.policy,
            };
            let bytes = serde_json::to_vec_pretty(&cached).map_err(|_| {
                ControlPlaneError::safety(
                    "POLICY_CACHE_SERIALIZATION_FAILED",
                    "The last valid control-plane policy could not be cached.",
                )
            })?;
            atomic_write_private(&self.data_root.join(POLICY_CACHE_FILE), &bytes)?;
            Ok::<_, ControlPlaneError>(cached)
        }
        .await;

        let mut snapshot = self.snapshot.write().await;
        match result {
            Ok(cache) => {
                snapshot.status = GateFetchStatus::Ready;
                snapshot.last_valid_policy = Some(cache);
                snapshot.last_error = None;
                Ok(())
            }
            Err(error) => {
                snapshot.status = GateFetchStatus::Degraded;
                snapshot.last_error = Some(error.clone());
                Err(error)
            }
        }
    }
}

fn load_cached_policy(data_root: &Path) -> Result<Option<CachedGatePolicy>, ControlPlaneError> {
    let path = data_root.join(POLICY_CACHE_FILE);
    if !path.exists() {
        return Ok(None);
    }
    let bytes = fs::read(path).map_err(|_| {
        ControlPlaneError::safety(
            "POLICY_CACHE_UNREADABLE",
            "The last valid control-plane policy could not be read.",
        )
    })?;
    let mut cache: CachedGatePolicy = serde_json::from_slice(&bytes).map_err(|_| {
        ControlPlaneError::safety(
            "POLICY_CACHE_INVALID",
            "The cached control-plane policy is invalid.",
        )
    })?;
    DateTime::parse_from_rfc3339(&cache.received_at).map_err(|_| {
        ControlPlaneError::safety(
            "POLICY_CACHE_TIME_INVALID",
            "The cached control-plane policy has an invalid timestamp.",
        )
    })?;
    let current = parse_version(env!("CARGO_PKG_VERSION"), "INVALID_CLIENT_VERSION")?;
    let latest = parse_version(&cache.policy.latest_version, "POLICY_CACHE_VERSION_INVALID")?;
    let minimum = parse_version(
        &cache.policy.minimum_supported_version,
        "POLICY_CACHE_MINIMUM_INVALID",
    )?;
    if minimum > latest
        || cache.policy.offline_grace_seconds > 604_800
        || cache.policy.disabled_features.len() > 128
        || cache.policy.disabled_features.iter().any(|feature| {
            feature.is_empty()
                || feature.len() > 128
                || !feature
                    .chars()
                    .all(|character| character.is_alphanumeric() || "._-".contains(character))
        })
    {
        return Err(ControlPlaneError::safety(
            "POLICY_CACHE_INVALID",
            "The cached control-plane policy is invalid.",
        ));
    }
    cache.policy.update_policy = calculate_update_policy(&current, &latest, &minimum);
    Ok(Some(cache))
}

fn atomic_write_private(path: &Path, bytes: &[u8]) -> Result<(), ControlPlaneError> {
    let parent = path.parent().ok_or_else(|| {
        ControlPlaneError::safety(
            "LOCAL_STATE_PATH_INVALID",
            "The local control-plane state path is invalid.",
        )
    })?;
    fs::create_dir_all(parent).map_err(|_| {
        ControlPlaneError::safety(
            "LOCAL_STATE_DIRECTORY_FAILED",
            "The local control-plane state directory could not be prepared.",
        )
    })?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("desktop-gate-state");
    let temp = parent.join(format!(".{file_name}.{}.tmp", Uuid::new_v4()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temp).map_err(|_| {
        ControlPlaneError::safety(
            "LOCAL_STATE_TEMP_FAILED",
            "The local control-plane state could not be prepared.",
        )
    })?;
    let write_result = file.write_all(bytes).and_then(|_| file.sync_all());
    if write_result.is_err() {
        let _ = fs::remove_file(&temp);
        return Err(ControlPlaneError::safety(
            "LOCAL_STATE_WRITE_FAILED",
            "The local control-plane state could not be persisted.",
        ));
    }
    drop(file);
    fs::rename(&temp, path).map_err(|_| {
        let _ = fs::remove_file(&temp);
        ControlPlaneError::safety(
            "LOCAL_STATE_PROMOTION_FAILED",
            "The local control-plane state could not be promoted atomically.",
        )
    })?;
    sync_parent(parent);
    Ok(())
}

fn sync_parent(parent: &Path) {
    if let Ok(directory) = File::open(parent) {
        let _ = directory.sync_all();
    }
}

pub(crate) fn macos_version() -> String {
    #[cfg(target_os = "macos")]
    {
        if let Ok(output) = std::process::Command::new("/usr/bin/sw_vers")
            .arg("-productVersion")
            .output()
        {
            if output.status.success() {
                let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !version.is_empty() {
                    return version;
                }
            }
        }
    }
    "unknown".to_string()
}

pub fn spawn_production_refresh(state: DesktopGateState) {
    if cfg!(debug_assertions)
        && std::env::var("DEBRIX_GATE_ENABLE_IN_DEBUG").as_deref() != Ok("true")
    {
        return;
    }
    tauri::async_runtime::spawn(async move {
        // Deliberately do not log the request, installation ID, response, or
        // cached policy. The typed snapshot is available to diagnostics only.
        if let Err(error) = state.refresh_production().await {
            let mut snapshot = state.snapshot.write().await;
            snapshot.status = GateFetchStatus::Degraded;
            snapshot.last_error = Some(error);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[derive(Clone)]
    struct FixtureClient {
        response: Result<BootstrapResponse, ControlPlaneError>,
    }

    #[async_trait]
    impl ControlPlaneClient for FixtureClient {
        async fn bootstrap(
            &self,
            _request: &BootstrapRequest,
        ) -> Result<BootstrapResponse, ControlPlaneError> {
            self.response.clone()
        }
    }

    fn request(version: &str) -> BootstrapRequest {
        BootstrapRequest {
            installation_id: Uuid::nil(),
            app_version: version.to_string(),
            platform: Platform::Macos,
            architecture: Architecture::Arm64,
            os_version: "26.5.1".to_string(),
        }
    }

    fn response(policy: UpdatePolicy) -> BootstrapResponse {
        BootstrapResponse {
            api_version: API_VERSION.to_string(),
            request_id: Uuid::new_v4(),
            server_time: Utc::now().to_rfc3339(),
            auth: BootstrapAuth { required: true },
            policy: GatePolicy {
                release_channel: ReleaseChannel::Gate,
                latest_version: "0.2.0".to_string(),
                minimum_supported_version: "0.1.0".to_string(),
                update_policy: policy,
                offline_grace_seconds: 259_200,
                disabled_features: Vec::new(),
                config_version: 1,
            },
        }
    }

    #[test]
    fn policy_contract_covers_none_optional_major_and_minimum() {
        let v010 = Version::parse("0.1.0").unwrap();
        let v011 = Version::parse("0.1.1").unwrap();
        let v020 = Version::parse("0.2.0").unwrap();
        let v100 = Version::parse("1.0.0").unwrap();
        assert_eq!(
            calculate_update_policy(&v010, &v010, &v010),
            UpdatePolicy::None
        );
        assert_eq!(
            calculate_update_policy(&v010, &v011, &v010),
            UpdatePolicy::Optional
        );
        assert_eq!(
            calculate_update_policy(&v010, &v020, &v010),
            UpdatePolicy::Optional
        );
        assert_eq!(
            calculate_update_policy(&v010, &v100, &v010),
            UpdatePolicy::Required
        );
        assert_eq!(
            calculate_update_policy(&v010, &v020, &Version::parse("0.1.1").unwrap()),
            UpdatePolicy::Required
        );
    }

    #[test]
    fn additive_fields_are_ignored_but_unknown_safety_enum_is_rejected() {
        let parsed: BootstrapResponse =
            serde_json::from_str(include_str!("../tests/fixtures/desktop_gate/additive.json"))
                .unwrap();
        parsed.validate(&request("0.1.0")).unwrap();

        assert!(serde_json::from_str::<BootstrapResponse>(include_str!(
            "../tests/fixtures/desktop_gate/unknown-enum.json"
        ))
        .is_err());
    }

    #[test]
    fn malformed_or_inconsistent_safety_fields_fail_closed() {
        assert!(serde_json::from_str::<BootstrapResponse>(include_str!(
            "../tests/fixtures/desktop_gate/malformed.json"
        ))
        .is_err());
        let mut invalid = response(UpdatePolicy::None);
        invalid.policy.latest_version = "not-semver".to_string();
        assert_eq!(
            invalid.validate(&request("0.1.0")).unwrap_err().code,
            "INVALID_LATEST_VERSION"
        );

        let inconsistent = response(UpdatePolicy::Required);
        assert_eq!(
            inconsistent.validate(&request("0.1.0")).unwrap_err().code,
            "INCONSISTENT_UPDATE_POLICY"
        );
    }

    #[test]
    fn valid_shared_fixture_matches_the_runtime_contract() {
        let parsed: BootstrapResponse =
            serde_json::from_str(include_str!("../tests/fixtures/desktop_gate/valid.json"))
                .unwrap();
        parsed.validate(&request("0.1.0")).unwrap();
    }

    #[test]
    fn installation_id_is_random_persistent_and_private() {
        let temp = TempDir::new().unwrap();
        let first = load_or_create_installation_id(temp.path()).unwrap();
        let second = load_or_create_installation_id(temp.path()).unwrap();
        assert_eq!(first, second);
        assert_ne!(first, Uuid::nil());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(temp.path().join(INSTALLATION_FILE))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
    }

    #[tokio::test]
    async fn fixture_adapter_atomically_caches_last_valid_policy() {
        let temp = TempDir::new().unwrap();
        let state = DesktopGateState::load(temp.path().to_path_buf());
        let client = FixtureClient {
            response: Ok(response(UpdatePolicy::Optional)),
        };
        state.refresh_with(&client).await.unwrap();

        let snapshot = state.snapshot().await;
        assert_eq!(snapshot.status, GateFetchStatus::Ready);
        assert_eq!(
            snapshot.last_valid_policy.unwrap().policy.update_policy,
            UpdatePolicy::Optional
        );
        assert!(temp.path().join(POLICY_CACHE_FILE).is_file());
        assert!(temp.path().join(INSTALLATION_FILE).is_file());
        assert!(!temp
            .path()
            .read_dir()
            .unwrap()
            .flatten()
            .any(|entry| entry.file_name().to_string_lossy().ends_with(".tmp")));
    }

    #[tokio::test]
    async fn failed_refresh_retains_last_valid_cache() {
        let temp = TempDir::new().unwrap();
        let state = DesktopGateState::load(temp.path().to_path_buf());
        state
            .refresh_with(&FixtureClient {
                response: Ok(response(UpdatePolicy::Optional)),
            })
            .await
            .unwrap();
        let error = ControlPlaneError::transport(true);
        state
            .refresh_with(&FixtureClient {
                response: Err(error.clone()),
            })
            .await
            .unwrap_err();

        let snapshot = state.snapshot().await;
        assert_eq!(snapshot.status, GateFetchStatus::Degraded);
        assert!(snapshot.last_valid_policy.is_some());
        assert_eq!(snapshot.last_error.unwrap().code, error.code);
    }
}
