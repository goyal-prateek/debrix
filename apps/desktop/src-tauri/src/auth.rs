//! Rust-only authentication boundary for the Debrix Desktop Gate.

use async_trait::async_trait;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{DateTime, Utc};
use reqwest::{redirect::Policy as RedirectPolicy, Method, StatusCode, Url};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::RwLock;
use uuid::Uuid;

use crate::control_plane::{load_or_create_installation_id, macos_version};
use crate::telemetry_identity::TelemetryIdentityState;

const PRODUCTION_AUTH_BASE_URL: &str = "https://api.debrix.io/www/desktop-gate/v1/";
const KEYCHAIN_SERVICE: &str = "io.debrix.app.desktop-gate";
const KEYCHAIN_ACCOUNT: &str = "session";
const MAX_RESPONSE_BYTES: usize = 1_048_576;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const TOTAL_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredCredentials {
    account_id: Uuid,
    installation_id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    email: Option<String>,
    access_token: String,
    access_expires_at: String,
    refresh_token: String,
    session_expires_at: String,
}

impl StoredCredentials {
    fn validate(&self, expected_installation_id: Uuid) -> Result<(), DesktopAuthError> {
        validate_token(&self.access_token)?;
        validate_token(&self.refresh_token)?;
        if self.installation_id != expected_installation_id {
            return Err(DesktopAuthError::safety(
                "AUTH_INSTALLATION_MISMATCH",
                "The stored sign-in session belongs to another installation.",
            ));
        }
        if let Some(email) = &self.email {
            if normalize_email(email.clone())? != *email {
                return Err(DesktopAuthError::safety(
                    "AUTH_EMAIL_INVALID",
                    "The stored sign-in identity is invalid.",
                ));
            }
        }
        validate_expiry_range(&self.access_expires_at, &self.session_expires_at)
    }
}

trait CredentialStore: Send + Sync {
    fn load(&self) -> Result<Option<StoredCredentials>, DesktopAuthError>;
    fn save(&self, credentials: &StoredCredentials) -> Result<(), DesktopAuthError>;
    fn delete(&self) -> Result<(), DesktopAuthError>;
}

struct KeychainCredentialStore;

impl CredentialStore for KeychainCredentialStore {
    fn load(&self) -> Result<Option<StoredCredentials>, DesktopAuthError> {
        #[cfg(target_os = "macos")]
        {
            let entry = keyring::Entry::new(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT)
                .map_err(|_| DesktopAuthError::keychain())?;
            let encoded = match entry.get_password() {
                Ok(value) => value,
                Err(keyring::Error::NoEntry) => return Ok(None),
                Err(_) => return Err(DesktopAuthError::keychain()),
            };
            let credentials = serde_json::from_str(&encoded).map_err(|_| {
                DesktopAuthError::safety(
                    "AUTH_KEYCHAIN_VALUE_INVALID",
                    "The stored sign-in session is invalid.",
                )
            })?;
            Ok(Some(credentials))
        }
        #[cfg(not(target_os = "macos"))]
        {
            Err(DesktopAuthError::keychain())
        }
    }

    fn save(&self, credentials: &StoredCredentials) -> Result<(), DesktopAuthError> {
        #[cfg(target_os = "macos")]
        {
            let encoded =
                serde_json::to_string(credentials).map_err(|_| DesktopAuthError::keychain())?;
            keyring::Entry::new(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT)
                .and_then(|entry| entry.set_password(&encoded))
                .map_err(|_| DesktopAuthError::keychain())
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = credentials;
            Err(DesktopAuthError::keychain())
        }
    }

    fn delete(&self) -> Result<(), DesktopAuthError> {
        #[cfg(target_os = "macos")]
        {
            let entry = keyring::Entry::new(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT)
                .map_err(|_| DesktopAuthError::keychain())?;
            match entry.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(_) => Err(DesktopAuthError::keychain()),
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            Err(DesktopAuthError::keychain())
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DesktopAuthStatus {
    Bypassed,
    SignedOut,
    Authenticating,
    Authenticated,
    Degraded,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopAuthSnapshot {
    pub status: DesktopAuthStatus,
    pub account_id: Option<Uuid>,
    pub installation_id: Option<Uuid>,
    pub access_expires_at: Option<String>,
    pub session_expires_at: Option<String>,
    pub last_error: Option<DesktopAuthError>,
}

impl DesktopAuthSnapshot {
    fn bypassed() -> Self {
        Self {
            status: DesktopAuthStatus::Bypassed,
            account_id: None,
            installation_id: None,
            access_expires_at: None,
            session_expires_at: None,
            last_error: None,
        }
    }

    fn signed_out(installation_id: Option<Uuid>) -> Self {
        Self {
            status: DesktopAuthStatus::SignedOut,
            account_id: None,
            installation_id,
            access_expires_at: None,
            session_expires_at: None,
            last_error: None,
        }
    }

    fn signed_out_with_error(installation_id: Option<Uuid>, error: DesktopAuthError) -> Self {
        let mut snapshot = Self::signed_out(installation_id);
        snapshot.last_error = Some(error);
        snapshot
    }

    fn authenticated(credentials: &StoredCredentials) -> Self {
        Self {
            status: DesktopAuthStatus::Authenticated,
            account_id: Some(credentials.account_id),
            installation_id: Some(credentials.installation_id),
            access_expires_at: Some(credentials.access_expires_at.clone()),
            session_expires_at: Some(credentials.session_expires_at.clone()),
            last_error: None,
        }
    }

    fn degraded(installation_id: Option<Uuid>, error: DesktopAuthError) -> Self {
        Self {
            status: DesktopAuthStatus::Degraded,
            account_id: None,
            installation_id,
            access_expires_at: None,
            session_expires_at: None,
            last_error: Some(error),
        }
    }

    fn degraded_with_credentials(credentials: &StoredCredentials, error: DesktopAuthError) -> Self {
        Self {
            status: DesktopAuthStatus::Degraded,
            account_id: Some(credentials.account_id),
            installation_id: Some(credentials.installation_id),
            access_expires_at: Some(credentials.access_expires_at.clone()),
            session_expires_at: Some(credentials.session_expires_at.clone()),
            last_error: Some(error),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopAuthError {
    pub code: String,
    pub message: String,
    pub request_id: Option<Uuid>,
    pub retryable: bool,
}

impl DesktopAuthError {
    fn safety(code: &'static str, message: &'static str) -> Self {
        Self {
            code: code.to_string(),
            message: message.to_string(),
            request_id: None,
            retryable: false,
        }
    }

    fn transport() -> Self {
        Self {
            code: "DESKTOP_AUTH_UNAVAILABLE".to_string(),
            message: "Debrix could not reach the sign-in service safely.".to_string(),
            request_id: None,
            retryable: true,
        }
    }

    fn keychain() -> Self {
        Self::safety(
            "AUTH_KEYCHAIN_UNAVAILABLE",
            "Debrix could not access the macOS Keychain safely.",
        )
    }

    fn response_too_large() -> Self {
        Self::safety(
            "AUTH_RESPONSE_TOO_LARGE",
            "The sign-in service response exceeded the safe size limit.",
        )
    }

    fn is_invalid_session(&self) -> bool {
        matches!(
            self.code.as_str(),
            "SESSION_INVALID_OR_EXPIRED" | "SESSION_REPLAY_DETECTED"
        )
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallationRequest {
    installation_id: Uuid,
    app_version: String,
    platform: &'static str,
    architecture: &'static str,
    os_version: String,
}

impl InstallationRequest {
    fn production(installation_id: Uuid) -> Self {
        Self {
            installation_id,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            platform: "MACOS",
            architecture: "ARM64",
            os_version: macos_version(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RequestCodeRequest {
    email: String,
    #[serde(flatten)]
    installation: InstallationRequest,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestCodeResponse {
    pub accepted: bool,
    pub retry_after_seconds: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VerifyCodeRequest {
    email: String,
    code: String,
    #[serde(flatten)]
    installation: InstallationRequest,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AcknowledgeProbeRequest {
    code: String,
    #[serde(flatten)]
    installation: InstallationRequest,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RedeemHandoffRequest {
    code: String,
    access_token: String,
    refresh_token: String,
    #[serde(flatten)]
    installation: InstallationRequest,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RefreshSessionRequest<'a> {
    installation_id: Uuid,
    refresh_token: &'a str,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SessionTokensResponse {
    account_id: Uuid,
    installation_id: Uuid,
    #[serde(default)]
    email: Option<String>,
    access_token: String,
    access_expires_at: String,
    refresh_token: String,
    session_expires_at: String,
}

impl SessionTokensResponse {
    fn into_credentials(
        self,
        expected_installation_id: Uuid,
        fallback_email: Option<String>,
    ) -> Result<StoredCredentials, DesktopAuthError> {
        let credentials = StoredCredentials {
            account_id: self.account_id,
            installation_id: self.installation_id,
            email: self
                .email
                .or(fallback_email)
                .map(normalize_email)
                .transpose()?,
            access_token: self.access_token,
            access_expires_at: self.access_expires_at,
            refresh_token: self.refresh_token,
            session_expires_at: self.session_expires_at,
        };
        credentials.validate(expected_installation_id)?;
        Ok(credentials)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SessionStatusResponse {
    authenticated: bool,
    account_id: Uuid,
    installation_id: Uuid,
    access_expires_at: String,
    session_expires_at: String,
}

#[async_trait]
trait AuthClient: Send + Sync {
    async fn request_code(
        &self,
        request: &RequestCodeRequest,
    ) -> Result<RequestCodeResponse, DesktopAuthError>;
    async fn verify_code(
        &self,
        request: &VerifyCodeRequest,
    ) -> Result<SessionTokensResponse, DesktopAuthError>;
    async fn refresh(
        &self,
        request: &RefreshSessionRequest<'_>,
    ) -> Result<SessionTokensResponse, DesktopAuthError>;
    async fn session(&self, access_token: &str) -> Result<SessionStatusResponse, DesktopAuthError>;
    async fn logout(&self, access_token: &str) -> Result<(), DesktopAuthError>;
    async fn acknowledge_probe(
        &self,
        request: &AcknowledgeProbeRequest,
        idempotency_key: &str,
    ) -> Result<(), DesktopAuthError>;
    async fn redeem_handoff(
        &self,
        request: &RedeemHandoffRequest,
        idempotency_key: &str,
    ) -> Result<SessionTokensResponse, DesktopAuthError>;
}

struct HttpAuthClient {
    client: reqwest::Client,
    base_url: Url,
}

impl HttpAuthClient {
    fn production() -> Result<Self, DesktopAuthError> {
        let base_url = Url::parse(PRODUCTION_AUTH_BASE_URL).map_err(|_| {
            DesktopAuthError::safety(
                "INVALID_AUTH_URL",
                "The embedded sign-in service URL is invalid.",
            )
        })?;
        if base_url.scheme() != "https" || base_url.host_str() != Some("api.debrix.io") {
            return Err(DesktopAuthError::safety(
                "INVALID_AUTH_ORIGIN",
                "The embedded sign-in service origin is invalid.",
            ));
        }
        let client = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .redirect(RedirectPolicy::none())
            .https_only(true)
            .user_agent(format!("DebrixDesktop/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| DesktopAuthError::transport())?;
        Ok(Self { client, base_url })
    }

    fn endpoint(&self, path: &str) -> Result<Url, DesktopAuthError> {
        self.base_url.join(path).map_err(|_| {
            DesktopAuthError::safety("INVALID_AUTH_URL", "The sign-in service URL is invalid.")
        })
    }

    async fn json_request<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<&impl Serialize>,
        access_token: Option<&str>,
        idempotency_key: Option<&str>,
    ) -> Result<T, DesktopAuthError> {
        let mut request = self.client.request(method, self.endpoint(path)?);
        if let Some(body) = body {
            request = request.json(body);
        }
        if let Some(access_token) = access_token {
            request = request.bearer_auth(access_token);
        }
        if let Some(idempotency_key) = idempotency_key {
            request = request.header("Idempotency-Key", idempotency_key);
        }
        let response = tokio::time::timeout(TOTAL_TIMEOUT, request.send())
            .await
            .map_err(|_| DesktopAuthError::transport())?
            .map_err(|_| DesktopAuthError::transport())?;
        let status = response.status();
        if response
            .content_length()
            .is_some_and(|length| length > MAX_RESPONSE_BYTES as u64)
        {
            return Err(DesktopAuthError::response_too_large());
        }
        let bytes = read_bounded_body(response).await?;
        if !status.is_success() {
            return Err(parse_api_error(status, &bytes));
        }
        serde_json::from_slice(&bytes).map_err(|_| {
            DesktopAuthError::safety(
                "INVALID_AUTH_RESPONSE",
                "Debrix received a malformed sign-in response.",
            )
        })
    }

    async fn empty_request(
        &self,
        method: Method,
        path: &str,
        access_token: &str,
    ) -> Result<(), DesktopAuthError> {
        let response = tokio::time::timeout(
            TOTAL_TIMEOUT,
            self.client
                .request(method, self.endpoint(path)?)
                .bearer_auth(access_token)
                .send(),
        )
        .await
        .map_err(|_| DesktopAuthError::transport())?
        .map_err(|_| DesktopAuthError::transport())?;
        let status = response.status();
        let bytes = read_bounded_body(response).await?;
        if status.is_success() {
            Ok(())
        } else {
            Err(parse_api_error(status, &bytes))
        }
    }
}

#[async_trait]
impl AuthClient for HttpAuthClient {
    async fn request_code(
        &self,
        request: &RequestCodeRequest,
    ) -> Result<RequestCodeResponse, DesktopAuthError> {
        self.json_request(Method::POST, "auth/request-code", Some(request), None, None)
            .await
    }

    async fn verify_code(
        &self,
        request: &VerifyCodeRequest,
    ) -> Result<SessionTokensResponse, DesktopAuthError> {
        self.json_request(Method::POST, "auth/verify-code", Some(request), None, None)
            .await
    }

    async fn refresh(
        &self,
        request: &RefreshSessionRequest<'_>,
    ) -> Result<SessionTokensResponse, DesktopAuthError> {
        self.json_request(Method::POST, "auth/refresh", Some(request), None, None)
            .await
    }

    async fn session(&self, access_token: &str) -> Result<SessionStatusResponse, DesktopAuthError> {
        self.json_request::<SessionStatusResponse>(
            Method::GET,
            "auth/session",
            None::<&()>,
            Some(access_token),
            None,
        )
        .await
    }

    async fn logout(&self, access_token: &str) -> Result<(), DesktopAuthError> {
        self.empty_request(Method::POST, "auth/logout", access_token)
            .await
    }

    async fn acknowledge_probe(
        &self,
        request: &AcknowledgeProbeRequest,
        idempotency_key: &str,
    ) -> Result<(), DesktopAuthError> {
        let response: serde_json::Value = self
            .json_request(
                Method::POST,
                "invitations/probes/acknowledge",
                Some(request),
                None,
                Some(idempotency_key),
            )
            .await?;
        if response
            .get("acknowledged")
            .and_then(|value| value.as_bool())
            == Some(true)
        {
            Ok(())
        } else {
            Err(DesktopAuthError::safety(
                "INVALID_PROBE_RESPONSE",
                "Debrix received an invalid desktop detection response.",
            ))
        }
    }

    async fn redeem_handoff(
        &self,
        request: &RedeemHandoffRequest,
        idempotency_key: &str,
    ) -> Result<SessionTokensResponse, DesktopAuthError> {
        self.json_request(
            Method::POST,
            "auth/handoffs/redeem",
            Some(request),
            None,
            Some(idempotency_key),
        )
        .await
    }
}

#[derive(Deserialize)]
struct ErrorEnvelope {
    error: ErrorBody,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ErrorBody {
    code: String,
    message: String,
    request_id: Uuid,
    retryable: bool,
}

async fn read_bounded_body(mut response: reqwest::Response) -> Result<Vec<u8>, DesktopAuthError> {
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| DesktopAuthError::transport())?
    {
        if body.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
            return Err(DesktopAuthError::response_too_large());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn parse_api_error(status: StatusCode, bytes: &[u8]) -> DesktopAuthError {
    if let Ok(envelope) = serde_json::from_slice::<ErrorEnvelope>(bytes) {
        return DesktopAuthError {
            code: sanitize_machine_code(&envelope.error.code),
            message: sanitize_user_message(&envelope.error.message),
            request_id: Some(envelope.error.request_id),
            retryable: envelope.error.retryable,
        };
    }
    DesktopAuthError {
        code: "DESKTOP_AUTH_HTTP_ERROR".to_string(),
        message: "The sign-in service rejected the request safely.".to_string(),
        request_id: None,
        retryable: matches!(
            status,
            StatusCode::REQUEST_TIMEOUT
                | StatusCode::TOO_MANY_REQUESTS
                | StatusCode::INTERNAL_SERVER_ERROR
                | StatusCode::BAD_GATEWAY
                | StatusCode::SERVICE_UNAVAILABLE
                | StatusCode::GATEWAY_TIMEOUT
        ),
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
        "DESKTOP_AUTH_ERROR".to_string()
    }
}

fn sanitize_user_message(value: &str) -> String {
    let sanitized: String = value
        .chars()
        .filter(|character| !character.is_control() || character.is_whitespace())
        .take(512)
        .collect();
    if sanitized.trim().is_empty() {
        "The sign-in service rejected the request safely.".to_string()
    } else {
        sanitized
    }
}

fn validate_token(token: &str) -> Result<(), DesktopAuthError> {
    if (43..=128).contains(&token.len())
        && token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    {
        Ok(())
    } else {
        Err(DesktopAuthError::safety(
            "INVALID_AUTH_TOKEN",
            "The sign-in service returned an invalid session credential.",
        ))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PrivateInvitationDeepLink {
    Probe(String),
    Handoff(String),
}

pub fn is_private_invitation_url(url: &Url) -> bool {
    url.scheme() == "debrix"
        && matches!(
            (url.host_str(), url.path()),
            (Some("invite"), "/probe") | (Some("auth"), "/handoff")
        )
}

fn parse_private_invitation_url(url: &Url) -> Result<PrivateInvitationDeepLink, DesktopAuthError> {
    if !is_private_invitation_url(url)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || url.query().is_some()
    {
        return Err(DesktopAuthError::safety(
            "INVALID_INVITATION_DEEP_LINK",
            "The private Debrix link is invalid or incomplete.",
        ));
    }
    let code = url.fragment().unwrap_or_default();
    validate_token(code).map_err(|_| {
        DesktopAuthError::safety(
            "INVALID_INVITATION_DEEP_LINK",
            "The private Debrix link is invalid or incomplete.",
        )
    })?;
    match (url.host_str(), url.path()) {
        (Some("invite"), "/probe") => Ok(PrivateInvitationDeepLink::Probe(code.to_string())),
        (Some("auth"), "/handoff") => Ok(PrivateInvitationDeepLink::Handoff(code.to_string())),
        _ => Err(DesktopAuthError::safety(
            "INVALID_INVITATION_DEEP_LINK",
            "The private Debrix link is invalid or incomplete.",
        )),
    }
}

fn derive_handoff_token(code: &str, label: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(label);
    hasher.update([0]);
    hasher.update(code.as_bytes());
    URL_SAFE_NO_PAD.encode(hasher.finalize())
}

fn invitation_idempotency_key(kind: &str, code: &str) -> String {
    let digest = hex::encode(Sha256::digest(code.as_bytes()));
    format!("{kind}-{}", &digest[..32])
}

fn validate_expiry_range(
    access_expires_at: &str,
    session_expires_at: &str,
) -> Result<(), DesktopAuthError> {
    let access = DateTime::parse_from_rfc3339(access_expires_at).map_err(|_| {
        DesktopAuthError::safety(
            "INVALID_AUTH_EXPIRY",
            "The sign-in service returned an invalid session expiry.",
        )
    })?;
    let session = DateTime::parse_from_rfc3339(session_expires_at).map_err(|_| {
        DesktopAuthError::safety(
            "INVALID_AUTH_EXPIRY",
            "The sign-in service returned an invalid session expiry.",
        )
    })?;
    if access > session {
        return Err(DesktopAuthError::safety(
            "INVALID_AUTH_EXPIRY",
            "The sign-in service returned an invalid session expiry range.",
        ));
    }
    if session <= Utc::now() {
        return Err(DesktopAuthError::safety(
            "AUTH_SESSION_EXPIRED",
            "The sign-in session has expired.",
        ));
    }
    Ok(())
}

fn normalize_email(value: String) -> Result<String, DesktopAuthError> {
    let normalized = value.trim().to_lowercase();
    if (3..=320).contains(&normalized.len())
        && normalized.contains('@')
        && !normalized.chars().any(char::is_whitespace)
    {
        Ok(normalized)
    } else {
        Err(DesktopAuthError::safety(
            "INVALID_EMAIL",
            "Enter a valid invited email address.",
        ))
    }
}

#[derive(Clone)]
pub struct DesktopAuthState {
    snapshot: Arc<RwLock<DesktopAuthSnapshot>>,
    credentials: Arc<RwLock<Option<StoredCredentials>>>,
    installation_id: Option<Uuid>,
    store: Arc<dyn CredentialStore>,
    client: Option<Arc<dyn AuthClient>>,
    telemetry_identity: TelemetryIdentityState,
}

impl DesktopAuthState {
    pub fn production(data_root: &Path, telemetry_identity: TelemetryIdentityState) -> Self {
        if cfg!(debug_assertions)
            && std::env::var("DEBRIX_GATE_ENABLE_IN_DEBUG").as_deref() != Ok("true")
        {
            return Self {
                snapshot: Arc::new(RwLock::new(DesktopAuthSnapshot::bypassed())),
                credentials: Arc::new(RwLock::new(None)),
                installation_id: None,
                store: Arc::new(KeychainCredentialStore),
                client: None,
                telemetry_identity,
            };
        }
        let installation =
            load_or_create_installation_id(data_root).map_err(|error| DesktopAuthError {
                code: error.code,
                message: error.message,
                request_id: error.request_id,
                retryable: error.retryable,
            });
        let store: Arc<dyn CredentialStore> = Arc::new(KeychainCredentialStore);
        let client =
            HttpAuthClient::production().map(|value| Arc::new(value) as Arc<dyn AuthClient>);
        let (installation_id, initial_error) = match (installation, client.as_ref()) {
            (Ok(value), Ok(_)) => (Some(value), None),
            (Err(error), _) => (None, Some(error)),
            (Ok(value), Err(error)) => (Some(value), Some(error.clone())),
        };
        let loaded = if initial_error.is_none() {
            store.load().and_then(|value| {
                if let (Some(credentials), Some(expected)) = (value.as_ref(), installation_id) {
                    credentials.validate(expected)?;
                }
                Ok(value)
            })
        } else {
            Ok(None)
        };
        let (credentials, snapshot) = match (loaded, initial_error) {
            (Ok(Some(credentials)), None) => (
                Some(credentials),
                DesktopAuthSnapshot {
                    status: DesktopAuthStatus::Authenticating,
                    account_id: None,
                    installation_id,
                    access_expires_at: None,
                    session_expires_at: None,
                    last_error: None,
                },
            ),
            (Ok(None), None) => (None, DesktopAuthSnapshot::signed_out(installation_id)),
            (Err(error), _) | (_, Some(error)) => {
                (None, DesktopAuthSnapshot::degraded(installation_id, error))
            }
        };
        if let Some(credentials) = credentials.as_ref() {
            telemetry_identity.identify(credentials.account_id, credentials.email.clone());
        }
        Self {
            snapshot: Arc::new(RwLock::new(snapshot)),
            credentials: Arc::new(RwLock::new(credentials)),
            installation_id,
            store,
            client: client.ok(),
            telemetry_identity,
        }
    }

    pub async fn snapshot(&self) -> DesktopAuthSnapshot {
        self.snapshot.read().await.clone()
    }

    pub(crate) async fn access_token_for_update(&self) -> Result<String, DesktopAuthError> {
        self.credentials
            .read()
            .await
            .as_ref()
            .map(|credentials| credentials.access_token.clone())
            .ok_or_else(|| {
                DesktopAuthError::safety("AUTH_REQUIRED", "Sign in to download this update.")
            })
    }

    pub async fn request_code(
        &self,
        email: String,
    ) -> Result<RequestCodeResponse, DesktopAuthError> {
        let installation_id = self.require_installation_id()?;
        let client = self.require_client()?;
        client
            .request_code(&RequestCodeRequest {
                email: normalize_email(email)?,
                installation: InstallationRequest::production(installation_id),
            })
            .await
    }

    pub async fn verify_code(
        &self,
        email: String,
        code: String,
    ) -> Result<DesktopAuthSnapshot, DesktopAuthError> {
        if code.len() != 6 || !code.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(DesktopAuthError::safety(
                "INVALID_LOGIN_CODE",
                "Enter the six-digit sign-in code.",
            ));
        }
        let installation_id = self.require_installation_id()?;
        let client = self.require_client()?;
        {
            let mut snapshot = self.snapshot.write().await;
            snapshot.status = DesktopAuthStatus::Authenticating;
            snapshot.last_error = None;
        }
        let email = normalize_email(email)?;
        let response = client
            .verify_code(&VerifyCodeRequest {
                email: email.clone(),
                code,
                installation: InstallationRequest::production(installation_id),
            })
            .await;
        let response = match response {
            Ok(response) => response,
            Err(error) => {
                *self.snapshot.write().await = DesktopAuthSnapshot::signed_out_with_error(
                    Some(installation_id),
                    error.clone(),
                );
                return Err(error);
            }
        };
        self.accept_credentials(response.into_credentials(installation_id, Some(email))?)
            .await
    }

    pub async fn refresh(&self) -> Result<DesktopAuthSnapshot, DesktopAuthError> {
        let installation_id = self.require_installation_id()?;
        let credentials = self.credentials.read().await.clone().ok_or_else(|| {
            DesktopAuthError::safety("AUTH_REQUIRED", "Sign in to continue using Debrix.")
        })?;
        let response = self
            .require_client()?
            .refresh(&RefreshSessionRequest {
                installation_id,
                refresh_token: &credentials.refresh_token,
            })
            .await;
        match response {
            Ok(response) => {
                self.accept_credentials(
                    response.into_credentials(installation_id, credentials.email.clone())?,
                )
                .await
            }
            Err(error) if error.is_invalid_session() => {
                self.clear_credentials().await?;
                Err(error)
            }
            Err(error) => {
                let mut snapshot = self.snapshot.write().await;
                *snapshot =
                    DesktopAuthSnapshot::degraded_with_credentials(&credentials, error.clone());
                Err(error)
            }
        }
    }

    pub async fn logout(&self) -> Result<DesktopAuthSnapshot, DesktopAuthError> {
        let access_token = self
            .credentials
            .read()
            .await
            .as_ref()
            .map(|credentials| credentials.access_token.clone());
        if let (Some(client), Some(access_token)) = (self.client.as_ref(), access_token.as_ref()) {
            let _ = client.logout(access_token).await;
        }
        self.clear_credentials().await?;
        Ok(self.snapshot().await)
    }

    pub async fn handle_private_invitation_url(
        &self,
        url: &Url,
    ) -> Result<DesktopAuthSnapshot, DesktopAuthError> {
        let installation_id = self.require_installation_id()?;
        let client = self.require_client()?;
        match parse_private_invitation_url(url)? {
            PrivateInvitationDeepLink::Probe(code) => {
                client
                    .acknowledge_probe(
                        &AcknowledgeProbeRequest {
                            code: code.clone(),
                            installation: InstallationRequest::production(installation_id),
                        },
                        &invitation_idempotency_key("probe", &code),
                    )
                    .await?;
                Ok(self.snapshot().await)
            }
            PrivateInvitationDeepLink::Handoff(code) => {
                {
                    let mut snapshot = self.snapshot.write().await;
                    snapshot.status = DesktopAuthStatus::Authenticating;
                    snapshot.last_error = None;
                }
                let access_token = derive_handoff_token(&code, b"debrix-access-v1");
                let refresh_token = derive_handoff_token(&code, b"debrix-refresh-v1");
                let response = client
                    .redeem_handoff(
                        &RedeemHandoffRequest {
                            code: code.clone(),
                            access_token,
                            refresh_token,
                            installation: InstallationRequest::production(installation_id),
                        },
                        &invitation_idempotency_key("handoff", &code),
                    )
                    .await;
                let response = match response {
                    Ok(response) => response,
                    Err(error) => {
                        *self.snapshot.write().await = DesktopAuthSnapshot::signed_out_with_error(
                            Some(installation_id),
                            error.clone(),
                        );
                        return Err(error);
                    }
                };
                self.accept_credentials(response.into_credentials(installation_id, None)?)
                    .await
            }
        }
    }

    pub async fn redeem_private_handoff_code(
        &self,
        code: &str,
    ) -> Result<DesktopAuthSnapshot, DesktopAuthError> {
        validate_token(code).map_err(|_| {
            DesktopAuthError::safety(
                "INVALID_INVITATION_DEEP_LINK",
                "The private Debrix handoff code is invalid or incomplete.",
            )
        })?;
        let url = Url::parse(&format!("debrix://auth/handoff#{code}")).map_err(|_| {
            DesktopAuthError::safety(
                "INVALID_INVITATION_DEEP_LINK",
                "The private Debrix handoff code is invalid or incomplete.",
            )
        })?;
        self.handle_private_invitation_url(&url).await
    }

    async fn restore(&self) {
        let credentials = self.credentials.read().await.clone();
        let (Some(credentials), Some(installation_id), Some(client)) =
            (credentials, self.installation_id, self.client.as_ref())
        else {
            return;
        };
        match client.session(&credentials.access_token).await {
            Ok(status)
                if status.authenticated
                    && status.account_id == credentials.account_id
                    && status.installation_id == installation_id
                    && validate_expiry_range(
                        &status.access_expires_at,
                        &status.session_expires_at,
                    )
                    .is_ok() =>
            {
                let mut refreshed = credentials;
                refreshed.access_expires_at = status.access_expires_at;
                refreshed.session_expires_at = status.session_expires_at;
                let _ = self.accept_credentials(refreshed).await;
            }
            Err(error) if error.is_invalid_session() => {
                let _ = self.refresh().await;
            }
            Err(error) => {
                let mut snapshot = self.snapshot.write().await;
                *snapshot = DesktopAuthSnapshot::degraded_with_credentials(&credentials, error);
            }
            _ => {
                let _ = self.clear_credentials().await;
            }
        }
    }

    async fn accept_credentials(
        &self,
        credentials: StoredCredentials,
    ) -> Result<DesktopAuthSnapshot, DesktopAuthError> {
        if let Err(error) = self.store.save(&credentials) {
            *self.snapshot.write().await =
                DesktopAuthSnapshot::degraded(self.installation_id, error.clone());
            return Err(error);
        }
        *self.credentials.write().await = Some(credentials.clone());
        self.telemetry_identity
            .identify(credentials.account_id, credentials.email.clone());
        let snapshot = DesktopAuthSnapshot::authenticated(&credentials);
        *self.snapshot.write().await = snapshot.clone();
        Ok(snapshot)
    }

    async fn clear_credentials(&self) -> Result<(), DesktopAuthError> {
        self.store.delete()?;
        *self.credentials.write().await = None;
        self.telemetry_identity.sign_out();
        *self.snapshot.write().await = DesktopAuthSnapshot::signed_out(self.installation_id);
        Ok(())
    }

    fn require_installation_id(&self) -> Result<Uuid, DesktopAuthError> {
        self.installation_id.ok_or_else(|| {
            DesktopAuthError::safety(
                "INSTALLATION_ID_UNAVAILABLE",
                "The installation identity is unavailable.",
            )
        })
    }

    fn require_client(&self) -> Result<&Arc<dyn AuthClient>, DesktopAuthError> {
        self.client.as_ref().ok_or_else(DesktopAuthError::transport)
    }
}

pub fn spawn_session_restore(state: DesktopAuthState) {
    tauri::async_runtime::spawn(async move {
        state.restore().await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct MemoryCredentialStore {
        value: Mutex<Option<StoredCredentials>>,
    }

    impl CredentialStore for MemoryCredentialStore {
        fn load(&self) -> Result<Option<StoredCredentials>, DesktopAuthError> {
            Ok(self.value.lock().unwrap().clone())
        }

        fn save(&self, credentials: &StoredCredentials) -> Result<(), DesktopAuthError> {
            *self.value.lock().unwrap() = Some(credentials.clone());
            Ok(())
        }

        fn delete(&self) -> Result<(), DesktopAuthError> {
            *self.value.lock().unwrap() = None;
            Ok(())
        }
    }

    struct FixtureAuthClient {
        installation_id: Uuid,
    }

    impl FixtureAuthClient {
        fn tokens(&self) -> SessionTokensResponse {
            SessionTokensResponse {
                account_id: Uuid::new_v4(),
                installation_id: self.installation_id,
                email: Some("person@example.com".to_string()),
                access_token: "a".repeat(43),
                access_expires_at: "2026-07-30T03:00:00Z".to_string(),
                refresh_token: "r".repeat(43),
                session_expires_at: "2026-08-29T03:00:00Z".to_string(),
            }
        }
    }

    #[async_trait]
    impl AuthClient for FixtureAuthClient {
        async fn request_code(
            &self,
            _request: &RequestCodeRequest,
        ) -> Result<RequestCodeResponse, DesktopAuthError> {
            Ok(RequestCodeResponse {
                accepted: true,
                retry_after_seconds: 60,
            })
        }

        async fn verify_code(
            &self,
            _request: &VerifyCodeRequest,
        ) -> Result<SessionTokensResponse, DesktopAuthError> {
            Ok(self.tokens())
        }

        async fn refresh(
            &self,
            _request: &RefreshSessionRequest<'_>,
        ) -> Result<SessionTokensResponse, DesktopAuthError> {
            Ok(self.tokens())
        }

        async fn session(
            &self,
            _access_token: &str,
        ) -> Result<SessionStatusResponse, DesktopAuthError> {
            let tokens = self.tokens();
            Ok(SessionStatusResponse {
                authenticated: true,
                account_id: tokens.account_id,
                installation_id: tokens.installation_id,
                access_expires_at: tokens.access_expires_at,
                session_expires_at: tokens.session_expires_at,
            })
        }

        async fn logout(&self, _access_token: &str) -> Result<(), DesktopAuthError> {
            Ok(())
        }

        async fn acknowledge_probe(
            &self,
            _request: &AcknowledgeProbeRequest,
            _idempotency_key: &str,
        ) -> Result<(), DesktopAuthError> {
            Ok(())
        }

        async fn redeem_handoff(
            &self,
            request: &RedeemHandoffRequest,
            _idempotency_key: &str,
        ) -> Result<SessionTokensResponse, DesktopAuthError> {
            let mut tokens = self.tokens();
            tokens.access_token = request.access_token.clone();
            tokens.refresh_token = request.refresh_token.clone();
            Ok(tokens)
        }
    }

    fn state(installation_id: Uuid, store: Arc<MemoryCredentialStore>) -> DesktopAuthState {
        DesktopAuthState {
            snapshot: Arc::new(RwLock::new(DesktopAuthSnapshot::signed_out(Some(
                installation_id,
            )))),
            credentials: Arc::new(RwLock::new(None)),
            installation_id: Some(installation_id),
            store,
            client: Some(Arc::new(FixtureAuthClient { installation_id })),
            telemetry_identity: TelemetryIdentityState::new(Some(installation_id)),
        }
    }

    #[test]
    fn private_invitation_links_are_strict_and_never_accept_query_secrets() {
        let probe = Url::parse(&format!("debrix://invite/probe#{}", "p".repeat(43))).unwrap();
        assert_eq!(
            parse_private_invitation_url(&probe).unwrap(),
            PrivateInvitationDeepLink::Probe("p".repeat(43))
        );
        let handoff = Url::parse(&format!("debrix://auth/handoff#{}", "h".repeat(43))).unwrap();
        assert_eq!(
            parse_private_invitation_url(&handoff).unwrap(),
            PrivateInvitationDeepLink::Handoff("h".repeat(43))
        );
        for invalid in [
            "debrix://invite/probe",
            "debrix://invite/probe?code=secret",
            "debrix://invite/probe#short",
            "https://debrix.io/invite#secret",
        ] {
            assert!(parse_private_invitation_url(&Url::parse(invalid).unwrap()).is_err());
        }
    }

    #[test]
    fn handoff_credentials_are_deterministic_distinct_and_opaque() {
        let code = "h".repeat(43);
        let access = derive_handoff_token(&code, b"debrix-access-v1");
        let refresh = derive_handoff_token(&code, b"debrix-refresh-v1");
        assert_eq!(access.len(), 43);
        assert_eq!(refresh.len(), 43);
        assert_ne!(access, refresh);
        assert_eq!(access, derive_handoff_token(&code, b"debrix-access-v1"));
        validate_token(&access).unwrap();
        validate_token(&refresh).unwrap();
    }

    #[tokio::test]
    async fn handoff_redemption_persists_derived_credentials_without_exposing_code() {
        let installation_id = Uuid::new_v4();
        let store = Arc::new(MemoryCredentialStore::default());
        let state = state(installation_id, store.clone());
        let code = "h".repeat(43);

        let snapshot = state.redeem_private_handoff_code(&code).await.unwrap();

        assert_eq!(snapshot.status, DesktopAuthStatus::Authenticated);
        let serialized = serde_json::to_string(&snapshot).unwrap();
        assert!(!serialized.contains(&code));
        let credentials = store.value.lock().unwrap().clone().unwrap();
        assert_eq!(
            credentials.access_token,
            derive_handoff_token(&code, b"debrix-access-v1")
        );
        assert_eq!(
            credentials.refresh_token,
            derive_handoff_token(&code, b"debrix-refresh-v1")
        );
        assert_ne!(credentials.access_token, code);
        assert_ne!(credentials.refresh_token, code);
    }

    #[tokio::test]
    async fn verify_stores_tokens_but_snapshot_exposes_only_sanitized_state() {
        let installation_id = Uuid::new_v4();
        let store = Arc::new(MemoryCredentialStore::default());
        let state = state(installation_id, store.clone());
        let snapshot = state
            .verify_code("invitee@example.com".to_string(), "123456".to_string())
            .await
            .unwrap();
        assert_eq!(snapshot.status, DesktopAuthStatus::Authenticated);
        assert!(snapshot.account_id.is_some());
        let serialized = serde_json::to_string(&snapshot).unwrap();
        assert!(!serialized.contains(&"a".repeat(43)));
        assert!(!serialized.contains(&"r".repeat(43)));
        assert!(!serialized.contains("person@example.com"));
        assert!(store.value.lock().unwrap().is_some());
    }

    #[tokio::test]
    async fn logout_deletes_keychain_credentials() {
        let installation_id = Uuid::new_v4();
        let store = Arc::new(MemoryCredentialStore::default());
        let state = state(installation_id, store.clone());
        state
            .verify_code("invitee@example.com".to_string(), "123456".to_string())
            .await
            .unwrap();
        let snapshot = state.logout().await.unwrap();
        assert_eq!(snapshot.status, DesktopAuthStatus::SignedOut);
        assert!(store.value.lock().unwrap().is_none());
    }

    #[test]
    fn token_and_expiry_validation_fail_closed() {
        assert!(validate_token("too-short").is_err());
        assert!(validate_expiry_range("2026-08-01T00:00:00Z", "2026-07-31T00:00:00Z").is_err());
    }

    #[test]
    fn transient_outage_preserves_only_sanitized_offline_session_state() {
        let credentials = StoredCredentials {
            account_id: Uuid::new_v4(),
            installation_id: Uuid::new_v4(),
            email: Some("person@example.com".to_string()),
            access_token: "a".repeat(43),
            access_expires_at: "2026-07-30T04:00:00Z".to_string(),
            refresh_token: "r".repeat(43),
            session_expires_at: "2026-08-29T04:00:00Z".to_string(),
        };
        let snapshot = DesktopAuthSnapshot::degraded_with_credentials(
            &credentials,
            DesktopAuthError::transport(),
        );
        let serialized = serde_json::to_string(&snapshot).unwrap();
        assert_eq!(snapshot.status, DesktopAuthStatus::Degraded);
        assert_eq!(
            snapshot.session_expires_at.as_deref(),
            Some("2026-08-29T04:00:00Z")
        );
        assert!(!serialized.contains(&credentials.access_token));
        assert!(!serialized.contains(&credentials.refresh_token));
        assert!(!serialized.contains(credentials.email.as_deref().unwrap()));
    }

    #[test]
    fn api_error_sanitization_drops_unsafe_fields() {
        let request_id = Uuid::new_v4();
        let bytes = serde_json::to_vec(&serde_json::json!({
            "error": {
                "code": "bad code",
                "message": "\u{0000}",
                "requestId": request_id,
                "retryable": false,
                "token": "must-not-surface"
            }
        }))
        .unwrap();
        let error = parse_api_error(StatusCode::UNAUTHORIZED, &bytes);
        assert_eq!(error.code, "DESKTOP_AUTH_ERROR");
        assert!(!error.message.contains("must-not-surface"));
    }
}
