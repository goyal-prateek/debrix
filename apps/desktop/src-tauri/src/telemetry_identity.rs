//! Shared, Rust-only telemetry identity.
//!
//! Email is held with Keychain-backed credentials and never serialized into a
//! webview snapshot. Signed-out events remain attributed to the installation
//! and are never retroactively merged into an account.

use std::sync::{Arc, RwLock};

use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TelemetryIdentity {
    pub account_id: Option<Uuid>,
    pub installation_id: Option<Uuid>,
    pub email: Option<String>,
}

impl TelemetryIdentity {
    pub fn distinct_id(&self) -> Option<Uuid> {
        self.account_id.or(self.installation_id)
    }

    pub fn is_unattributed(&self) -> bool {
        self.account_id.is_none()
    }
}

#[derive(Clone)]
pub struct TelemetryIdentityState {
    inner: Arc<RwLock<TelemetryIdentity>>,
}

impl TelemetryIdentityState {
    pub fn new(installation_id: Option<Uuid>) -> Self {
        Self {
            inner: Arc::new(RwLock::new(TelemetryIdentity {
                account_id: None,
                installation_id,
                email: None,
            })),
        }
    }

    pub fn snapshot(&self) -> TelemetryIdentity {
        self.inner
            .read()
            .expect("telemetry identity lock poisoned")
            .clone()
    }

    pub fn identify(&self, account_id: Uuid, email: Option<String>) {
        let mut identity = self
            .inner
            .write()
            .expect("telemetry identity lock poisoned");
        identity.account_id = Some(account_id);
        identity.email = email;
    }

    pub fn sign_out(&self) {
        let mut identity = self
            .inner
            .write()
            .expect("telemetry identity lock poisoned");
        identity.account_id = None;
        identity.email = None;
    }
}

#[cfg(test)]
mod tests {
    use super::TelemetryIdentityState;
    use uuid::Uuid;

    #[test]
    fn sign_out_returns_to_unattributed_installation_without_merging() {
        let installation_id = Uuid::new_v4();
        let account_id = Uuid::new_v4();
        let identity = TelemetryIdentityState::new(Some(installation_id));
        assert_eq!(identity.snapshot().distinct_id(), Some(installation_id));
        assert!(identity.snapshot().is_unattributed());

        identity.identify(account_id, Some("person@example.com".to_string()));
        assert_eq!(identity.snapshot().distinct_id(), Some(account_id));
        assert!(!identity.snapshot().is_unattributed());

        identity.sign_out();
        let signed_out = identity.snapshot();
        assert_eq!(signed_out.distinct_id(), Some(installation_id));
        assert!(signed_out.email.is_none());
    }
}
