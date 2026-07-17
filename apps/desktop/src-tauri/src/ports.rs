//! Canonical Debrix listen ports — defaults from `packages/ports.json`.

use std::net::{SocketAddr, TcpListener as StdTcpListener};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use serde::{Deserialize, Serialize};

/// Embedded copy of the repo-root canonical defaults.
const PORTS_JSON: &str = include_str!("../../../../packages/ports.json");

#[derive(Debug, Clone)]
pub struct CachedDefaults {
    pub otlp_port: u16,
    pub mcp_port: u16,
    pub host: String,
}

fn load_defaults() -> CachedDefaults {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Raw {
        otlp_port: u16,
        mcp_port: u16,
        host: String,
    }
    let raw: Raw = serde_json::from_str(PORTS_JSON).expect("packages/ports.json must be valid");
    CachedDefaults {
        otlp_port: raw.otlp_port,
        mcp_port: raw.mcp_port,
        host: raw.host,
    }
}

static DEFAULTS: OnceLock<CachedDefaults> = OnceLock::new();

pub fn defaults() -> &'static CachedDefaults {
    DEFAULTS.get_or_init(load_defaults)
}

pub fn default_otlp_port() -> u16 {
    defaults().otlp_port
}

pub fn default_mcp_port() -> u16 {
    defaults().mcp_port
}

pub fn otlp_addr(port: u16) -> String {
    format!("{}:{port}", defaults().host)
}

pub fn mcp_addr(port: u16) -> String {
    format!("{}:{port}", defaults().host)
}

pub fn otlp_base_url(port: u16) -> String {
    format!("http://{}:{port}", defaults().host)
}

pub fn mcp_url(port: u16) -> String {
    format!("http://{}:{port}/mcp", defaults().host)
}

pub fn socket_addr(port: u16) -> SocketAddr {
    otlp_addr(port)
        .parse()
        .unwrap_or_else(|_| SocketAddr::from(([127, 0, 0, 1], port)))
}

pub fn validate_ports(otlp_port: u16, mcp_port: u16) -> Result<(), String> {
    if otlp_port < 1024 {
        return Err("OTLP port must be >= 1024".into());
    }
    if mcp_port < 1024 {
        return Err("MCP port must be >= 1024".into());
    }
    if otlp_port == mcp_port {
        return Err("OTLP and MCP ports must be different".into());
    }
    Ok(())
}

/// True when the OS reports address-already-in-use (or similar bind conflict).
pub fn is_addr_in_use(err: &std::io::Error) -> bool {
    matches!(
        err.kind(),
        std::io::ErrorKind::AddrInUse | std::io::ErrorKind::AddrNotAvailable
    ) || err.raw_os_error() == Some(48) // EADDRINUSE on macOS
        || err.raw_os_error() == Some(98) // EADDRINUSE on Linux
}

/// Probe whether a localhost TCP port is free (bind then drop).
pub fn port_is_free(port: u16) -> bool {
    let addr = socket_addr(port);
    StdTcpListener::bind(addr).is_ok()
}

/// Find a consecutive free pair `(n, n+1)` starting at `start` (inclusive).
pub fn find_free_port_pair(start: u16) -> Result<(u16, u16), String> {
    let start = start.max(1024);
    for port in start..=65533 {
        if port_is_free(port) && port_is_free(port + 1) {
            return Ok((port, port + 1));
        }
    }
    Err("could not find two free localhost ports".into())
}

/// Prefer canonical defaults when free; otherwise nearest consecutive pair at/above them.
pub fn pick_free_ports() -> Result<(u16, u16), String> {
    let preferred_otlp = default_otlp_port();
    let preferred_mcp = default_mcp_port();
    if port_is_free(preferred_otlp) && port_is_free(preferred_mcp) {
        return Ok((preferred_otlp, preferred_mcp));
    }
    find_free_port_pair(preferred_otlp)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListenerStatus {
    pub listening: bool,
    pub port: u16,
    pub addr: String,
    pub url: String,
    pub last_error: Option<String>,
    pub busy: bool,
}

impl ListenerStatus {
    pub fn otlp(port: u16) -> Self {
        Self {
            listening: false,
            port,
            addr: otlp_addr(port),
            url: otlp_base_url(port),
            last_error: None,
            busy: false,
        }
    }

    pub fn mcp(port: u16) -> Self {
        Self {
            listening: false,
            port,
            addr: mcp_addr(port),
            url: mcp_url(port),
            last_error: None,
            busy: false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortsStatus {
    pub otlp: ListenerStatus,
    pub mcp: ListenerStatus,
    pub needs_client_update: bool,
}

/// Shared listen state for OTLP + MCP (surfaced to the UI).
#[derive(Clone)]
pub struct PortsState {
    inner: Arc<Mutex<PortsStatus>>,
    otlp_gen: Arc<AtomicU64>,
    mcp_gen: Arc<AtomicU64>,
}

impl PortsState {
    pub fn new(otlp_port: u16, mcp_port: u16) -> Self {
        Self {
            inner: Arc::new(Mutex::new(PortsStatus {
                otlp: ListenerStatus::otlp(otlp_port),
                mcp: ListenerStatus::mcp(mcp_port),
                needs_client_update: false,
            })),
            otlp_gen: Arc::new(AtomicU64::new(0)),
            mcp_gen: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn snapshot(&self) -> PortsStatus {
        self.inner.lock().expect("ports status lock").clone()
    }

    pub fn set_needs_client_update(&self, v: bool) {
        self.inner
            .lock()
            .expect("ports status lock")
            .needs_client_update = v;
    }

    /// Bump generation so a superseded server task does not clobber status.
    pub fn begin_otlp(&self) -> u64 {
        self.otlp_gen.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn begin_mcp(&self) -> u64 {
        self.mcp_gen.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn otlp_gen(&self) -> u64 {
        self.otlp_gen.load(Ordering::SeqCst)
    }

    pub fn mcp_gen(&self) -> u64 {
        self.mcp_gen.load(Ordering::SeqCst)
    }

    pub fn set_otlp(
        &self,
        gen: u64,
        port: u16,
        listening: bool,
        busy: bool,
        last_error: Option<String>,
    ) {
        if gen != self.otlp_gen() {
            return;
        }
        let mut g = self.inner.lock().expect("ports status lock");
        g.otlp = ListenerStatus {
            listening,
            port,
            addr: otlp_addr(port),
            url: otlp_base_url(port),
            last_error,
            busy,
        };
    }

    pub fn set_mcp(
        &self,
        gen: u64,
        port: u16,
        listening: bool,
        busy: bool,
        last_error: Option<String>,
    ) {
        if gen != self.mcp_gen() {
            return;
        }
        let mut g = self.inner.lock().expect("ports status lock");
        g.mcp = ListenerStatus {
            listening,
            port,
            addr: mcp_addr(port),
            url: mcp_url(port),
            last_error,
            busy,
        };
    }
}

/// Holds join handles so OTLP/MCP can be rebound without restarting the app.
pub struct ServerHandles {
    otlp: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
    mcp: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
}

impl ServerHandles {
    pub fn new() -> Self {
        Self {
            otlp: Mutex::new(None),
            mcp: Mutex::new(None),
        }
    }

    pub fn replace_otlp(&self, handle: tauri::async_runtime::JoinHandle<()>) {
        let mut g = self.otlp.lock().expect("otlp handle lock");
        if let Some(prev) = g.take() {
            prev.abort();
        }
        *g = Some(handle);
    }

    pub fn replace_mcp(&self, handle: tauri::async_runtime::JoinHandle<()>) {
        let mut g = self.mcp.lock().expect("mcp handle lock");
        if let Some(prev) = g.take() {
            prev.abort();
        }
        *g = Some(handle);
    }

    /// Stop both listeners so their ports can be probed / rebound.
    pub fn abort_all(&self) {
        if let Some(prev) = self.otlp.lock().expect("otlp handle lock").take() {
            prev.abort();
        }
        if let Some(prev) = self.mcp.lock().expect("mcp handle lock").take() {
            prev.abort();
        }
    }
}

impl Default for ServerHandles {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_defaults_are_non_otlp_standard() {
        let d = defaults();
        assert_ne!(d.otlp_port, 4318);
        assert_ne!(d.mcp_port, 4319);
        assert_eq!(d.otlp_port, 17418);
        assert_eq!(d.mcp_port, 17419);
        assert_eq!(d.host, "127.0.0.1");
    }

    #[test]
    fn validate_rejects_same_or_privileged() {
        assert!(validate_ports(17418, 17419).is_ok());
        assert!(validate_ports(80, 17419).is_err());
        assert!(validate_ports(17418, 17418).is_err());
    }
}
