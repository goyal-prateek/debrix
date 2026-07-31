//! Authenticated updater boundary. Tokens and private URLs never cross into the webview.

use chrono::{DateTime, Utc};
use reqwest::{redirect::Policy as RedirectPolicy, Url};
use semver::Version;
use serde::Serialize;
use std::time::Duration;
use tauri::{AppHandle, Runtime};
use tauri_plugin_updater::UpdaterExt;

use crate::auth::DesktopAuthState;
use crate::control_plane::{
    CachedGatePolicy, DesktopGateSnapshot, DesktopGateState, GatePolicy, UpdatePolicy,
};

const UPDATE_MANIFEST_URL: &str = "https://api.debrix.io/www/desktop-gate/v1/updates/latest";
const UPDATE_DOWNLOAD_PATH_PREFIX: &str = "/www/desktop-gate/v1/updates/releases/";
const UPDATE_DOWNLOAD_PATH_SUFFIX: &str = "/download";
const RELEASE_BUCKET_HOST: &str =
    "debrix-desktop-releases-390445022785-ap-south-1.s3.ap-south-1.amazonaws.com";
const CLOCK_SKEW_TOLERANCE_SECONDS: i64 = 300;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopUpdateError {
    pub code: String,
    pub message: String,
    pub retryable: bool,
}

impl DesktopUpdateError {
    fn safety(code: &'static str, message: &'static str) -> Self {
        Self {
            code: code.to_string(),
            message: message.to_string(),
            retryable: false,
        }
    }

    fn unavailable() -> Self {
        Self {
            code: "UPDATE_UNAVAILABLE".to_string(),
            message: "Debrix could not download and verify the update safely.".to_string(),
            retryable: true,
        }
    }
}

pub async fn install<R: Runtime>(
    app: &AppHandle<R>,
    auth: &DesktopAuthState,
    gate: &DesktopGateState,
) -> Result<(), DesktopUpdateError> {
    let snapshot = gate.snapshot().await;
    let policy = validated_update_policy(&snapshot, Utc::now())?;
    let access_token = auth.access_token_for_update().await.map_err(|_| {
        DesktopUpdateError::safety(
            "AUTH_REQUIRED",
            "Sign in again before downloading this update.",
        )
    })?;
    let endpoint = Url::parse(UPDATE_MANIFEST_URL).map_err(|_| {
        DesktopUpdateError::safety(
            "UPDATE_CONFIGURATION_INVALID",
            "The embedded update service configuration is invalid.",
        )
    })?;
    let updater = app
        .updater_builder()
        .endpoints(vec![endpoint])
        .and_then(|builder| builder.header("Authorization", format!("Bearer {access_token}")))
        .map(|builder| {
            builder
                .timeout(Duration::from_secs(10))
                .configure_client(|client| {
                    client
                        .connect_timeout(Duration::from_secs(5))
                        .redirect(update_redirect_policy())
                })
        })
        .and_then(|builder| builder.build())
        .map_err(|_| DesktopUpdateError::unavailable())?;
    let update = updater
        .check()
        .await
        .map_err(|_| DesktopUpdateError::unavailable())?
        .ok_or_else(|| {
            DesktopUpdateError::safety(
                "UPDATE_NOT_AVAILABLE",
                "The required desktop update is not currently available.",
            )
        })?;
    validate_update_offer(&policy, &update.version, &update.download_url)?;
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|_| DesktopUpdateError::unavailable())?;
    app.restart()
}

fn validated_update_policy(
    snapshot: &DesktopGateSnapshot,
    now: DateTime<Utc>,
) -> Result<GatePolicy, DesktopUpdateError> {
    let cache = snapshot.last_valid_policy.as_ref().ok_or_else(|| {
        DesktopUpdateError::safety(
            "UPDATE_POLICY_UNAVAILABLE",
            "A validated update policy is required before downloading.",
        )
    })?;
    validate_policy_age(cache, now)?;
    if cache.policy.update_policy == UpdatePolicy::None {
        return Err(DesktopUpdateError::safety(
            "UPDATE_NOT_REQUIRED",
            "This Debrix version does not need an update.",
        ));
    }
    let current = Version::parse(env!("CARGO_PKG_VERSION")).map_err(|_| {
        DesktopUpdateError::safety(
            "UPDATE_CONFIGURATION_INVALID",
            "The installed Debrix version is invalid.",
        )
    })?;
    let latest = Version::parse(&cache.policy.latest_version).map_err(|_| {
        DesktopUpdateError::safety(
            "UPDATE_POLICY_INVALID",
            "The validated update policy is invalid.",
        )
    })?;
    if latest <= current {
        return Err(DesktopUpdateError::safety(
            "UPDATE_POLICY_INVALID",
            "The validated update policy does not contain a newer version.",
        ));
    }
    Ok(cache.policy.clone())
}

fn validate_policy_age(
    cache: &CachedGatePolicy,
    now: DateTime<Utc>,
) -> Result<(), DesktopUpdateError> {
    let received_at = DateTime::parse_from_rfc3339(&cache.received_at)
        .map_err(|_| {
            DesktopUpdateError::safety(
                "UPDATE_POLICY_INVALID",
                "The validated update policy has an invalid timestamp.",
            )
        })?
        .with_timezone(&Utc);
    let age = now.signed_duration_since(received_at).num_seconds();
    if age < -CLOCK_SKEW_TOLERANCE_SECONDS {
        return Err(DesktopUpdateError::safety(
            "SYSTEM_CLOCK_INVALID",
            "The system clock must be corrected before updating Debrix.",
        ));
    }
    if age.max(0) as u64 > cache.policy.offline_grace_seconds {
        return Err(DesktopUpdateError::safety(
            "UPDATE_POLICY_EXPIRED",
            "Reconnect to refresh the update policy before downloading.",
        ));
    }
    Ok(())
}

fn validate_update_offer(
    policy: &GatePolicy,
    offered_version: &str,
    download_url: &Url,
) -> Result<(), DesktopUpdateError> {
    if offered_version != policy.latest_version || !is_gate_download_url(download_url) {
        return Err(DesktopUpdateError::safety(
            "UPDATE_OFFER_MISMATCH",
            "The available update did not match the validated policy.",
        ));
    }
    Ok(())
}

fn is_gate_download_url(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some("api.debrix.io")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && url.path().starts_with(UPDATE_DOWNLOAD_PATH_PREFIX)
        && url.path().ends_with(UPDATE_DOWNLOAD_PATH_SUFFIX)
        && url.path().len()
            == UPDATE_DOWNLOAD_PATH_PREFIX.len() + 36 + UPDATE_DOWNLOAD_PATH_SUFFIX.len()
}

fn is_allowed_artifact_redirect(url: &Url) -> bool {
    if url.scheme() != "https"
        || url.host_str() != Some(RELEASE_BUCKET_HOST)
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return false;
    }
    let mut signature = false;
    let mut expiry = false;
    for (key, value) in url.query_pairs() {
        if key.eq_ignore_ascii_case("X-Amz-Signature") && !value.is_empty() {
            signature = true;
        }
        if key.eq_ignore_ascii_case("X-Amz-Expires") && value == "300" {
            expiry = true;
        }
    }
    signature && expiry
}

fn update_redirect_policy() -> RedirectPolicy {
    RedirectPolicy::custom(|attempt| {
        let previous = attempt.previous();
        if previous.len() == 1
            && previous[0].scheme() == "https"
            && previous[0].host_str() == Some("api.debrix.io")
            && is_allowed_artifact_redirect(attempt.url())
        {
            attempt.follow()
        } else {
            attempt.error("desktop update redirect rejected")
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control_plane::{GateFetchStatus, ReleaseChannel};
    use uuid::Uuid;

    fn policy(received_at: DateTime<Utc>) -> DesktopGateSnapshot {
        DesktopGateSnapshot {
            status: GateFetchStatus::Ready,
            last_valid_policy: Some(CachedGatePolicy {
                received_at: received_at.to_rfc3339(),
                request_id: Some(Uuid::nil()),
                policy: GatePolicy {
                    release_channel: ReleaseChannel::Gate,
                    latest_version: "0.2.0".to_string(),
                    minimum_supported_version: "0.1.0".to_string(),
                    update_policy: UpdatePolicy::Optional,
                    offline_grace_seconds: 259_200,
                    disabled_features: Vec::new(),
                    config_version: 1,
                },
            }),
            last_error: None,
        }
    }

    #[test]
    fn update_offer_must_match_policy_and_gate_origin() {
        let expected = policy(Utc::now()).last_valid_policy.unwrap().policy;
        let valid = Url::parse(
            "https://api.debrix.io/www/desktop-gate/v1/updates/releases/\
             00000000-0000-4000-8000-000000000001/download",
        )
        .unwrap();
        assert!(validate_update_offer(&expected, "0.2.0", &valid).is_ok());
        assert!(validate_update_offer(&expected, "0.3.0", &valid).is_err());
        assert!(validate_update_offer(
            &expected,
            "0.2.0",
            &Url::parse("https://example.com/update").unwrap()
        )
        .is_err());
    }

    #[test]
    fn only_one_five_minute_redirect_to_the_private_bucket_is_allowed() {
        let valid = Url::parse(&format!(
            "https://{RELEASE_BUCKET_HOST}/drafts/desktop/app.tar.gz?\
             X-Amz-Expires=300&X-Amz-Signature=abc"
        ))
        .unwrap();
        assert!(is_allowed_artifact_redirect(&valid));
        assert!(!is_allowed_artifact_redirect(
            &Url::parse(&format!(
                "http://{RELEASE_BUCKET_HOST}/drafts/desktop/app.tar.gz?\
                 X-Amz-Expires=300&X-Amz-Signature=abc"
            ))
            .unwrap()
        ));
        assert!(!is_allowed_artifact_redirect(
            &Url::parse(&format!(
                "https://{RELEASE_BUCKET_HOST}/drafts/desktop/app.tar.gz?\
                 X-Amz-Expires=3600&X-Amz-Signature=abc"
            ))
            .unwrap()
        ));
    }

    #[test]
    fn policy_age_rejects_expiry_and_clock_rollback() {
        let now = Utc::now();
        assert!(validated_update_policy(&policy(now), now).is_ok());
        assert!(validated_update_policy(&policy(now - chrono::Duration::days(4)), now).is_err());
        assert!(validated_update_policy(&policy(now + chrono::Duration::minutes(6)), now).is_err());
    }
}
